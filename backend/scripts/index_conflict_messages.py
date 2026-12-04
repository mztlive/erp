"""Check conflict-message keys against production unique-index declarations."""

import re
from collections import Counter
from pathlib import Path

from audit_boundaries import block_end, find_test_ranges, is_excluded_path, mask_ranges
from cutover_workspace import _code_and_literals


INDEX_NAME = r'"(uk_[a-z0-9_]+)"'
OWNER = re.compile(r"\bpub\s+fn\s+(\w+)\s*\(\s*index_name\s*:\s*&str\s*\)[^{]*\{")
UNIQUE_HELPER = re.compile(rf"\b(?:unique|partial_unique|unique_partial)_index\s*\(\s*{INDEX_NAME}")
OPTIONS = re.compile(r"\bIndexOptions\s*::\s*builder\s*\(\s*\)(.*?)\.build\s*\(", re.S)
NAMED_OPTION = re.compile(rf"\.name\s*\(\s*{INDEX_NAME}")
UNIQUE_OPTION = re.compile(r"\.unique\s*\(\s*true\s*\)")


def production_index_tokens(source: str) -> str:
    """Keep index names as tokens while masking comments, other strings, and tests."""
    code, literals = _code_and_literals(source)
    ranges, _ = find_test_ranges(code)
    tokens = list(code)
    for offset, literal in literals:
        if re.fullmatch(INDEX_NAME, literal):
            tokens[offset:offset + len(literal)] = literal
    return mask_ranges("".join(tokens), ranges)


def unique_index_names(source: str) -> set[str]:
    code = production_index_tokens(source)
    names = set(UNIQUE_HELPER.findall(code))
    for options in OPTIONS.findall(code):
        if UNIQUE_OPTION.search(options):
            names.update(NAMED_OPTION.findall(options))
    return names


def message_declarations(source: str) -> dict[str, set[str]]:
    code = production_index_tokens(source)
    owners = {}
    for match in OWNER.finditer(code):
        start = match.end() - 1
        owners[match[1]] = set(re.findall(INDEX_NAME, code[start:block_end(code, start)]))
    all_names = set(re.findall(INDEX_NAME, code))
    if not all_names or all_names != set().union(*owners.values()):
        raise ValueError("冲突提示中的索引名必须登记在所属领域的映射函数中")
    return owners


def check_duplicate_index_messages(backend: Path) -> list[str]:
    crates = backend / "crates"
    dictionary = crates / "foundation/erp-query-error/src/duplicate.rs"
    try:
        owners = message_declarations(dictionary.read_text(encoding="utf-8"))
    except ValueError as error:
        return [f"{dictionary.relative_to(backend)}: {error}"]
    counts = Counter(index for registered in owners.values() for index in registered)
    errors = [f"冲突提示索引 {name} 已在多个领域登记" for name, count in sorted(counts.items()) if count > 1]
    for owner, registered in owners.items():
        src = crates / "domains" / f"erp-{owner}" / "src"
        files = sorted((src / "indexes").rglob("*.rs"))
        if (src / "indexes.rs").is_file():
            files.append(src / "indexes.rs")
        declared = set()
        for path in files:
            if not is_excluded_path(str(path.relative_to(src))):
                declared.update(unique_index_names(path.read_text(encoding="utf-8")))
        for name in sorted(registered - declared):
            errors.append(f"冲突提示索引 {name} 未在 erp-{owner} 声明为生产唯一索引")
    return errors
