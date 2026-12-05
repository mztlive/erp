#!/usr/bin/env python3
"""Reject business reads from audit and require explicit execution registration.

This lexical gate enforces exact source registrations. It does not replace
command behavior tests or establish runtime transaction/concurrency evidence.
"""

from __future__ import annotations

import argparse
from collections import Counter
from dataclasses import dataclass
import json
from pathlib import Path
import re
import sys
import unittest

from cutover_workspace import _code_and_literals


FN_NAME = re.compile(r"\bfn\s+(?:r#)?([A-Za-z_][A-Za-z0-9_]*)")
MOD_NAME = re.compile(r"mod\s+([A-Za-z_][A-Za-z0-9_]*)")
PUB_RE = re.compile(r"pub\b")
CFG_TEST = re.compile(
    r"#\s*!?\s*\[\s*cfg\s*\(\s*(?:test\s*\)|all\s*\((?:[^()]|\([^()]*\))*\btest\b)",
    re.S,
)
TEST_ATTR = re.compile(r"#\s*\[\s*(?:[A-Za-z_][A-Za-z0-9_]*::)*test\b")
SOURCE_ROOTS = ("application", "bin", "crates")
LIB_ENTRY = {"lib.rs", "main.rs", "mod.rs"}


# 越过 Unicode 空白，供可见性、属性和条目扫描从下一个有效 Rust 记号继续。
def skip_ws(code: str, index: int) -> int:
    length = len(code)
    while index < length and code[index].isspace():
        index += 1
    return index


# 跨过成对且可嵌套的定界符，返回闭合符后一位，供属性、可见性和函数体扫描定位边界。
def skip_balanced(code: str, index: int, opener: str, closer: str) -> int:
    if index >= len(code) or code[index] != opener:
        raise ValueError(f"期望 {opener!r}，实际 {code[index:index + 8]!r}")
    depth = 1
    pos = index + 1
    find = code.find
    while depth > 0:
        next_close = find(closer, pos)
        if next_close < 0:
            raise ValueError(f"{opener} 未闭合")
        next_open = find(opener, pos, next_close)
        if next_open >= 0:
            depth += 1
            pos = next_open + 1
        else:
            depth -= 1
            pos = next_close + 1
    return pos


# 跳过 `pub`、`pub(crate)`、`pub(super)` 或 `pub(in path)`，供测试条目扫描定位真实的声明起点。
def skip_vis(code: str, index: int) -> int:
    match = PUB_RE.match(code, index)
    if not match:
        return index
    index = skip_ws(code, match.end())
    if index < len(code) and code[index] == "(":
        return skip_ws(code, skip_balanced(code, index, "(", ")"))
    return index


# 读取当前位置的 `#[...]` 或 `#![...]`，返回起止偏移、文本和内部属性标志，供扫描区分文件级与条目级测试标记。
def parse_attr(code: str, index: int) -> tuple[int, int, str, bool] | None:
    if index >= len(code) or code[index] != "#":
        return None
    start = index
    index += 1
    index = skip_ws(code, index)
    inner = False
    if index < len(code) and code[index] == "!":
        inner = True
        index = skip_ws(code, index + 1)
    if index >= len(code) or code[index] != "[":
        return None
    end = skip_balanced(code, index, "[", "]")
    return start, end, code[start:end], inner


# 收集连续的外部属性并返回后续偏移，供测试范围检查将标记归属到紧随其后的条目；不消费内部属性。
def consume_attrs(code: str, index: int) -> tuple[list[str], int]:
    attrs: list[str] = []
    while True:
        index = skip_ws(code, index)
        parsed = parse_attr(code, index)
        if parsed is None or parsed[3]:
            return attrs, index
        attrs.append(parsed[2])
        index = parsed[1]


# 根据属性判断后续条目是否仅用于测试，避免把测试方法或模块计入生产源码。
def is_test_only_attrs(attrs: list[str]) -> bool:
    return any(CFG_TEST.match(attr) or TEST_ATTR.match(attr) for attr in attrs)


def find_block_or_semi(code: str, index: int) -> tuple[int, bool]:
    """定位声明的顶层 `{` 或 `;`，忽略嵌套 `<>()[]` 及 const 泛型块，供审计门禁区分定义和无体声明。"""
    angle = paren = square = brace = 0
    length = len(code)
    while index < length:
        char = code[index]
        if char == "<":
            angle += 1
        elif char == ">" and angle:
            angle -= 1
        elif char == "(":
            paren += 1
        elif char == ")" and paren:
            paren -= 1
        elif char == "[":
            square += 1
        elif char == "]" and square:
            square -= 1
        elif char == "{":
            if angle == paren == square == brace == 0:
                return index, True
            brace += 1
        elif char == "}" and brace:
            brace -= 1
        elif char == ";" and angle == paren == square == brace == 0:
            return index, False
        index += 1
    raise ValueError("item 缺少 `{` 或 `;`")


def block_end(code: str, start: int) -> int:
    """返回配对 `{...}` 的闭合符后一位，供测试区间和审计调用扫描截取原始正文。"""
    return skip_balanced(code, start, "{", "}")


# 跳过属性后的完整条目；遇到 `mod name;` 时还返回模块名，供门禁排除外置测试源码。
def consume_item(code: str, index: int) -> tuple[int, str | None]:
    index = skip_vis(code, skip_ws(code, index))
    index = skip_ws(code, index)
    mod = MOD_NAME.match(code, index)
    if mod:
        name = mod.group(1)
        pos, is_block = find_block_or_semi(code, mod.end())
        if is_block:
            return block_end(code, pos), None
        return pos + 1, name
    pos, is_block = find_block_or_semi(code, index)
    if is_block:
        return block_end(code, pos), None
    return pos + 1, None


# 判断文件开头的内部 `#![cfg(test)]` 是否令整个文件仅用于测试，供门禁整文件排除。
def crate_cfg_test(code: str) -> bool:
    index = skip_ws(code, 0)
    while True:
        parsed = parse_attr(code, index)
        if parsed is None:
            return False
        _start, end, text, inner = parsed
        if inner and CFG_TEST.match(text):
            return True
        if not inner:
            return False
        index = skip_ws(code, end)


def find_test_ranges(code: str) -> tuple[list[tuple[int, int]], list[str]]:
    """返回测试专用条目的原始偏移和外置模块名，供审计门禁排除测试且保留生产诊断位置。"""
    if crate_cfg_test(code):
        return [(0, len(code))], []
    ranges: list[tuple[int, int]] = []
    submods: list[str] = []
    index = 0
    length = len(code)
    while index < length:
        hash_pos = code.find("#", index)
        if hash_pos < 0:
            break
        index = hash_pos
        start = index
        try:
            attrs, after_attrs = consume_attrs(code, index)
        except ValueError:
            index += 1
            continue
        if not attrs:
            index += 1
            continue
        if not is_test_only_attrs(attrs):
            index = after_attrs if after_attrs > index else index + 1
            continue
        try:
            end, submod = consume_item(code, after_attrs)
        except ValueError:
            index = after_attrs if after_attrs > index else index + 1
            continue
        ranges.append((start, max(end, start + 1)))
        if submod:
            submods.append(submod)
        index = end if end > start else start + 1
    return ranges, submods


def mask_ranges(code: str, ranges: list[tuple[int, int]]) -> str:
    """将指定范围内的非换行字符替换为空格，使审计扫描忽略测试内容而不移动诊断行号。"""
    if not ranges:
        return code
    chunks: list[str] = []
    cursor = 0
    length = len(code)
    for start, end in ranges:
        start = max(cursor, min(start, length))
        end = max(start, min(end, length))
        if start > cursor:
            chunks.append(code[cursor:start])
        seg = code[start:end]
        chunks.append(" " * len(seg) if "\n" not in seg else "\n".join(" " * len(line) for line in seg.split("\n")))
        cursor = end
    if cursor < length:
        chunks.append(code[cursor:])
    return "".join(chunks)


def submodule_paths(parent: str, name: str) -> list[str]:
    """将 `mod name;` 解析为两个可能的 Rust 源文件路径，供审计门禁排除外置测试模块。"""
    path = Path(parent)
    base = path.parent if path.name in LIB_ENTRY else path.parent / path.stem
    return [(base / f"{name}.rs").as_posix(), (base / name / "mod.rs").as_posix()]


def is_excluded_path(path: str) -> bool:
    """识别测试、基准、示例与常规测试模块路径，供生产源码门禁跳过非生产文件。"""
    parts = Path(path).parts
    stem = Path(path).stem
    return (
        "tests" in parts
        or "examples" in parts
        or "benches" in parts
        or stem in {"tests", "test"}
        or stem.endswith("_test")
        or stem.endswith("_tests")
    )


WRITE_OPERATIONS = {"create", "create_many_ordered"}
ACCESSOR = re.compile(r"\.\s*(audit_logs|audit_events|audit_attempts)\s*\(\s*\)")
OPERATION = re.compile(r"\s*\.\s*([A-Za-z_][A-Za-z0-9_]*)\s*(?:\(|::)")
FUNCTION = re.compile(r"\bfn\s+(?:r#)?([A-Za-z_][A-Za-z0-9_]*)\b")
RECEIPT_IMPORT = re.compile(r"\buse\s+erp_audit\s*::[^;]*\bCommandReceiptServiceExt\b[^;]*;", re.S)
RETIRED_READERS = re.compile(
    r"\b(?:CommandReceiptServiceExt|CommandReceiptFact|CommandReceiptMatch|SeparationAuditFact|"
    r"find_command_receipts_by_ids|list_separation_facts_by_resources|list_work_item_creation_audits|"
    r"list_successful_work_item_fact_audits|list_master_mapping_task_histories|list_master_mapping_task_history)\b"
)


ENTRY_CALL = re.compile(r"""(?x)
(?P<context>\b(?:BusinessEventContext|AuditLog|PreparedWorkflowAudit|AuditEvent|AuditLogService)\s*::\s*(?:new|success_resource_data|resource(?:_with_(?:message|id))?))\s*\(
|(?P<prepared>\bPreparedBusinessAudit\s*::\s*(?:from_log|resource(?:_with_message)?))\s*\(
|(?P<function>\b(?:prepare_business_log|run_audited|run_audited_event|execute_audited|execute_prepared|persist_prepared|persist_log|persist_logs|record_login_audit|finish_attempt|attempt_context|record_command_attempt))\s*(?:::<[^;{}]+>)?\s*\(
|(?P<factory>\.\s*(?:resource_log(?:_with_(?:message|id))?|prepare_resource_log))\s*\(
|(?P<port>\b(?:audit|audit_port|sink)\s*\.\s*(?:persist(?:_attempt)?|validate))\s*\(
|(?P<owned>\.\s*(?:audit_logs|audit_events|audit_attempts)\s*\(\s*\)\s*\.\s*(?:create|create_many_ordered))\s*\(
|(?P<identity>\.\s*(?:with_audited_write|build_audit_event|prepare_audit_event|refresh_policy|attempt))\s*\(
|(?P<lifecycle>\.\s*(?:run_audited|run_audited_event|run_system_policy_transaction|run_authorized_policy_transaction|run_authorized_audited_policy_transaction|run_policy_transaction_at_revision|run_optional_policy_transaction|finish_policy_transaction))\s*(?:::<[^;{}]+>)?\s*\(
""")

@dataclass(frozen=True, order=True)
class Dependency:
    """One narrow source boundary requiring an explicit exit condition."""

    path: str
    function: str
    operation: str


# 解码 Rust 集合名，保留原始字符串语义。审计依赖扫描用它识别以字节或转义形式写出的审计集合名。
def literal_value(literal: str) -> str | None:
    raw = re.fullmatch(r'(?:br|r)(?P<hashes>#{0,255})"(?P<value>.*)"(?P=hashes)', literal, re.S)
    if raw:
        return raw.group("value")
    quoted = re.fullmatch(r'b?"(.*)"', literal, re.S)
    if not quoted:
        return None
    return re.sub(
        r'\\(?:x([0-9a-fA-F]{2})|u\{([0-9a-fA-F_]{1,8})\})',
        lambda match: chr(int((match.group(1) or match.group(2)).replace("_", ""), 16)),
        quoted.group(1),
    )


ENTRY_FAST_KEYWORDS = (
    "BusinessEventContext",
    "AuditLog",
    "PreparedWorkflowAudit",
    "AuditEvent",
    "AuditLogService",
    "prepare_business_log",
    "run_audited",
    "execute_audited",
    "execute_prepared",
    "persist_log",
    "record_login_audit",
    "finish_attempt",
    "attempt_context",
    "record_command_attempt",
    "resource_log",
    "prepare_resource_log",
    "audit_logs",
    "audit_events",
    "audit_attempts",
    "with_audited_write",
    "build_audit_event",
    "prepare_audit_event",
    "refresh_policy",
    ".attempt",
    "run_system_policy_transaction",
    "run_authorized_policy_transaction",
    "run_authorized_audited_policy_transaction",
    "run_policy_transaction_at_revision",
    "run_optional_policy_transaction",
    "finish_policy_transaction",
)
PORT_OR_ATTEMPT_RE = re.compile(
    r"\b(?:audit|audit_port|sink)\s*\.\s*(?:persist(?:_attempt)?|validate)\s*\(|\.\s*attempt\s*\("
)
DEP_KEYWORDS = (
    "audit_logs",
    "audit_events",
    "audit_attempts",
    "CommandReceipt",
    "SeparationAuditFact",
    "find_command_receipts_by_ids",
    "list_separation_facts_by_resources",
    "list_work_item_creation_audits",
    "list_successful_work_item_fact_audits",
    "list_master_mapping_task_histor",
    "AUDIT_LOGS",
    "AUDIT_EVENTS",
    "AUDIT_ATTEMPTS",
    "AuditLogRepository",
    "AuditAttemptRepository",
    "\\x",
    "\\u",
)
CFG_TEST_MOD_SEMI_RE = re.compile(r"#\s*!?\s*\[\s*cfg[^\]]*\btest\b[\s\S]{0,240}?\bmod\s+[A-Za-z_][A-Za-z0-9_]*\s*;")


def _has_dep_candidate(text: str) -> bool:
    return (
        "audit_logs" in text
        or "audit_events" in text
        or "audit_attempts" in text
        or "CommandReceipt" in text
        or "SeparationAuditFact" in text
        or "find_command_receipts_by_ids" in text
        or "list_separation_facts_by_resources" in text
        or "list_work_item_creation_audits" in text
        or "list_successful_work_item_fact_audits" in text
        or "list_master_mapping_task_histor" in text
        or "AUDIT_LOGS" in text
        or "AUDIT_EVENTS" in text
        or "AUDIT_ATTEMPTS" in text
        or "AuditLogRepository" in text
        or "AuditAttemptRepository" in text
        or "\\x" in text
        or "\\u" in text
    )


def _has_entry_candidate(text: str, path: str) -> bool:
    return (
        "BusinessEventContext" in text
        or "AuditLog" in text
        or "PreparedWorkflowAudit" in text
        or "PreparedBusinessAudit" in text
        or "AuditEvent" in text
        or "prepare_business_log" in text
        or "run_audited" in text
        or "execute_audited" in text
        or "execute_prepared" in text
        or "persist_prepared" in text
        or "persist_log" in text
        or "record_login_audit" in text
        or "finish_attempt" in text
        or "attempt_context" in text
        or "record_command_attempt" in text
        or "resource_log" in text
        or "prepare_resource_log" in text
        or "audit_logs" in text
        or "audit_events" in text
        or "audit_attempts" in text
        or "with_audited_write" in text
        or "build_audit_event" in text
        or "prepare_audit_event" in text
        or "refresh_policy" in text
        or "_policy_transaction" in text
        or "finish_policy_transaction" in text
        or (
            path == "crates/orchestration/erp-supplier-catalog/src/integration_resolution/transaction.rs"
            and "with_transaction" in text
        )
        or (("audit" in text or "sink" in text) and ("persist" in text or "validate" in text))
        or ("attempt" in text and "." in text and bool(PORT_OR_ATTEMPT_RE.search(text)))
    )


# 为审计读写和执行入口扫描提供 `(masked_code, literals, test_ranges)`；复用预处理结果，避免重复分词和定位测试项。
def _prepare_source(
    source: str,
    prepared: tuple[str, list[tuple[int, str]], list[tuple[int, int]]] | None = None,
) -> tuple[str, list[tuple[int, str]], list[tuple[int, int]]]:
    if prepared is not None:
        return prepared
    code, literals = _code_and_literals(source)
    ranges, _ = find_test_ranges(code)
    return mask_ranges(code, ranges), literals, ranges


# 统计生产源码中的直接审计读写、裸集合访问和已退役回执适配器，供门禁按路径、函数和操作核对登记。
def dependencies(
    source: str,
    path: str,
    prepared: tuple[str, list[tuple[int, str]], list[tuple[int, int]]] | None = None,
) -> Counter[Dependency]:
    code, literals, ranges = _prepare_source(source, prepared)
    findings: Counter[Dependency] = Counter()
    accessors = list(ACCESSOR.finditer(code))
    if accessors:
        functions = list(FUNCTION.finditer(code))
        for accessor in accessors:
            operation = OPERATION.match(code, accessor.end())
            name = operation.group(1) if operation else "escaped_repository"
            owner = next((fn.group(1) for fn in reversed(functions) if fn.start() < accessor.start()), "module")
            findings[Dependency(path, owner, f"{accessor.group(1)}.{name}")] += 1
    if "CommandReceiptServiceExt" in code and RECEIPT_IMPORT.search(code):
        findings[Dependency(path, "module", "legacy_command_receipt_adapter")] += 1
    if RETIRED_READERS.search(code):
        findings[Dependency(path, "module", "retired_audit_business_reader")] += 1
    owns_audit = path.startswith("crates/domains/erp-audit/") or path.startswith("crates/domains/erp-identity/")
    if not owns_audit:
        if "AUDIT_" in code or "AuditLogRepository" in code or "AuditAttemptRepository" in code:
            if re.search(r"\b(?:AUDIT_LOGS|AUDIT_EVENTS|AUDIT_ATTEMPTS|AuditLogRepository|AuditAttemptRepository)\b", code):
                findings[Dependency(path, "module", "raw_audit_repository")] += 1
        for position, value in literals:
            if (
                "audit_" in value or "\\" in value
            ) and literal_value(value) in {"audit_logs", "audit_events", "audit_attempts"} and not any(
                start <= position < end for start, end in ranges
            ):
                findings[Dependency(path, "module", "raw_audit_collection")] += 1
    return findings


# 读取并校验逐项审计边界登记，供门禁核对访问次数、展示与写入策略，以及既有边界的退出条件。
def load_registry(path: Path) -> dict[Dependency, dict]:
    document = json.loads(path.read_text(encoding="utf-8"))
    if document.get("schema_version") != 1:
        raise ValueError("审计依赖登记 schema_version 必须为 1")
    registered = {}
    for row in document["boundaries"]:
        boundary = Dependency(row["path"], row["function"], row["operation"])
        if boundary in registered or row["max_occurrences"] < 1:
            raise ValueError(f"重复或无效边界: {boundary}")
        if row["policy"] not in {"Display", "Audited", "Exempt"}:
            raise ValueError(f"未声明边界政策: {boundary}")
        if not row["contract_items"] or not row["removal_condition"].strip():
            raise ValueError(f"缺少合同范围或退出条件: {boundary}")
        if "*" in row["path"] or row["path"].startswith("/") or ".." in Path(row["path"]).parts:
            raise ValueError(f"禁止通配或越界路径: {boundary}")
        is_write = boundary.operation.split(".")[-1] in WRITE_OPERATIONS
        if is_write == (row["policy"] == "Display"):
            raise ValueError(f"展示和持久化策略错配: {boundary}")
        registered[boundary] = row
    return registered


# 收集应用和 crate 的 Rust 源码，排除归档及外置测试模块；内联测试留给后续扫描按源码偏移屏蔽。
def production_sources(backend: Path) -> dict[str, str]:
    sources = {}
    test_files = set()
    for root in SOURCE_ROOTS:
        for path in sorted((backend / root).rglob("*.rs")):
            relative = path.relative_to(backend).as_posix()
            if "src" not in Path(relative).parts or "archive" in Path(relative).parts or is_excluded_path(relative):
                continue
            source = path.read_text(encoding="utf-8")
            code, _ = _code_and_literals(source)
            _, submods = find_test_ranges(code)
            for name in submods:
                test_files.update(submodule_paths(relative, name))
            sources[relative] = source
    return {path: source for path, source in sources.items() if path not in test_files}


# 汇总生产源码的审计依赖及出现次数，供登记检查使用；逐文件扫描时排除内联测试。
def scan(sources: dict[str, str]) -> Counter[Dependency]:
    findings: Counter[Dependency] = Counter()
    for path, source in sources.items():
        findings.update(dependencies(source, path))
    return findings


# 对照登记核验审计读写，拒绝未登记或超出次数上限的访问，并要求移除已退出的登记。
def check(actual: Counter[Dependency], registered: dict[Dependency, dict]) -> list[str]:
    errors = []
    for dependency, count in sorted(actual.items()):
        row = registered.get(dependency)
        if row is None:
            errors.append(f"未登记审计读写: {dependency.path}::{dependency.function} {dependency.operation}")
        elif count > row["max_occurrences"]:
            errors.append(f"审计读写扩大: {dependency.path}::{dependency.function} {dependency.operation}")
    for dependency in registered:
        if dependency not in actual:
            errors.append(f"删除已退出边界登记: {dependency.path}::{dependency.function} {dependency.operation}")
    return errors


# 从实际函数体统计审计调用及定义位置；合并不同 `impl` 的同名方法，供入口门禁识别调用或位置变化。
def execution_entries(
    source: str,
    path: str,
    prepared: tuple[str, list[tuple[int, str]], list[tuple[int, int]]] | None = None,
) -> dict[tuple[str, str], dict]:
    code, _, _ = _prepare_source(source, prepared)
    entry_matches = [
        (m.start(), re.sub(r"\s+", "", next(group for group in m.groups() if group)))
        for m in ENTRY_CALL.finditer(code)
    ]
    is_special_tx = (
        path == "crates/orchestration/erp-supplier-catalog/src/integration_resolution/transaction.rs"
        and "with_transaction" in code
    )
    if not entry_matches and not is_special_tx:
        return {}
    actual: dict[tuple[str, str], Counter] = {}
    locations: Counter = Counter()
    for function in FN_NAME.finditer(code):
        try:
            start, has_body = find_block_or_semi(code, function.end())
            end = block_end(code, start) if has_body else None
        except ValueError:
            continue
        if not has_body:
            continue
        key = (path, function.group(1))
        locations[key] += 1
        calls = Counter(name for pos, name in entry_matches if start < pos < end - 1)
        if key == ("crates/orchestration/erp-supplier-catalog/src/integration_resolution/transaction.rs", "run_audited"):
            body = code[start + 1 : end - 1]
            calls[".with_transaction"] += len(re.findall(r"\.\s*with_transaction\s*\(", body))
        if calls:
            actual.setdefault(key, Counter()).update(calls)
    return {
        key: {"call_counts": dict(sorted(calls.items())), "location_count": locations[key]}
        for key, calls in actual.items()
    }


# 核对审计执行入口的策略、调用次数和位置数，阻断新增未登记、已变更或已退出但未清理的入口。
def check_execution_entries(
    backend: Path,
    sources: dict[str, str],
    prepared_map: dict[str, tuple[str, list[tuple[int, str]], list[tuple[int, int]]]] | None = None,
) -> list[str]:
    document = json.loads((backend / "scripts/audit-entrypoints.json").read_text(encoding="utf-8"))
    if document.get("schema_version") != 1:
        raise ValueError("审计执行入口登记 schema_version 必须为 1")
    registered = {}
    for row in document["entries"]:
        key = (row["path"], row["function"])
        if (key in registered or row["policy"] not in {"Audited", "Exempt"}
            or row["stage"] not in {"MetadataFactory", "Command", "Transaction", "PersistenceAdapter", "SpecialLifecycle"}
            or row["location_count"] < 1 or not row["reason"].strip()):
            raise ValueError(f"无效或重复审计入口: {key}")
        if "*" in row["path"] or row["path"].startswith("/") or ".." in Path(row["path"]).parts:
            raise ValueError(f"禁止通配或越界审计入口: {key}")
        if sorted(row["boundaries"]) != sorted(row["call_counts"]) or any(count < 1 for count in row["call_counts"].values()):
            raise ValueError(f"审计入口符号和次数不一致: {key}")
        registered[key] = row
    actual = {}
    for path, source in sources.items():
        actual.update(execution_entries(source, path, prepared_map[path] if prepared_map else None))
    errors = []
    for key, observed in actual.items():
        row = registered.get(key)
        if row is None:
            errors.append(f"未登记审计执行入口: {key[0]}::{key[1]}")
        elif row["call_counts"] != observed["call_counts"] or row["location_count"] != observed["location_count"]:
            errors.append(f"审计执行入口已变化: {key[0]}::{key[1]}")
    for key in registered.keys() - actual.keys():
        errors.append(f"删除已退出审计入口登记: {key[0]}::{key[1]}")
    return errors


class GateTests(unittest.TestCase):
    """Architecture fixtures exercise the actual lexical gate."""

    def test_attempts_are_subject_to_the_same_business_read_boundary(self):
        source = 'fn replay() { db.audit_attempts().find_by_id(id, ex); db.collection("audit_attempts"); }'
        self.assertEqual(dependencies(source, "sample.rs"), Counter({
            Dependency("sample.rs", "replay", "audit_attempts.find_by_id"): 1,
            Dependency("sample.rs", "module", "raw_audit_collection"): 1,
        }))

    def test_direct_collection_literals_cannot_escape_by_raw_or_encoded_strings(self):
        for literal in ['"audit_logs"', 'r#"audit_logs"#', 'b"audit_logs"', r'"\x61udit_logs"', r'"\u{61}udit_logs"']:
            source = f'fn replay() {{ db.collection({literal}); }}'
            self.assertEqual(dependencies(source, "sample.rs"), Counter({
                Dependency("sample.rs", "module", "raw_audit_collection"): 1,
            }))

    def test_ignores_literals_comments_tests_but_registers_write_boundary(self):
        source = '''
        fn write() {
            let text = "db.audit_logs().find_by_id(id, ex)";
            // db.audit_logs().find_by_id(id, ex);
            db.audit_logs().create(&event, ex);
        }
        #[cfg(test)] mod tests { fn read() { db.audit_logs().find_by_id(id, ex); } }
        '''
        self.assertEqual(dependencies(source, "sample.rs"), Counter({
            Dependency("sample.rs", "write", "audit_logs.create"): 1,
        }))

    def test_detects_multiline_reads_and_repository_escape(self):
        source = "fn replay() { db.audit_logs()\n.find_by_id(id, ex); let repo = db.audit_logs(); }"
        self.assertEqual(dependencies(source, "sample.rs"), Counter({
            Dependency("sample.rs", "replay", "audit_logs.find_by_id"): 1,
            Dependency("sample.rs", "replay", "audit_logs.escaped_repository"): 1,
        }))

    def test_new_boundary_increase_and_retired_registration_fail(self):
        dependency = Dependency("sample.rs", "replay", "audit_logs.find_by_id")
        registry = {dependency: {"max_occurrences": 1}}
        self.assertTrue(check(Counter({dependency: 2}), registry))
        self.assertTrue(check(Counter(), registry))
        self.assertTrue(check(Counter({dependency: 1}), {}))
        self.assertEqual(check(Counter({dependency: 1}), registry), [])

    def test_actual_entry_bodies_combine_impls_and_ignore_test_only_calls(self):
        source = """
        impl First { fn persist() { persist_log(db, log, ex); } }
        impl Second { fn persist() { sink.persist(log, ex); } }
        fn no_entry() { let literal = "persist_log(db, log, ex)"; }
        #[cfg(test)] mod tests { fn ignored() { run_audited(db, log, write); } }
        """
        observed = execution_entries(source, "sample.rs")
        self.assertEqual(observed, {("sample.rs", "persist"): {
            "call_counts": {"persist_log": 1, "sink.persist": 1}, "location_count": 2,
        }})

    def test_entry_factory_and_shared_executor_boundary_are_both_registered(self):
        observed = execution_entries(
            "fn commit() { actor.resource_log(action, kind, id); execute_audited(ctx, sink, ex, command); }",
            "sample.rs",
        )
        self.assertEqual(observed[("sample.rs", "commit")]["call_counts"], {
            ".resource_log": 1, "execute_audited": 1,
        })

    def test_prepared_business_audit_entrypoints_are_registered(self):
        source = """
        async fn write() {
            let audit = PreparedBusinessAudit::resource(actor, action, kind, id)?;
            erp_audit::execution::persist_prepared(db, &audit, executor).await?;
        }
        """
        self.assertTrue(_has_entry_candidate(source, "sample.rs"))
        self.assertEqual(execution_entries(source, "sample.rs"), {("sample.rs", "write"): {
            "call_counts": {"PreparedBusinessAudit::resource": 1, "persist_prepared": 1},
            "location_count": 1,
        }})

    def test_optional_policy_runner_remains_an_explicit_audit_entry(self):
        observed = execution_entries(
            "fn apply() { rbac.run_optional_policy_transaction(version, command); }",
            "sample.rs",
        )
        self.assertEqual(observed[("sample.rs", "apply")]["call_counts"], {
            ".run_optional_policy_transaction": 1,
        })

    def test_legacy_adapter_import_and_identity_display_are_distinct(self):
        source = "use erp_audit::{AuditExt, CommandReceiptServiceExt as _}; fn list() { db.audit_events().search_audit_events(f, ex); }"
        self.assertEqual(len(dependencies(source, "sample.rs")), 3)


def main() -> int:
    """运行审计门禁自检后，按两份登记核验生产审计读写和执行入口，防止新增业务反查或绕过统一写入的路径。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", type=Path, default=Path(__file__).resolve().parent.parent)
    args = parser.parse_args()
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(GateTests)
    if not unittest.TextTestRunner(stream=sys.stderr, verbosity=0).run(suite).wasSuccessful():
        return 1
    try:
        registered = load_registry(args.backend / "scripts/audit-boundaries.json")
        raw_sources: dict[str, str] = {}
        prepared_map: dict[str, tuple[str, list[tuple[int, str]], list[tuple[int, int]]]] = {}
        test_files: set[str] = set()
        dep_candidates: set[str] = set()
        entry_candidates: set[str] = set()
        for root in SOURCE_ROOTS:
            for path in sorted((args.backend / root).rglob("*.rs")):
                relative = path.relative_to(args.backend).as_posix()
                if "src" not in Path(relative).parts or "archive" in Path(relative).parts or is_excluded_path(relative):
                    continue
                source = path.read_text(encoding="utf-8")
                has_test_submod = "mod " in source and "test" in source and bool(CFG_TEST_MOD_SEMI_RE.search(source))
                has_dep = _has_dep_candidate(source)
                has_entry = _has_entry_candidate(source, relative)
                if not has_test_submod and not has_dep and not has_entry:
                    continue
                code, literals = _code_and_literals(source)
                ranges, submods = find_test_ranges(code)
                for name in submods:
                    test_files.update(submodule_paths(relative, name))
                if has_dep or has_entry:
                    raw_sources[relative] = source
                    prepared_map[relative] = (mask_ranges(code, ranges), literals, ranges)
                    if has_dep:
                        dep_candidates.add(relative)
                    if has_entry:
                        entry_candidates.add(relative)
        sources = {path: source for path, source in raw_sources.items() if path not in test_files}
        findings: Counter[Dependency] = Counter()
        for path in dep_candidates:
            if path in sources:
                findings.update(dependencies(sources[path], path, prepared_map[path]))
        errors = check(findings, registered)
        entry_sources = {path: sources[path] for path in entry_candidates if path in sources}
        errors.extend(check_execution_entries(args.backend, entry_sources, prepared_map))
    except (ValueError, OSError, KeyError) as error:
        errors = [str(error)]
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print("审计业务反查已退出；仅保留授权展示，运行及业务覆盖验收不由本门禁核销。")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
