#!/usr/bin/env bash
# 销售、客户、合同及审批工作流开发数据重置入口。
#
# 默认只读取并输出待处理记录计数；只有同时提供 --execute 与正确的
# --confirm-db 才允许写入。远程 MongoDB 还必须额外提供 --allow-remote。
{ set +x; } 2>/dev/null
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
DEFAULT_CONFIG_FILE="${BACKEND_DIR}/config.toml"
MONGOSH_SCRIPT="${SCRIPT_DIR}/reset-dev-business-data.mongosh.js"

CONFIG_FILE="${DEFAULT_CONFIG_FILE}"
EXECUTE=0
VERIFY=0
CONFIRM_DB=""
ALLOW_REMOTE=0
EXPECT_SUMMARY=""

usage() {
    cat <<'EOF'
用法：
  backend/scripts/reset-dev-business-data.sh [选项]

默认行为：
  连接 backend/config.toml 指定的 MongoDB，仅预览目标主机、数据库名、
  集合 allowlist、集合摘要、各集合计数、审批 WorkItem、冲突索引、
  共享 Party 保护结果和悬挂引用，不执行任何写入。

选项：
  --config <path>              使用其他 TOML 配置文件；仍只读取 database.uri/db_name
  --execute                    启用清理；缺少此参数时永远只预览
  --verify                     只读校验后置条件；不得与 --execute 同时使用
  --confirm-db <name>          执行时必须与 database.db_name 完全一致
  --expect-summary <digest>    必须与预览输出的集合摘要完全一致
  --allow-remote               允许对非 localhost/loopback MongoDB 执行清理
  -h, --help                   显示帮助

执行合同：
  1. 执行前必须停止所有 API、worker、同步任务和其他写入方。
  2. 先运行默认预览，核对目标主机、数据库名、集合 allowlist、集合摘要、
     非零集合、审批 WorkItem、冲突索引和 Party 保护摘要。
  3. 本地执行：
       backend/scripts/reset-dev-business-data.sh \
         --execute --confirm-db <db_name> --expect-summary <集合摘要>
  4. 执行后校验：
       backend/scripts/reset-dev-business-data.sh \
         --verify --expect-summary <集合摘要>
  5. 远程开发库执行还必须显式追加 --allow-remote，且
     ERP_RESET_ALLOWED_REMOTE_HOSTS 精确列出 URI 中全部主机
     （逗号分隔，禁止通配符）。
  6. preview / execute / verify 必须使用同一目标与同一集合摘要；
     摘要由 database.db_name、ERP_RESET_INCLUDE_CATALOG、ERP_RESET_E2E 与 mongosh 脚本内容计算，
     不一致则失败关闭。
  7. 本工具不得调用 dropDatabase()，只 drop 固定集合或按固定过滤删除。
  8. ERP_RESET_INCLUDE_CATALOG=1 时额外 drop 供应商/商品/SKU/供给、
     仓库、分类/品牌/单位字典及全部 Party。默认 0，E2E 继续保留主数据。
  9. ERP_RESET_E2E=1 时保留已发布 BPM 定义集合，并对业务集合 deleteMany
     而不 drop，以便 E2E 在 web-api 运行中清库并保留索引。

本工具不会输出 MongoDB URI、用户名、密码、证书或 config.toml 中的其他密钥。
EOF
}

die() {
    echo "错误: $*" >&2
    exit 1
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --config)
            [[ $# -ge 2 ]] || die "--config 缺少路径"
            CONFIG_FILE="$2"
            shift 2
            ;;
        --execute)
            EXECUTE=1
            shift
            ;;
        --verify)
            VERIFY=1
            shift
            ;;
        --confirm-db)
            [[ $# -ge 2 ]] || die "--confirm-db 缺少数据库名"
            CONFIRM_DB="$2"
            shift 2
            ;;
        --expect-summary)
            [[ $# -ge 2 ]] || die "--expect-summary 缺少集合摘要"
            EXPECT_SUMMARY="$2"
            shift 2
            ;;
        --allow-remote)
            ALLOW_REMOTE=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "未知参数: $1；使用 --help 查看合同"
            ;;
    esac
done

command -v python3 >/dev/null 2>&1 || die "未找到 python3；需要 Python 3.11+ 的 tomllib"
command -v mongosh >/dev/null 2>&1 || die "未找到 mongosh；请先安装 MongoDB Shell"
[[ -f "${CONFIG_FILE}" ]] || die "配置文件不存在: ${CONFIG_FILE}"
[[ -f "${MONGOSH_SCRIPT}" ]] || die "MongoDB 重置脚本不存在: ${MONGOSH_SCRIPT}"

if [[ "${EXECUTE}" -eq 1 && "${VERIFY}" -eq 1 ]]; then
    die "--execute 与 --verify 不能同时使用"
fi

# 单次 python3 -B 进程完成配置解析、拓扑/白名单校验、摘要核对并直接 exec mongosh，避免 URI 进入 bash 变量。
exec env \
    ERP_RESET_CONFIG_FILE="${CONFIG_FILE}" \
    ERP_RESET_MONGOSH_SCRIPT="${MONGOSH_SCRIPT}" \
    ERP_RESET_EXECUTE="${EXECUTE}" \
    ERP_RESET_VERIFY="${VERIFY}" \
    ERP_RESET_CONFIRMED_DB="${CONFIRM_DB}" \
    ERP_RESET_EXPECT_SUMMARY="${EXPECT_SUMMARY}" \
    ERP_RESET_ALLOW_REMOTE="${ALLOW_REMOTE}" \
    ERP_RESET_INCLUDE_CATALOG="${ERP_RESET_INCLUDE_CATALOG:-0}" \
    ERP_RESET_E2E="${ERP_RESET_E2E:-0}" \
    python3 -B - <<'PY'
import hashlib
import ipaddress
import os
import pathlib
import re
import sys
import urllib.parse

try:
    import tomllib
except ImportError:
    print("错误: 当前 python3 不包含 tomllib，需要 Python 3.11+", file=sys.stderr)
    raise SystemExit(1)


def fail(msg: str) -> None:
    print(f"错误: {msg}", file=sys.stderr)
    raise SystemExit(1)


def read_database_value(cfg: dict, key: str) -> str:
    try:
        value = cfg["database"][key]
    except Exception:
        fail(f"无法从配置读取 database.{key}")
    if not isinstance(value, str) or not value or "\n" in value or "\r" in value:
        fail(f"database.{key} 必须是非空单行字符串")
    if key == "uri" and not (value.startswith("mongodb://") or value.startswith("mongodb+srv://")):
        fail("database.uri 必须使用 mongodb:// 或 mongodb+srv://")
    if key == "db_name" and not re.fullmatch(r"[A-Za-z0-9_.-]+", value):
        fail("database.db_name 含不受支持字符")
    return value


def extract_host(endpoint: str) -> str:
    endpoint = endpoint.strip()
    if not endpoint:
        return ""
    if endpoint.startswith("["):
        end = endpoint.find("]")
        host = endpoint[1:end] if end > 0 else ""
    else:
        host = endpoint.rsplit(":", 1)[0] if endpoint.count(":") == 1 else endpoint
    return urllib.parse.unquote(host).rstrip(".").lower()


def is_loopback_host(host: str) -> bool:
    if host in {"localhost", "host.docker.internal"}:
        return True
    try:
        return ipaddress.ip_address(host).is_loopback
    except ValueError:
        return False


def normalize_host(host: str) -> str:
    try:
        return ipaddress.ip_address(host.strip("[]")).compressed
    except ValueError:
        return host


config_path = pathlib.Path(os.environ["ERP_RESET_CONFIG_FILE"])
try:
    with config_path.open("rb") as handle:
        cfg = tomllib.load(handle)
except Exception:
    fail("无法读取或解析配置文件")

uri = read_database_value(cfg, "uri")
db_name = read_database_value(cfg, "db_name")
if db_name in {"admin", "config", "local"}:
    fail(f"拒绝以 MongoDB 系统数据库 {db_name} 作为重置目标")

script_path = pathlib.Path(os.environ["ERP_RESET_MONGOSH_SCRIPT"])
include_catalog = os.environ.get("ERP_RESET_INCLUDE_CATALOG", "0") == "1"
e2e_fast = os.environ.get("ERP_RESET_E2E", "0") == "1"
scope_digest = hashlib.sha256(
    db_name.encode("utf-8")
    + b"\n"
    + script_path.read_bytes()
    + b"\ninclude-catalog="
    + (b"1" if include_catalog else b"0")
    + b"\ne2e="
    + (b"1" if e2e_fast else b"0")
).hexdigest()

if "://" not in uri:
    fail("无法解析目标主机（URI 已隐藏）")
scheme, rest = uri.split("://", 1)
authority = rest.split("/", 1)[0].rsplit("@", 1)[-1]
hosts = []
for endpoint in authority.split(","):
    if not endpoint.strip():
        continue
    host = extract_host(endpoint)
    if not host or any(token in host for token in ("@", "://", "/", "*")):
        fail("无法解析目标主机（URI 已隐藏）")
    hosts.append(host)
if not hosts:
    fail("无法解析目标主机（URI 已隐藏）")

is_remote = not (scheme == "mongodb" and all(is_loopback_host(host) for host in hosts))
execute = os.environ.get("ERP_RESET_EXECUTE") == "1"
verify = os.environ.get("ERP_RESET_VERIFY") == "1"
confirm_db = os.environ.get("ERP_RESET_CONFIRMED_DB", "")
expect_summary = os.environ.get("ERP_RESET_EXPECT_SUMMARY", "")
allow_remote = os.environ.get("ERP_RESET_ALLOW_REMOTE") == "1"

if execute:
    if not confirm_db:
        fail(f"执行必须提供 --confirm-db {db_name}")
    if confirm_db != db_name:
        fail("--confirm-db 与配置中的 database.db_name 不一致")
    if is_remote and not allow_remote:
        fail("目标不是 loopback MongoDB；远程开发库执行必须显式提供 --allow-remote")
    if is_remote:
        allowlist = os.environ.get("ERP_RESET_ALLOWED_REMOTE_HOSTS", "")
        if not allowlist:
            fail("远程执行必须通过 ERP_RESET_ALLOWED_REMOTE_HOSTS 提供精确主机白名单")
        allowed = set()
        for raw in allowlist.split(","):
            entry = raw.strip().rstrip(".").lower()
            if not entry or any(token in entry for token in ("*", "/", "@", "://")):
                fail("MongoDB URI 主机不在 ERP_RESET_ALLOWED_REMOTE_HOSTS 精确白名单中")
            allowed.add(normalize_host(entry))
        actual = {normalize_host(host) for host in hosts}
        if not actual or not actual.issubset(allowed):
            fail("MongoDB URI 主机不在 ERP_RESET_ALLOWED_REMOTE_HOSTS 精确白名单中")

if execute or verify:
    if not expect_summary:
        fail("执行或校验必须提供 --expect-summary <集合摘要>")
    if expect_summary != scope_digest:
        fail("集合摘要与当前目标或脚本不一致；请重新预览并使用同一摘要")

print(f"目标数据库: {db_name}")
print(f"目标主机: {','.join(hosts)}")
print(f"集合摘要: {scope_digest}")
if include_catalog:
    print("主数据范围: 重置供应商/商品/SKU/供给/仓库/分类/品牌/单位（保留账号）")
else:
    print("主数据范围: 保留供应商/商品/仓库主数据")
if e2e_fast:
    print("E2E 快路径: 保留已发布审批定义，清空集合而不 drop")
if execute:
    print("运行模式: EXECUTE（清理已授权）")
elif verify:
    print("运行模式: VERIFY（只读后置校验，不执行写入）")
else:
    print("运行模式: PREVIEW（只读计数，不执行写入）")
print(f"目标拓扑: {'非 loopback（URI 已隐藏）' if is_remote else 'loopback（URI 已隐藏）'}", flush=True)

env = os.environ.copy()
env["ERP_RESET_MONGO_URI"] = uri
env["ERP_RESET_DB_NAME"] = db_name
os.execvpe("mongosh", ["mongosh", "--nodb", "--norc", "--quiet", "--file", str(script_path)], env)
PY
