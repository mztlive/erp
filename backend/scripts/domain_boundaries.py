#!/usr/bin/env python3
"""Check domain-crate Cargo graphs and production-source import/query boundaries.

The checker loads the real `cargo metadata` graph (normal/build/dev, renamed
dependencies, workspace inheritance) and combines it with a lexical scan of
Rust `use` / `pub use` trees. Each rule has on-disk positive and negative
fixtures that must pass before the workspace is judged. Absence of domain
crates is reported explicitly and is not treated as proven isolation.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Iterable, Mapping, Sequence

from audit_boundaries import (
    block_end,
    find_test_ranges,
    is_excluded_path,
    literal_value,
    mask_ranges,
    skip_balanced,
    submodule_paths,
)
from crate_layers import (
    SHARED_CRATE_ALLOWLISTS,
    dependency_errors as layer_dependency_errors,
    load_registry,
    member_directories,
)
from cutover_workspace import _code_and_literals, active_source_paths, workspace_errors
from index_conflict_messages import check_duplicate_index_messages, message_declarations, unique_index_names


FOUNDATION = {name for name, entry in load_registry().items() if entry["layer"] == "foundation"}
ORCHESTRATION = {name for name, entry in load_registry().items() if entry["layer"] == "orchestration"}
READ_MODELS = {name for name, entry in load_registry().items() if entry["layer"] == "read-models"}
COMPOSITION = ORCHESTRATION | READ_MODELS
CONTRACT_RECOGNITION = "erp-contract-recognition"
BUSINESS_DOMAINS = {name for name, entry in load_registry().items() if entry["layer"] == "domains"}
SUPPORT_DOMAIN_DEPENDENCIES = {
    "erp-identity": set(),
    "erp-audit": {"erp-identity"},
    "erp-notification": {"erp-identity"},
    "erp-support": {"erp-identity", "erp-audit"},
}
SUPPORT_DOMAINS = set(SUPPORT_DOMAIN_DEPENDENCIES)
CORE_DOMAINS = BUSINESS_DOMAINS - SUPPORT_DOMAINS
BPM_FORBIDDEN_PACKAGES = {
    "rig-core",
    "rig-agent",
    CONTRACT_RECOGNITION,
    "aliyun-ocr",
    "entities",
    "database",
    "services",
    "erp-server",
    "erp-worker",
    "config",
    "mongodb",
    "axum",
    "id-generator",
}
PLANNED_DOMAIN_PACKAGES = FOUNDATION | COMPOSITION | BUSINESS_DOMAINS
KINDS = ("normal", "build", "dev")
REQUIRED_PACKAGES = (
    FOUNDATION | READ_MODELS | BUSINESS_DOMAINS
    | {"bpm", "cli", "erp-server", "erp-worker", "config", "entity-core", "entity-macros",
       "storage", "aliyun-ocr", CONTRACT_RECOGNITION, "id-generator", "test-support",
       "background-runtime", "erp-connector-jd-vop", "erp-connector-dangaoshushu",
       "erp-master-data", "erp-data-import", "erp-supplier-catalog", "erp-supplier-orders",
       "erp-order-to-cash", "erp-procure-to-pay", "erp-fulfillment-execution",
       "erp-finance-posting", "erp-reverse-flow", "erp-supply-settlement", "erp-demo-data",
       "erp-approval-runtime", "erp-file-assets", "erp-resource-grants"}
)


SERVICE_MONGO_RULES = {
    "mongodb_bson": re.compile(r"mongodb\s*::\s*bson|\bbson\s*::\s*(?:doc|Document|Bson|\{)"),
    "mongodb_options": re.compile(r"mongodb\s*::\s*options|\boptions\s*::\s*(?:Find|Update|Replace|Delete|Aggregate)"),
    "doc_macro": re.compile(r"\bdoc\s*!\s*[({\[]"),
    "raw_document": re.compile(r"\bDocument\b"),
    "raw_bson": re.compile(r"\bBson\b"),
    "find_one": re.compile(r"\.\s*find_one\s*\("),
    "find_many": re.compile(r"\.\s*find_many\s*\("),
    "find_many_sorted": re.compile(r"\.\s*find_many_sorted\s*\("),
    "find_one_by_field": re.compile(r"\.\s*find_one_by_field\s*\("),
    "exists": re.compile(r"\.\s*exists\s*\("),
    "raw_collection": re.compile(r"\.\s*collection(?:_with_(?:type|options))?\s*(?:\(|::\s*<)"),
    "aggregate": re.compile(r"\.\s*aggregate\s*\("),
    "count_documents": re.compile(r"\.\s*count_documents\s*\("),
    "distinct": re.compile(r"\.\s*distinct\s*\("),
    "raw_write": re.compile(
        r"\.\s*(?:insert_one|insert_many|update_one|update_many|replace_one|delete_one|delete_many|bulk_write)\s*\("
    ),
    "run_command": re.compile(r"\.\s*run_command\s*\("),
    "mongo_ops": re.compile(r"\b(?:database::)?mongo_ops\b"),
}

APPLICATION_MONGO_RULES = {
    **SERVICE_MONGO_RULES,
    # Repository::exists takes a filter and executor. Path::exists has no arguments.
    "exists": re.compile(r"\.\s*exists\s*\((?!\s*\))"),
}

SERVICE_MONGO_RULE_HINTS: dict[str, tuple[str, ...]] = {
    "mongodb_bson": ("mongodb", "bson"),
    "mongodb_options": ("mongodb", "options"),
    "doc_macro": ("doc",),
    "raw_document": ("Document",),
    "raw_bson": ("Bson",),
    "find_one": ("find_one",),
    "find_many": ("find_many",),
    "find_many_sorted": ("find_many_sorted",),
    "find_one_by_field": ("find_one_by_field",),
    "exists": ("exists",),
    "raw_collection": ("collection",),
    "aggregate": ("aggregate",),
    "count_documents": ("count_documents",),
    "distinct": ("distinct",),
    "raw_write": (
        "insert_one",
        "insert_many",
        "update_one",
        "update_many",
        "replace_one",
        "delete_one",
        "delete_many",
        "bulk_write",
    ),
    "run_command": ("run_command",),
    "mongo_ops": ("mongo_ops",),
}

ENTITY_FORBIDDEN = re.compile(
    r"\b(?:axum|mongodb)\s*::|\bRepository\s*<|\btrait\s+Executor\b|\bNoTransaction\b"
)
ENTITY_BSON = re.compile(r"\bbson\s*::")
BPM_FORBIDDEN_RE = re.compile(
    r"DocumentType|WorkItem|DataScope|Permission|Executor|mongodb|axum|id_generator|"
    r"next_id\(|Local::now|Utc::now|SystemTime::now|Instant::now|BaseModel::new|"
    r"Uuid::new|uuid::Uuid::new|nanoid|IdGenerator"
)
COLLECTION_LITERAL = re.compile(
    r"const\s+([A-Z][A-Z0-9_]*)\s*:\s*&'static\s+str\s*=\s*\"([^\"]+)\""
)
INDEX_CALL = re.compile(
    r"""(?P<fn>unique_index|named_index)\s*\(\s*"(?P<name>[^"]+)"\s*,\s*doc!\s*\{(?P<keys>.*?)\}""",
    re.S,
)
USE_START = re.compile(r"use\s+")


@dataclass
class DepEdge:
    """One declared Cargo dependency edge."""

    from_package: str
    to_package: str
    kind: str
    rename: str | None = None


@dataclass
class Graph:
    """Workspace package graph used by forbidden-edge rules."""

    packages: set[str] = field(default_factory=set)
    edges: list[DepEdge] = field(default_factory=list)


@dataclass
class CheckResult:
    """Errors and informational notes for one rule or the full run."""

    errors: list[str] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)

    def extend(self, other: CheckResult) -> None:
        """合并子检查的错误与说明，供领域边界门禁汇总各项结果而不丢失上下文。"""
        self.errors.extend(other.errors)
        self.notes.extend(other.notes)


# 将 Cargo 包名转换成 Rust crate 标识符，供源码门禁把 `use` 的根标识符对回依赖包名。
def crate_ident(name: str) -> str:
    return name.replace("-", "_")


# 通过已知映射将 Rust crate 标识符解析为 Cargo 包名；未知项返回 `None`，不猜测归属。
def ident_to_package(ident: str, known: Mapping[str, str]) -> str | None:
    return known.get(ident)


COMMENT_OR_STR_RE = re.compile(r'"(?:\\.|[^"\\])*"|//[^\n]*|/\*[\s\S]*?\*/')


def _mask_comment_match(match: re.Match[str]) -> str:
    token = match.group(0)
    if token[0] == '"':
        return token
    if "\n" not in token:
        return " " * len(token)
    return "\n".join(" " * len(line) for line in token.split("\n"))


# 以空格屏蔽 Rust 注释并保留行号与字符串，避免导入和实体边界扫描把注释误判为代码。
def strip_comments(source: str) -> str:
    if "//" not in source and "/*" not in source:
        return source
    return COMMENT_OR_STR_RE.sub(_mask_comment_match, source)


# 递归拆开分组 `use` 并去除别名，供导入扫描按原始路径判定 crate 依赖方向。
def _parse_use_tree(text: str, prefix: str, paths: list[str], bindings: dict[str, str] | None) -> None:
    text = text.strip()
    if not text:
        return
    if text.startswith("{"):
        depth = 0
        start = 1
        i = 1
        while i < len(text):
            ch = text[i]
            if ch == "{":
                depth += 1
            elif ch == "}":
                if depth == 0:
                    _parse_use_tree(text[start:i], prefix, paths, bindings)
                    return
                depth -= 1
            elif ch == "," and depth == 0:
                _parse_use_tree(text[start:i], prefix, paths, bindings)
                start = i + 1
            i += 1
        return
    if "::" in text:
        head, tail = text.split("::", 1)
        head = head.strip()
        new_prefix = f"{prefix}::{head}" if prefix else head
        _parse_use_tree(tail.strip(), new_prefix, paths, bindings)
        return
    symbol, *alias = re.split(r"\s+as\s+", text.strip(), maxsplit=1)
    if bindings is not None and symbol != "*":
        name = prefix.rsplit("::", 1)[-1] if symbol == "self" else symbol
        full_path = prefix if symbol == "self" else "::".join(filter(None, (prefix, symbol)))
        bindings[alias[0] if alias else name] = full_path
    text = symbol
    if text in ("self", "*"):
        if prefix:
            paths.append(prefix)
        return
    paths.append(f"{prefix}::{text}" if prefix else text)


# 提取 `use` 和 `pub use` 引用的路径，含分组与别名写法，供门禁识别源码中的跨域及旧三层依赖。
def extract_use_paths(source: str, bindings: dict[str, str] | None = None) -> list[str]:
    if "use" not in source:
        return []
    code = strip_comments(source)
    paths: list[str] = []
    i = 0
    length = len(code)
    while True:
        match = USE_START.search(code, i)
        if not match:
            break
        start = match.end()
        semi = code.find(";", start)
        end_bound = semi if semi >= 0 else length
        if code.find("{", start, end_bound) < 0 and code.find("}", start, end_bound) < 0:
            j = end_bound
        else:
            j = start
            depth = 0
            while j < length:
                ch = code[j]
                if ch == "{":
                    depth += 1
                elif ch == "}":
                    depth -= 1
                elif ch == ";" and depth <= 0:
                    break
                j += 1
        _parse_use_tree(code[start:j], "", paths, bindings)
        i = j + 1
    return paths


# 取导入路径的首段供包名映射使用；忽略 `self`、`super`、`crate`，不把本地模块当成外部依赖。
def root_crate(path: str) -> str | None:
    root = path.split("::", 1)[0]
    if root in {"self", "super", "crate"}:
        return None
    return root


def graph_from_packages(payload: Mapping[str, Any]) -> Graph:
    """把简化包清单转换为保留依赖类型及别名的 `Graph`，让规则自检与工作区检查共用同一图模型。"""
    graph = Graph()
    for package in payload.get("packages") or []:
        name = package["name"]
        graph.packages.add(name)
        for dep in package.get("deps") or []:
            graph.edges.append(
                DepEdge(
                    from_package=name,
                    to_package=dep["name"],
                    kind=dep.get("kind") or "normal",
                    rename=dep.get("rename"),
                )
            )
    return graph


def graph_from_metadata(metadata: Mapping[str, Any]) -> Graph:
    """从 Cargo metadata 建立活动成员的依赖图，保留 normal/build/dev 声明，供分层与跨域检查使用。"""
    members = set(metadata.get("workspace_members") or [])
    graph = Graph()
    id_to_name = {}
    for package in metadata.get("packages") or []:
        id_to_name[package["id"]] = package["name"]
        if package["id"] not in members:
            continue
        graph.packages.add(package["name"])
        for dep in package.get("dependencies") or []:
            kind = dep.get("kind") or "normal"
            if kind not in KINDS and kind is not None:
                continue
            graph.edges.append(
                DepEdge(
                    from_package=package["name"],
                    to_package=dep["name"],
                    kind=kind or "normal",
                    rename=dep.get("rename"),
                )
            )
    return graph


def forbidden_domain_dependency(source: str, target: str | None) -> bool:
    """统一 Cargo 依赖和源码导入的领域依赖方向。"""
    if source not in BUSINESS_DOMAINS or target not in BUSINESS_DOMAINS or source == target:
        return False
    if source in CORE_DOMAINS:
        return target in CORE_DOMAINS
    return target not in SUPPORT_DOMAIN_DEPENDENCIES[source]


def forbidden_graph_errors(graph: Graph) -> list[str]:
    """核对实际依赖边是否违反 crate 分层、业务域隔离及 BPM 纯度，供门禁报告越界依赖和相关回边。"""
    errors: list[str] = layer_dependency_errors(graph.edges)
    present_domains = sorted(graph.packages & BUSINESS_DOMAINS)
    present_foundations = sorted(graph.packages & FOUNDATION)
    for edge in graph.edges:
        src, dst, kind = edge.from_package, edge.to_package, edge.kind
        label = f"{src} -[{kind}{f', rename={edge.rename}' if edge.rename else ''}]-> {dst}"
        if src in FOUNDATION | BUSINESS_DOMAINS and dst == "aliyun-ocr":
            errors.append(f"领域和基础 crate 必须通过 Port 使用 OCR，不能依赖供应商客户端: {label}")
        if src in FOUNDATION | BUSINESS_DOMAINS and dst in {"rig-core", "rig-agent"}:
            errors.append(f"领域和基础 crate 必须通过 Port 使用 AI，不能依赖供应商 SDK: {label}")
        if src in FOUNDATION | BUSINESS_DOMAINS | COMPOSITION and dst == CONTRACT_RECOGNITION:
            errors.append(f"合同识别适配器必须由应用装配，领域和流程仅持有 Port: {label}")
        if src == CONTRACT_RECOGNITION and dst in (
            FOUNDATION | (BUSINESS_DOMAINS - {"erp-contract"}) | COMPOSITION
            | {"config", "erp-server", "erp-worker", "cli", "mongodb", "storage", "test-support"}
        ):
            errors.append(f"合同识别适配器只可依赖合同 Port 和技术客户端: {label}")
        if src == "aliyun-ocr" and dst in FOUNDATION | BUSINESS_DOMAINS | COMPOSITION | {CONTRACT_RECOGNITION, "config", "erp-server", "erp-worker", "cli"}:
            errors.append(f"OCR 技术客户端不得依赖业务或应用组合层: {label}")
        if forbidden_domain_dependency(src, dst):
            errors.append(f"领域依赖方向不允许: {label}")
        if src in SHARED_CRATE_ALLOWLISTS and dst in CORE_DOMAINS:
            errors.append(f"共享 crate 不得依赖核心业务域: {label}")
        if src in FOUNDATION and dst in BUSINESS_DOMAINS | COMPOSITION:
            errors.append(f"基础 crate 不得依赖业务/组合层: {label}")
        if src == "bpm" and dst in BPM_FORBIDDEN_PACKAGES | BUSINESS_DOMAINS | COMPOSITION:
            errors.append(f"BPM 不得依赖 ERP 业务或 I/O crate: {label}")
        if src in BUSINESS_DOMAINS and dst == "test-support":
            errors.append(f"新领域不得依赖共享 test-support 夹具: {label}")
    if present_domains or present_foundations:
        errors.extend(_cycle_notes(graph, present_domains + present_foundations))
    return errors


# 检查指定包集合内部的有向依赖环，供分层门禁核对领域和基础层，并在最终切换时覆盖全部活动成员。
def _cycle_notes(graph: Graph, interesting: Sequence[str]) -> list[str]:
    adj: dict[str, list[str]] = defaultdict(list)
    interesting_set = set(interesting)
    for edge in graph.edges:
        if edge.from_package in interesting_set and edge.to_package in interesting_set:
            adj[edge.from_package].append(edge.to_package)
    visiting: set[str] = set()
    seen: set[str] = set()
    errors: list[str] = []

    def walk(node: str, stack: list[str]) -> None:
        if node in visiting:
            cycle = stack[stack.index(node) :] + [node]
            errors.append("领域/基础依赖回边: " + " -> ".join(cycle))
            return
        if node in seen:
            return
        visiting.add(node)
        stack.append(node)
        for nxt in adj.get(node, []):
            walk(nxt, stack)
        stack.pop()
        visiting.remove(node)
        seen.add(node)

    for name in interesting:
        walk(name, [])
    return errors


# 检查实体是否引入 HTTP、MongoDB 或仓储执行接口，避免领域实体承担协议适配或持久化访问。
def scan_entity_source(
    path: str,
    source: str,
    *,
    money_exception: bool,
    use_paths: Sequence[str] | None = None,
) -> list[str]:
    errors: list[str] = []
    if any(k in source for k in ("axum", "mongodb", "Repository", "Executor", "NoTransaction", "bson")):
        code = strip_comments(source)
        if ENTITY_FORBIDDEN.search(code):
            errors.append(f"entity 引用了 Repository/HTTP/Mongo/Executor: {path}")
        if ENTITY_BSON.search(code) and not money_exception:
            errors.append(f"entity 引用了 BSON（仅 erp-core 金额编码允许）: {path}")
    for used in (use_paths if use_paths is not None else extract_use_paths(source)):
        root = root_crate(used)
        if root in {"axum", "mongodb", "database", "services", "web_api"}:
            errors.append(f"entity 通过 use 引入禁止 crate {used}: {path}")
    return errors


def scan_service_mongo(
    path: str, source: str, *, scope: str = "Service/Process",
    rules: Mapping[str, re.Pattern[str]] = SERVICE_MONGO_RULES,
) -> list[str]:
    """检查 Service 或 Process 中的原始 MongoDB/BSON 操作，避免应用用例和编排绕过领域仓储。"""
    errors: list[str] = []
    # An inner cfg(test) applies to the entire module; its BSON is unit-test data.
    if re.match(r"\s*#!\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]", strip_comments(source)):
        return errors
    has_doc = "Document" in source
    # XML documents are technical input, not Mongo BSON. Only discard the
    # explicitly aliased XML import; Mongo imports and bare Document stay checked.
    if has_doc and "roxmltree" in source:
        document_source = re.sub(
            r"\buse\s+roxmltree::Document\s+as\s+[A-Za-z_][A-Za-z0-9_]*\s*;",
            "",
            source,
        )
        document_source = re.sub(
            r"\buse\s+roxmltree::\{[^;]*\};",
            lambda xml_import: re.sub(
                r"\bDocument\s+as\s+[A-Za-z_][A-Za-z0-9_]*", "", xml_import.group()
            ),
            document_source,
        )
    else:
        document_source = source
    for name, pattern in rules.items():
        target = document_source if name == "raw_document" else source
        hints = SERVICE_MONGO_RULE_HINTS[name]
        if any(h in target for h in hints) and pattern.search(target):
            errors.append(f"{scope} 原始 Mongo 操作 {name}: {path}")
    return errors


# Rust 宏、跨文件工厂和 trait object 的运行时选择仍须随装配变更审查。
READ_MONGO = re.compile(
    r"\.\s*(?:collection(?:_with_type)?|aggregate|run_command|insert_one|insert_many|update_one|"
    r"update_many|replace_one|delete_one|delete_many|bulk_write)\s*(?:\(|::)"
)
IDENT = r"[A-Za-z_][A-Za-z_0-9]*"
RUST_PATH = rf"{IDENT}(?:::{IDENT})*"
PATH_CALL = re.compile(rf"\b({RUST_PATH})\s*(::<|\(|<)")
CONSTRUCTOR = re.compile(rf"\b({RUST_PATH})::(?:new|shared)\s*\(")
INHERENT_IMPL = re.compile(rf"\bimpl\s+{IDENT}\s*\{{")
SIMPLE_FACTORY = re.compile(
    rf"\bfn\s+({IDENT})\s*\(\s*&self\s*\)\s*->[^;{{}}]+\{{\s*"
    rf"({RUST_PATH})::(?:new|shared)\s*\("
)
FACTORY_BINDING = re.compile(rf"\blet\s+({IDENT})\s*=\s*self\.({IDENT})\(\s*\)\s*;\s*$")

PORT_IMPL = re.compile(rf"\bimpl\s*(?:<[^{{;]*?>\s*)?({RUST_PATH})\s+for\s+({IDENT})\b[^;{{]*\{{")


def resolved_rust_path(path: str, bindings: Mapping[str, str]) -> str:
    """按当前模块的显式 use 与 Cargo 别名解析路径根；遇到重导出循环时保留最后可判定的路径。"""
    seen = set()
    root, separator, rest = path.partition("::")
    while root in bindings and root not in seen:
        seen.add(root)
        path = bindings[root] + separator + rest
        root, separator, rest = path.partition("::")
    return path


QUALIFIED_RUST_PATH = re.compile(rf"\b{IDENT}(?:\s*::\s*{IDENT})+")
EXTERN_CRATE_ALIAS = re.compile(rf"\bextern\s+crate\s+({IDENT})\s+as\s+({IDENT})\s*;")
SIMPLE_TYPE_ALIAS = re.compile(rf"\btype\s+({IDENT})\s*=\s*(?:::)?\s*({IDENT}(?:\s*::\s*{IDENT})*)\s*;")
APPLICATION_MONGO_ACCESS = re.compile(
    r"^mongodb::(?:sync::)?(?:Collection(?:$|::)|Database::(?:collection(?:_with_options)?|aggregate|run_command)$)"
)
APPLICATION_MONGO_QUERY = re.compile(r"\.\s*(find_one_and_(?:delete|replace|update)|estimated_document_count)\s*\(")


def application_mongo_errors(path: str, source: str, crate_aliases: Mapping[str, str] | None = None) -> list[str]:
    """应用组合层只构造依赖与转接端口，原始 Mongo 操作归拥有相关数据的业务层。"""
    code, _ = _code_and_literals(source)
    ranges, _ = find_test_ranges(code)
    code = mask_ranges(code, ranges)
    errors = scan_service_mongo(path, code, scope="应用组合层", rules=APPLICATION_MONGO_RULES)

    # Database is a legal wiring handle. Check its associated operations and collection types
    # by their resolved driver paths, leaving iterator methods and ordinary constructors alone.
    if any(token in code for token in ("Collection", "collection", "aggregate", "run_command")):
        imports: dict[str, str] = {}
        paths = extract_use_paths(code, imports)
        extern_aliases = {alias: name for name, alias in EXTERN_CRATE_ALIAS.findall(code)}
        type_aliases = {alias: re.sub(r"\s+", "", target) for alias, target in SIMPLE_TYPE_ALIAS.findall(code)}
        bindings = {**(crate_aliases or {}), **extern_aliases, **imports, **type_aliases}
        paths.extend(re.sub(r"\s+", "", match[0]) for match in QUALIFIED_RUST_PATH.finditer(code))
        if any(APPLICATION_MONGO_ACCESS.match(resolved_rust_path(target, bindings)) for target in paths):
            errors.append(f"应用组合层直接使用 Mongo 集合或数据库查询: {path}")
    if query := APPLICATION_MONGO_QUERY.search(code):
        errors.append(f"应用组合层 原始 Mongo 操作 {query[1]}: {path}")
    return errors


GLOBAL_AUTH = "application/auth-wiring/src"


def wiring_transaction_errors(path: str, source: str) -> list[str]:
    """业务事务由 Service 或 Process 开启，装配适配器沿用调用方执行器。"""
    if "transaction" not in source or is_excluded_path(path):
        return []
    code, _ = _code_and_literals(source)
    ranges, _ = find_test_ranges(code)
    code = mask_ranges(code, ranges)
    call = re.search(r"(?:\.|::)\s*(?:with|start|commit|abort)_transaction\s*\(", code)
    if call:
        line = 1 + code.count("\n", 0, call.start())
        return [f"装配层直接管理业务事务: {path}:{line}"]
    return []


# 只接受注册元组中直接作为第二项的构造结果；嵌套参数、DTO 和类型注解不构成提供方证据。
REGISTERED_PAIR = re.compile(
    rf"\(\s*{RUST_PATH}(?:\.{IDENT}\(\s*\))*\s*,\s*"
    rf"(?:(?:std|alloc)::sync::)?Arc::new\(\s*({RUST_PATH})::new\s*\("
)


EXTERNAL_MODULE = re.compile(
    rf"(?P<attrs>(?:#\s*\[[^\[\]]*\]\s*)*)(?:\bpub(?:\s*\([^)]*\))?\s+)?\bmod\s+(?P<name>{IDENT})\s*;"
)
MODULE_PATH_ATTR = re.compile(r"(?P<unconditional>#\s*\[\s*)?\bpath\s*=")


def external_test_modules(sources: Iterable[tuple[Path, str]], entrypoints: Iterable[Path] = ()) -> set[Path]:
    """排除只由 cfg(test) 声明引入的外置模块，保留同时被生产代码引用的文件。"""
    test_roots: set[Path] = set()
    module_links: dict[Path, set[Path]] = defaultdict(set)
    source_paths: set[Path] = set()
    for path, source in sources:
        path = path.resolve()
        source_paths.add(path)
        if "mod" not in source:
            continue
        code, literals = _code_and_literals(source)
        test_ranges, _ = find_test_ranges(code)
        for module in EXTERNAL_MODULE.finditer(code):
            attrs_start, attrs_end = module.span("attrs")
            path_attrs = list(MODULE_PATH_ATTR.finditer(code, attrs_start, attrs_end))
            targets = set()
            if not any(attr["unconditional"] for attr in path_attrs):
                targets.update(Path(target).resolve() for target in submodule_paths(str(path), module["name"]))
            for attr in path_attrs:
                value = next((
                    literal for offset, literal in literals
                    if attr.end() <= offset < attrs_end and not code[attr.end():offset].strip()
                ), None)
                if value and (filename := literal_value(value)):
                    targets.add((path.parent / filename).resolve())
            if any(start <= module.start("name") < end for start, end in test_ranges):
                test_roots.update(targets)
            else:
                module_links[path].update(targets)

    def reachable(roots: Iterable[Path]) -> set[Path]:
        remaining = list(roots)
        visited: set[Path] = set()
        while remaining:
            path = remaining.pop()
            if path not in visited:
                visited.add(path)
                remaining.extend(module_links.get(path, ()))
        return visited

    test_candidates = reachable(test_roots) & source_paths
    production_sources = reachable((source_paths - test_candidates).union(entrypoints))
    return test_candidates - production_sources


def global_auth_provider_errors(path: str, code: str, bindings: Mapping[str, str]) -> list[str]:
    """核对全局授权映射及事实注册表中显式注册的实现；命令专用编排可正常提供自己的实现。"""
    if not path.startswith(GLOBAL_AUTH + "/"):
        return []
    errors = []
    for pair in REGISTERED_PAIR.finditer(code):
        owner = resolved_rust_path(pair[1], bindings).split("::", 1)[0]
        if owner not in READ_MODELS:
            continue
        end = skip_balanced(code, pair.end() - 1, "(", ")")
        if not re.match(
            r"\s*\??\s*\)\s*(?:as\s+Arc\s*<\s*dyn\s+(?:erp_identity::)?(?:AccessMapping|AccessFactsPort)\s*>)?\s*,?\s*\)",
            code[end:],
        ):
            continue
        # 仅接受带 FactsBindings/MappingBindings 显式类型的局部变量，不从变量名称推断用途。
        before = re.split(r"\bfn\s+", code[:pair.start()])[-1]
        push = re.search(rf"(?<![.\w])({IDENT})\s*\.push\(\s*$", before)
        binding_type = None
        if push:
            # 同名变量重新绑定或定义块已经结束时，旧变量的类型不能用作证据。
            declarations = list(re.finditer(rf"\blet\s+(?:mut\s+)?{push[1]}\b", before))
            if declarations:
                rest = before[declarations[-1].end():]
                depth = 0
                for brace in re.finditer(r"[{}]", rest):
                    depth += 1 if brace[0] == "{" else -1
                    if depth < 0:
                        break
                typed = re.match(rf"\s*:\s*({RUST_PATH})\s*=", rest)
                if depth >= 0 and typed:
                    binding_type = typed[1]
        else:
            declarations = list(re.finditer(
                rf"\blet\s+(?:mut\s+)?{IDENT}\s*:\s*({RUST_PATH})\s*=\s*vec!\s*\[", before,
            ))
            if declarations:
                literal = declarations[-1]
                contents = before[literal.end():]
                start = pair.start() - len(contents) - 1
                # 当前元组须为该 vec! 的直接元素；其参数或已经结束的 vec! 中的数据不属于注册表。
                if skip_balanced(code, start, "[", "]") > pair.start() and all(
                    contents.count(opener) == contents.count(closer) for opener, closer in ("()", "{}", "[]")
                ):
                    binding_type = literal[1]
        if not binding_type:
            continue
        parts = resolved_rust_path(binding_type, bindings).split("::")
        module = list(Path(path).relative_to(GLOBAL_AUTH).with_suffix("").parts)
        if module[-1] in {"lib", "mod"}:
            module.pop()
        for part in parts:
            if part == "crate":
                module.clear()
            elif part == "super" and module:
                module.pop()
            elif part != "self":
                module.append(part)
        if module in (["FactsBindings"], ["MappingBindings"]):
            line = 1 + code.count("\n", 0, pair.start())
            errors.append(f"全局授权表注册了读模型提供方: {owner} ({pair[1]}): {path}:{line}")
    return errors


def read_model_source_errors(
    path: str, source: str, crate_aliases: Mapping[str, str], *, read_model: bool
) -> list[str]:
    """检查读模型的原始 Mongo 访问及注入的同层或编排实现。"""
    if is_excluded_path(path):
        return []
    code, _ = _code_and_literals(source)
    ranges, _ = find_test_ranges(code)
    code = mask_ranges(code, ranges)
    imports: dict[str, str] = {}
    extract_use_paths(code, imports)
    bindings = {**crate_aliases, **imports}
    if read_model:
        raw = READ_MONGO.search(code)
        if raw:
            return [f"读模型须通过领域查询读取数据: {path} ({raw.group()})"]
        bindings.setdefault("persistence_core", "persistence-core")
        for call in PATH_CALL.finditer(code):
            target = resolved_rust_path(call[1], bindings)
            parts = target.split("::")
            if target == "mongodb::Collection" and call[2] == "<":
                return [f"读模型直接使用 Mongo 集合: {path} ({target})"]
            if len(parts) >= 3 and parts[:2] in (["persistence-core", "aggregate"], ["persistence-core", "mongo_ops"]):
                if call[2] != "<" and (all(part[0].islower() for part in parts[2:]) or parts[-2:] == ["RowCursor", "open"]):
                    return [f"读模型须通过领域查询读取数据: {path} ({target})"]
        return []

    names = {
        local: resolved_rust_path(local, bindings).split("::", 1)[0]
        for local in bindings
    }
    owners = set(crate_aliases.values())
    names = {name: owner for name, owner in names.items() if owner in owners}
    errors = global_auth_provider_errors(path, code, bindings)
    for outer in CONSTRUCTOR.finditer(code):
        owner = names.get(outer[1].split("::", 1)[0])
        if owner in READ_MODELS:
            end = skip_balanced(code, outer.end() - 1, "(", ")")
            for inner in CONSTRUCTOR.finditer(code, outer.end(), end):
                other = names.get(inner[1].split("::", 1)[0])
                if other and other != owner:
                    line = 1 + code.count("\n", 0, outer.start())
                    errors.append(f"读模型构造时注入同层或编排实现: {owner} -> {other}: {path}:{line}")
    # 同一装配类型中，直接返回已知构造器的无参方法也能明确判定提供方；只追踪紧邻的局部绑定。
    for item in INHERENT_IMPL.finditer(code):
        body = code[item.end():block_end(code, item.end() - 1)]
        factories = {}
        for factory in SIMPLE_FACTORY.finditer(body):
            end = skip_balanced(body, factory.end() - 1, "(", ")")
            if body[end:].lstrip().startswith("}"):
                provider = names.get(factory[2].split("::", 1)[0])
                if provider:
                    factories[factory[1]] = provider
        if not factories:
            continue
        for outer in CONSTRUCTOR.finditer(body):
            owner = names.get(outer[1].split("::", 1)[0])
            if owner not in READ_MODELS:
                continue
            end = skip_balanced(body, outer.end() - 1, "(", ")")
            arguments = body[outer.end():end - 1]
            methods = set(re.findall(rf"\bself\.({IDENT})\(\s*\)", arguments))
            bound = FACTORY_BINDING.search(body[:outer.start()])
            if bound and re.search(rf"(?:^|,)\s*{bound[1]}\s*(?:,|$)", arguments):
                methods.add(bound[2])
            for method in sorted(methods & factories.keys()):
                provider = factories[method]
                if provider != owner:
                    line = 1 + code.count("\n", 0, item.end() + outer.start())
                    errors.append(f"读模型使用同层或编排工厂: {owner} -> {method} -> {provider}: {path}:{line}")
    for impl in PORT_IMPL.finditer(code):
        trait, adapter = impl.group(1, 2)
        consumer = names.get(trait.split("::", 1)[0])
        if consumer not in READ_MODELS:
            continue
        # 检查适配器自身的字段、trait 实现及固有方法，允许同文件内独立的处理器分别查询不同读模型。
        bodies = [code[impl.end():block_end(code, impl.end() - 1)]]
        for item in re.finditer(rf"\b(?:struct|impl)\s+{adapter}\b[^;{{]*(\{{)", code):
            bodies.append(code[item.end():block_end(code, item.start(1))])
        identifiers = set(re.findall(IDENT, "\n".join(bodies)))
        providers = {names[name] for name in identifiers & names.keys()} - {consumer}
        for provider in sorted(providers):
            line = 1 + code.count("\n", 0, impl.start())
            errors.append(f"读模型 Port 注入了同层或编排实现: {consumer} -> {adapter} -> {provider}: {path}:{line}")
    return errors


# 检查 BPM 源码是否引用 ERP、I/O、时钟或 ID 生成符号，防止通用流程计算依赖业务或外部状态。
def scan_bpm_source(path: str, source: str) -> list[str]:
    if BPM_FORBIDDEN_RE.search(source):
        return [f"BPM 源码包含禁止的 ERP/I-O/时钟/ID 生成符号: {path}"]
    return []


# 按本域与外域的集合清单检查仓储源码，阻断借集合名字面量绕过领域所有权的访问。
def scan_foreign_collections(path: str, source: str, own: set[str], foreign: set[str]) -> list[str]:
    errors: list[str] = []
    for match in re.finditer(r'"([a-z][a-z0-9_]*)"', source):
        name = match.group(1)
        if name in foreign and name not in own:
            errors.append(f"领域仓储访问外域集合 {name}: {path}")
    return errors


# 识别 `repository/` 与 `repository.rs`，供 Service/Process 门禁排除实际拥有持久化职责的仓储模块。
def is_repository_source(path: str) -> bool:
    normalized = "/" + path.replace("\\", "/").strip("/") + "/"
    return "/repository/" in normalized or Path(path).name == "repository.rs"


# 收集指定仓储目录声明的集合名字面量，作为核对 crate 集合所有权的源码依据。
def crate_collection_literals(repo_root: Path) -> set[str]:
    owned: set[str] = set()
    if not repo_root.is_dir():
        return owned
    for path in repo_root.rglob("*.rs"):
        for match in COLLECTION_LITERAL.finditer(path.read_text(encoding="utf-8")):
            owned.add(match.group(2))
    return owned


# 定位领域规则夹具目录，使命令行自检不依赖调用时的工作目录。
def load_fixtures(root: Path) -> Path:
    return root / "domain-boundary-fixtures"


# 按 UTF-8 读取 Rust 或 JSON 规则输入，确保自检不受宿主默认编码影响。
def read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8")


# 核对规则的正例能通过、反例能触发阻断，避免门禁规则失效后仍将工作区判为通过。
def run_fixture_suite(fixture_dir: Path) -> CheckResult:
    result = CheckResult()
    if not fixture_dir.is_dir():
        result.errors.append(f"缺失夹具目录: {fixture_dir}")
        return result

    def require_empty(label: str, errors: Sequence[str]) -> None:
        if errors:
            result.errors.append(f"正向夹具不应失败 [{label}]: " + "; ".join(errors))

    def require_hit(label: str, errors: Sequence[str]) -> None:
        if not errors:
            result.errors.append(f"负向夹具必须非零退出 [{label}]")

    graph_pos = graph_from_packages(json.loads(read_text(fixture_dir / "graph_positive.json")))
    require_empty("graph_positive", forbidden_graph_errors(graph_pos))
    require_empty("wiring_forwards_executor", wiring_transaction_errors(
        "wiring.rs", "async fn save() { service.save(command, transaction_executor).await }",
    ))
    require_hit("wiring_opens_transaction", wiring_transaction_errors(
        "wiring.rs", "async fn save() { db.with_transaction(|ex| service.save(command, ex)).await }",
    ))
    mongo_positive = "application_mongo_positive.rs"
    require_empty(mongo_positive, application_mongo_errors(mongo_positive, read_text(fixture_dir / mongo_positive)))
    collection_options = "application_mongo_collection_options_negative.rs"
    require_hit(collection_options, application_mongo_errors(collection_options, read_text(fixture_dir / collection_options)))
    mongo_negative = read_text(fixture_dir / "application_mongo_negative.rs")
    for path in (
        "application/core/src/module.rs",
        "application/core/src/module_tests.rs",
        "application/core/src/tests/module.rs",
    ):
        require_hit(path, application_mongo_errors(path, mongo_negative))
    require_empty("application_cfg_test", application_mongo_errors(
        "application/core/src/test_fixture.rs", "#![cfg(test)]\n" + mongo_negative,
    ))
    for label, source, aliases in (
        ("collection_find", "async fn load(rows: mongodb::Collection<Row>) { rows.find(Default::default()).await; }", {}),
        ("qualified_find_one", "fn load() { mongodb :: Collection :: find_one(rows, filter); }", {}),
        ("aliased_collection_find", "use driver::{Collection as Rows}; fn load() { Rows::<Row>::find(rows, filter); }", {"driver": "mongodb"}),
        ("aliased_qualified_find", "use mongodb as driver; fn load() { driver::Collection::find(rows, filter); }", {}),
        ("extern_aliased_find", "extern crate mongodb as driver; fn load() { driver::Collection::find(rows, filter); }", {}),
        ("database_collection", "fn load(db: &mongodb::Database) { mongodb::Database::collection::<Row>(db, name).find(filter); }", {}),
        ("imported_database", "use mongodb::Database; fn load() { Database::collection_with_options::<Row>(db, name, options); }", {}),
        ("aliased_sync_database", "use driver::sync::{Database as Db}; fn load() { Db::collection::<Row>(db, name); }", {"driver": "mongodb"}),
        ("database_type_alias", "use mongodb::Database; type Db = Database; fn load() { Db::aggregate(db, stages); }", {}),
        ("inferred_find_one_and_delete", "fn load() { rows.find_one_and_delete(filter); }", {}),
        ("repository_exists", "async fn load() { rows.exists(filter, executor).await; }", {}),
        ("spaced_find_one", "fn load() { rows.\nfind_one(filter); }", {}),
        ("spaced_write", "fn store() { rows. /* comment */ insert_one(row); }", {}),
    ):
        require_hit(label, application_mongo_errors(f"application/core/src/{label}.rs", source, aliases))
    registered = message_declarations(read_text(fixture_dir / "index_conflict_messages.rs"))["catalog"]
    declared = unique_index_names(read_text(fixture_dir / "index_conflict_declarations.rs"))
    require_empty("index_conflict_declarations", sorted(declared - registered))
    if registered - declared != {"uk_renamed"}:
        result.errors.append("冲突提示检查必须识别实际唯一索引，并拒绝已改名、非唯一和仅测试使用的索引")
    root_path = Path("application/auth-wiring/src/lib.rs").resolve()
    fixture_path = root_path.with_name("fixture.rs")
    child_path = root_path.parent / "fixture" / "child.rs"
    fixture_sources = [(fixture_path, "mod child;\n" + mongo_negative), (child_path, mongo_negative)]
    test_module = "#[cfg(test)] mod fixture;\n"
    if external_test_modules([(root_path, test_module), *fixture_sources]) != {fixture_path, child_path}:
        result.errors.append("应用组合层应排除仅由 cfg(test) 声明引入的外置模块及子模块")
    shared_module = '#[cfg(not(test))]\n#[path = "fixture.rs"]\nmod production;\n'
    shared_sources = [(root_path, test_module + shared_module), *fixture_sources]
    require_empty("application_shared_external_module", external_test_modules(shared_sources))
    conditional_module = '#[cfg_attr(not(test), path = "fixture.rs")] mod production;\n'
    require_empty("application_shared_conditional_path", external_test_modules(
        [(root_path, test_module + conditional_module), *fixture_sources],
    ))
    require_empty("application_shared_target", external_test_modules(
        [(root_path, test_module), *fixture_sources], [fixture_path],
    ))
    for name in (
        "graph_negative_application_to_bin.json",
        "graph_negative_auth_wiring_to_read_model.json",
        "graph_negative_ocr_to_domain.json",
        "graph_negative_domain_to_ocr.json",
        "graph_negative_domain_to_ai.json",
        "graph_negative_domain_to_domain.json",
        "graph_negative_runtime_to_demo_data.json",
        "graph_negative_support_to_core_domain.json",
        "graph_negative_read_model_to_read_model.json",
        "graph_negative_identity_to_domain.json",
        "graph_negative_foundation_to_identity.json",
        "graph_negative_permissions_io.json",
        "graph_negative_platform_to_identity.json",
        "graph_negative_foundation_to_business.json",
        "graph_negative_bpm_io.json",
        "graph_negative_domain_to_recognition.json",
        "graph_negative_process_to_recognition.json",
        "graph_negative_recognition_to_process.json",
        "graph_negative_recognition_to_domain.json",
    ):
        graph = graph_from_packages(json.loads(read_text(fixture_dir / name)))
        require_hit(name, forbidden_graph_errors(graph))

    shared_deps = graph_from_packages(
        json.loads(read_text(fixture_dir / "graph_negative_shared_crate_dependencies.json"))
    )
    for edge in shared_deps.edges:
        label = f"{edge.from_package} -[{edge.kind}]-> {edge.to_package}"
        errors = forbidden_graph_errors(Graph(shared_deps.packages, [edge]))
        require_hit(label, errors)
        if edge.to_package in CORE_DOMAINS and not any("共享 crate 不得依赖核心业务域:" in error for error in errors):
            result.errors.append(f"核心业务域不得加入共享 crate 白名单 [{label}]")

    aliases = {
        "customer_query": "erp-read-customer", "erp_read_sales": "erp-read-sales",
        "order_flow": "erp-order-to-cash",
    }
    for fixture, is_read, assertion in (
        ("read_provider_positive.rs", False, require_empty),
        ("read_provider_negative.rs", False, require_hit),
        ("read_constructor_negative.rs", False, require_hit),
        ("read_upper_constructor_negative.rs", False, require_hit),
        ("read_upper_port_negative.rs", False, require_hit),
        ("read_upper_factory_negative.rs", False, require_hit),
        ("read_mongo_positive.rs", True, require_empty),
        ("read_mongo_negative.rs", True, require_hit),
    ):
        source = read_text(fixture_dir / fixture)
        assertion(fixture, read_model_source_errors(fixture, source, aliases, read_model=is_read))

    auth_aliases = {**aliases, "reporting": "erp-read-reporting"}
    registration = read_text(fixture_dir / "global_auth_read_provider_negative.rs")
    for path in (GLOBAL_AUTH + "/sales.rs", GLOBAL_AUTH + "/lib.rs"):
        require_hit(path, read_model_source_errors(path, registration, auth_aliases, read_model=False))
    literal = """use reporting::Quality as Q;
    use super::FactsBindings;
    fn bindings() {
        let entries: FactsBindings = vec![
            (other::KEY, Arc::new(domain::Source::new())),
            (internal::QUALITY, Arc::new(Q::new()) as Arc<dyn AccessFactsPort>),
        ];
    }"""
    require_hit("显式注册事实端口", read_model_source_errors(
        GLOBAL_AUTH + "/registry.rs", literal, auth_aliases, read_model=False,
    ))
    require_hit("非首个事实注册", read_model_source_errors(GLOBAL_AUTH + "/registry.rs",
        literal.replace(" as Arc<dyn AccessFactsPort>", ""), auth_aliases, read_model=False,
    ))
    require_empty("普通 handler 可构造读取服务", read_model_source_errors(
        "bin/http/core/src/http/handler.rs", registration, auth_aliases, read_model=False,
    ))
    require_empty("全局授权允许领域及命令专用编排实现", read_model_source_errors(
        GLOBAL_AUTH + "/sales.rs", read_text(fixture_dir / "global_auth_provider_positive.rs"),
        auth_aliases, read_model=False,
    ))
    require_hit("read_mongo_import_alias", read_model_source_errors(
        "repository.rs", "use persistence_core::{aggregate as query}; fn load() { query::rows(c, p, ex); }", {}, read_model=True,
    ))
    require_hit("read_mongo_imported_function", read_model_source_errors(
        "repository.rs", "use persistence_core::mongo_ops::find_many as scan; fn load() { scan(c, f, ex); }",
        {}, read_model=True,
    ))
    require_hit("read_mongo_dependency_alias", read_model_source_errors(
        "repository.rs", "use driver as db; fn load(c: db::Collection<Row>) {}",
        {"driver":"mongodb"}, read_model=True,
    ))
    for source, target, forbidden in (
        ("erp-workflow", "erp-identity", False),
        ("erp-catalog", "erp-audit", False),
        ("erp-catalog", "erp-support", False),
        ("erp-supplier", "erp-notification", False),
        ("erp-support", "erp-audit", False),
        ("erp-identity", "erp-workflow", True),
        ("erp-identity", "erp-audit", True),
        ("erp-audit", "erp-sales", True),
        ("erp-audit", "erp-support", True),
        ("erp-notification", "erp-audit", True),
        ("erp-support", "erp-contract", True),
        ("erp-support", "erp-notification", True),
        ("erp-sales", "erp-procurement", True),
    ):
        if forbidden_domain_dependency(source, target) != forbidden:
            expected = "拒绝" if forbidden else "允许"
            result.errors.append(f"领域源码依赖应{expected}: {source} -> {target}")

    entity_pos = read_text(fixture_dir / "entity_positive.rs")
    require_empty("entity_positive", scan_entity_source("entity_positive.rs", entity_pos, money_exception=False))
    money_pos = read_text(fixture_dir / "entity_money_positive.rs")
    require_empty(
        "entity_money_positive",
        scan_entity_source("entity_money_positive.rs", money_pos, money_exception=True),
    )
    require_hit(
        "entity_negative_bson.rs",
        scan_entity_source(
            "entity_negative_bson.rs",
            read_text(fixture_dir / "entity_negative_bson.rs"),
            money_exception=False,
        ),
    )
    require_hit(
        "entity_negative_http.rs",
        scan_entity_source(
            "entity_negative_http.rs",
            read_text(fixture_dir / "entity_negative_http.rs"),
            money_exception=False,
        ),
    )

    require_empty(
        "service_positive.rs",
        scan_service_mongo("service_positive.rs", read_text(fixture_dir / "service_positive.rs")),
    )
    xml_document = "use roxmltree::Document as XmlDocument; fn parse() -> XmlDocument { todo!() }"
    require_empty("service_xml_document", scan_service_mongo("service_xml_document.rs", xml_document))
    require_empty("service_test_module", scan_service_mongo("service/tests/behavior.rs", "#![cfg(test)]\nuse mongodb::bson::doc;"))
    grouped_xml = "use roxmltree::{Document as XmlDocument, ParsingOptions}; fn parse() -> XmlDocument { todo!() }"
    require_empty("service_grouped_xml", scan_service_mongo("service_xml_document.rs", grouped_xml))
    require_hit(
        "service_xml_document_with_bson",
        scan_service_mongo("service_xml_document.rs", xml_document + " fn filter() -> Document { todo!() }"),
    )
    require_hit(
        "service_negative_mongo.rs",
        scan_service_mongo(
            "service_negative_mongo.rs", read_text(fixture_dir / "service_negative_mongo.rs")
        ),
    )

    service_cases = json.loads(read_text(fixture_dir / "service_seven_rules.json"))
    for rule, sample in service_cases.items():
        if not SERVICE_MONGO_RULES[rule].search(sample):
            result.errors.append(f"新增 Service 规则负例未命中: {rule}")
        require_hit(rule, scan_service_mongo(f"service/{rule}.rs", sample))

    grouped = read_text(fixture_dir / "source_grouped_use_negative.rs")
    paths = extract_use_paths(grouped)
    required_paths = {
        "erp_sales::entity::SalesOrder",
        "erp_sales::dto::SubmitSalesOrderRequest",
        "erp_sales::dto::Line",
        "erp_finance::entity::Invoice",
        "erp_finance::service::ReceivableService",
    }
    if not required_paths <= set(paths):
        result.errors.append(f"grouped use 夹具未展开: {paths}")
    alias = extract_use_paths(read_text(fixture_dir / "source_alias_use_negative.rs"))
    if "erp_sales::service::SalesOrderService" not in alias:
        result.errors.append(f"别名 use 夹具未解析: {alias}")

    require_empty("bpm_positive.rs", scan_bpm_source("bpm_positive.rs", read_text(fixture_dir / "bpm_positive.rs")))
    require_hit(
        "bpm_negative_io.rs",
        scan_bpm_source("bpm_negative_io.rs", read_text(fixture_dir / "bpm_negative_io.rs")),
    )

    require_empty(
        "repo_positive.rs",
        scan_foreign_collections(
            "repo_positive.rs",
            read_text(fixture_dir / "repo_positive.rs"),
            {"customer_accounts"},
            {"sales_orders"},
        ),
    )
    if not is_repository_source("crates/read-models/erp-read-workbench/src/fulfillment_queue/repository.rs"):
        result.errors.append("repository.rs 文件应视为仓储源")
    if is_repository_source("crates/erp-workflow/src/service/approval/scope.rs"):
        result.errors.append("service 源不应视为仓储源")
    require_hit(
        "repo_negative_foreign_collection.rs",
        scan_foreign_collections(
            "repo_negative_foreign_collection.rs",
            read_text(fixture_dir / "repo_negative_foreign_collection.rs"),
            {"customer_accounts"},
            {"sales_orders"},
        ),
    )
    return result


def cargo_metadata(backend: Path) -> dict[str, Any]:
    """读取锁定且启用全部 feature 的 Cargo metadata（含解析图），供领域及其他源码门禁共用实际活动成员和依赖。"""
    proc = subprocess.run(
        [
            "cargo",
            "metadata",
            "--format-version",
            "1",
            "--all-features",
            "--locked",
            "--manifest-path",
            str(backend / "Cargo.toml"),
        ],
        cwd=str(backend),
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"cargo metadata 失败: {proc.stderr[-4000:]}")
    return json.loads(proc.stdout)


def check_workspace(backend: Path, metadata: Mapping[str, Any]) -> CheckResult:
    """基于实际活动成员执行领域依赖与源码检查。"""
    backend = backend.resolve()
    result = CheckResult()
    result.errors.extend(workspace_errors(backend, metadata, REQUIRED_PACKAGES))
    result.errors.extend(check_duplicate_index_messages(backend))
    directories, directory_errors = member_directories(backend, metadata)
    result.errors.extend(directory_errors)
    if result.errors:
        return result
    source_cache: dict[Path, str] = {}

    def read_cached(path: Path) -> str:
        text = source_cache.get(path)
        if text is None:
            text = path.read_text(encoding="utf-8")
            source_cache[path] = text
        return text

    active_paths = active_source_paths(metadata)
    application = backend / "application"
    application_paths = [path for path in active_paths if path.is_relative_to(application)]
    members = set(metadata.get("workspace_members") or [])
    packages = [package for package in metadata.get("packages") or [] if package["id"] in members]
    mongo_aliases = {
        directories[package["name"]]: {
            crate_ident(dep.get("rename") or dep["name"]): dep["name"]
            for dep in package.get("dependencies") or []
            if dep["name"] == "mongodb"
        }
        for package in packages
        if directories[package["name"]].is_relative_to(application)
    }
    application_entrypoints = {
        Path(target["src_path"]).resolve()
        for package in packages
        if directories[package["name"]] in mongo_aliases
        for target in package.get("targets") or []
        if "test" not in (target.get("kind") or [])
    }
    application_tests = external_test_modules(
        ((path, read_cached(path)) for path in application_paths),
        application_entrypoints,
    )
    for path in application_paths:
        if path in application_tests:
            continue
        relative = path.relative_to(backend).as_posix()
        source = read_cached(path)
        crate_aliases = next((mongo_aliases[parent] for parent in path.parents if parent in mongo_aliases), {})
        result.errors.extend(application_mongo_errors(relative, source, crate_aliases))
        if not path.is_relative_to(application / "runtime"):
            result.errors.extend(wiring_transaction_errors(
                relative, source,
            ))
    graph = graph_from_metadata(metadata)
    result.errors.extend(forbidden_graph_errors(graph))
    result.errors.extend(_cycle_notes(graph, sorted(graph.packages)))
    present_planned = sorted(graph.packages & PLANNED_DOMAIN_PACKAGES)
    if not present_planned:
        result.notes.append(
            "planned domain crates not present; forbidden-edge contract loaded; "
            "current workspace has no instantiated domain isolation to certify"
        )
    else:
        result.notes.append("instantiated planned crates: " + ", ".join(present_planned))

    test_targets: list[str] = []
    ident_map = {crate_ident(pkg["name"]): pkg["name"] for pkg in metadata.get("packages") or []}
    for package in packages:
        name = package["name"]
        aliases = {
            crate_ident(dep.get("rename") or dep["name"]): dep["name"]
            for dep in package.get("dependencies") or []
            if dep["name"] in COMPOSITION or (name in READ_MODELS and dep["name"] in {"persistence-core", "mongodb"})
        }
        if name in READ_MODELS or ((name in {"erp-app", "erp-auth-wiring"} or len(aliases) >= 2) and READ_MODELS.intersection(aliases.values())):
            for path in (directories[name] / "src").rglob("*.rs"):
                if path in application_tests:
                    continue
                source = read_cached(path)
                if name in READ_MODELS or any(alias in source for alias in aliases):
                    result.errors.extend(read_model_source_errors(
                        path.relative_to(backend).as_posix(), source, aliases, read_model=name in READ_MODELS,
                    ))
        for target in package.get("targets") or []:
            if "test" in (target.get("kind") or []):
                test_targets.append(f"{package['name']}::{target.get('name')}")
    if test_targets:
        result.errors.append(
            "workspace 仍注册 kind=test 集成目标（autotests=false 未生效）: "
            + ", ".join(test_targets[:20])
        )
    else:
        result.notes.append("cargo metadata 无 kind=test 集成目标")

    paths_by_src: dict[Path, list[Path]] = defaultdict(list)
    if active_paths:
        src_roots = {directories[name] / "src" for name in present_planned}
        if "bpm" in directories:
            src_roots.add(directories["bpm"] / "src")
        for path in active_paths:
            for parent in path.parents:
                if parent in src_roots:
                    paths_by_src[parent].append(path)
                    break

    repo_files_by_crate: dict[str, list[tuple[str, str]]] = {}
    for name in present_planned:
        crate_dir = directories[name]
        src = crate_dir / "src"
        repo_files: list[tuple[str, str]] = []
        crate_rs_paths = paths_by_src.get(src) if active_paths else list(src.rglob("*.rs"))
        for path in crate_rs_paths or ():
            rel = path.relative_to(backend).as_posix()
            text = read_cached(path)
            if "/repository/" in f"/{rel}/":
                repo_files.append((rel, text))
            is_entity = "/entity/" in f"/{rel}/" or path.parent.name == "entity" or rel.endswith("/entity.rs")
            use_paths = extract_use_paths(text) if (is_entity or name in BUSINESS_DOMAINS) else []
            for used in use_paths:
                root = root_crate(used)
                if not root:
                    continue
                package = ident_map.get(root)
                if forbidden_domain_dependency(name, package):
                    result.errors.append(f"领域源码依赖方向不允许 {used}: {rel}")
            if is_entity:
                money_exception = name == "erp-core" and path.name == "money.rs"
                result.errors.extend(
                    scan_entity_source(rel, text, money_exception=money_exception, use_paths=use_paths)
                )
            if ("/service/" in f"/{rel}/" or name in COMPOSITION) and not is_repository_source(rel):
                result.errors.extend(scan_service_mongo(rel, text))
        repo_files_by_crate[name] = repo_files

    bpm_src = directories.get("bpm", backend / "__missing_bpm__") / "src"
    if "bpm" in directories:
        bpm_rs_paths = paths_by_src.get(bpm_src) if active_paths else list(bpm_src.rglob("*.rs"))
        for path in bpm_rs_paths or ():
            rel = path.relative_to(backend).as_posix()
            result.errors.extend(scan_bpm_source(rel, read_cached(path)))

    crate_owned: dict[str, set[str]] = {}
    migrated = set()
    for name in present_planned:
        if name not in BUSINESS_DOMAINS:
            continue
        owned_set: set[str] = set()
        for _rel, text in repo_files_by_crate.get(name, ()):
            for match in COLLECTION_LITERAL.finditer(text):
                owned_set.add(match.group(2))
        crate_owned[name] = owned_set
        migrated |= owned_set
    for name in present_planned:
        if name not in BUSINESS_DOMAINS:
            continue
        own = crate_owned.get(name, set())
        foreign = migrated - own
        for rel, text in repo_files_by_crate.get(name, ()):
            result.errors.extend(
                scan_foreign_collections(rel, text, own, foreign)
            )

    return result


# 分别呈现规则自检和工作区结果，便于调用方区分门禁失效与业务源码违规。
def format_report(fixtures: CheckResult, workspace: CheckResult) -> str:
    lines = ["领域边界检查"]
    lines.append(f"夹具: errors={len(fixtures.errors)}")
    for note in fixtures.notes:
        lines.append(f"  夹具说明: {note}")
    for error in fixtures.errors:
        lines.append(f"  夹具失败: {error}")
    lines.append(f"工作区: errors={len(workspace.errors)}")
    for note in workspace.notes:
        lines.append(f"  说明: {note}")
    for error in workspace.errors:
        lines.append(f"  失败: {error}")
    if fixtures.errors or workspace.errors:
        lines.append("领域边界检查失败。")
    else:
        lines.append("领域边界检查通过（夹具自检通过；未伪造未实例化领域的隔离证据）。")
    return "\n".join(lines) + "\n"


def main(argv: Sequence[str] | None = None) -> int:
    """先验证领域边界规则；常规运行还核验实际依赖图和源码，并以退出码告知 CI 是否阻断。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", type=Path, required=True, help="backend 目录")
    parser.add_argument("--self-test-only", action="store_true", help="只运行临时纯工具夹具，不调用 Cargo")
    args = parser.parse_args(argv)
    backend = args.backend.resolve()
    fixture_dir = load_fixtures(Path(__file__).resolve().parent)
    fixtures = run_fixture_suite(fixture_dir)
    if args.self_test_only:
        for error in fixtures.errors:
            print(error, file=sys.stderr)
        print(f"仅工具自检：errors={len(fixtures.errors)}；未检查实际 workspace，未调用 Cargo")
        return 1 if fixtures.errors else 0
    try:
        metadata = cargo_metadata(backend)
        workspace = check_workspace(backend, metadata)
    except Exception as error:  # noqa: BLE001 — report as checker failure
        workspace = CheckResult(errors=[str(error)])
    sys.stdout.write(format_report(fixtures, workspace))
    return 1 if fixtures.errors or workspace.errors else 0


if __name__ == "__main__":
    sys.exit(main())
