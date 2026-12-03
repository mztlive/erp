#!/usr/bin/env bash
# ERP 开发数据库重置与种子填充入口。
#
# 默认执行合同：
#   1. 排空开发 API 和 Worker，所有自定义写入方须提前停止；
#   2. 复用 backend/scripts/reset-dev-business-data.sh 完成 preview/execute；
#   3. 启动 web-api，必要时用 CLI init-admin 修复超级管理员；
#   4. 按 §11 创建全部岗位账号，再写仓库、财务责任、客户与合同；
#   5. 按文档发布 PROCESS_REQUIRED 审批定义（供应商付款不审批；资金单出纳提交、总监只审批）；
#   6. 填充供应商收款账户、商品与公司商品池；
#   7. 保持 web-api 运行，执行结束后可直接使用（传入 --stop-after 时退出前关闭）。
#
# 数据范围：
#   - 默认清理业务数据，保留账号/RBAC、供应商/商品/仓库主数据、source_systems、
#     file_assets、对象存储、审计记录与编号计数器；
#   - --include-catalog 或 ERP_RESET_INCLUDE_CATALOG=1 时额外清供应商/商品/SKU/供给、仓库、分类/品牌/单位及全部 Party；
#   - 账号/RBAC 始终保留；缺失的岗位账号由种子按固定登录名补齐，开发密码无法登录时重置；
#   - ERP_RESET_ONLY=1 仅供 E2E 编排使用：只清库、不填种子、不重启 web-api。
#
# 安全门禁：
#   - 必须显式 E2E_RESET=1（防止误执行）；
#   - 目标为远程开发库时必须同时提供 E2E_ALLOW_REMOTE_RESET=1，
#     且主机白名单从 reset-dev-business-data.sh 的只读预览精确解析（禁止通配符）。
#
# 日常用法（清业务数据并恢复全部基础种子）：
#   E2E_RESET=1 [E2E_ALLOW_REMOTE_RESET=1] bash scripts/reset-db.sh [--include-catalog] [--stop-after]
#
# E2E 只清库模式：
#   E2E_RESET=1 ERP_RESET_ONLY=1 [E2E_ALLOW_REMOTE_RESET=1] bash scripts/reset-db.sh
#   该模式启用 ERP_RESET_E2E=1：保留已发布审批定义，清空集合而不 drop，且不停止 web-api。
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
E2E_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
BACKEND_DIR="$(cd "${E2E_DIR}/backend" && pwd)"
RESET_SCRIPT="${BACKEND_DIR}/scripts/reset-dev-business-data.sh"
CONFIG_FILE="${BACKEND_DIR}/config.toml"
RESET_ONLY="${ERP_RESET_ONLY:-0}"
STOP_AFTER=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --include-catalog)
            export ERP_RESET_INCLUDE_CATALOG=1
            shift
            ;;
        --stop-after)
            STOP_AFTER=1
            shift
            ;;
        *)
            echo "错误: 未知参数 $1（支持 --include-catalog / --stop-after）" >&2
            exit 2
            ;;
    esac
done

[[ "${E2E_RESET:-0}" == "1" ]] || {
    echo "错误: 数据库重置需要显式设置 E2E_RESET=1" >&2
    exit 2
}
[[ -f "${RESET_SCRIPT}" ]] || { echo "错误: 未找到 ${RESET_SCRIPT}" >&2; exit 2; }
[[ -f "${CONFIG_FILE}" ]] || { echo "错误: 未找到 ${CONFIG_FILE}" >&2; exit 2; }
[[ "${RESET_ONLY}" == "0" || "${RESET_ONLY}" == "1" ]] || {
    echo "错误: ERP_RESET_ONLY 只能是 0 或 1" >&2
    exit 2
}

if [[ "${RESET_ONLY}" == "1" ]]; then
    export ERP_RESET_E2E=1
fi

# 1) preview：只读核对并输出目标数据库、主机、拓扑与集合摘要（单一权威解析，不重复解析 URI）
echo "-- [1/2] preview --"
PREVIEW_OUTPUT="$("${RESET_SCRIPT}")"
echo "${PREVIEW_OUTPUT}" | grep -E "^(目标|集合摘要|运行模式|主数据范围)" || true
DB_NAME="$(echo "${PREVIEW_OUTPUT}" | sed -n 's/^目标数据库: //p')"
TARGET_HOSTS="$(echo "${PREVIEW_OUTPUT}" | sed -n 's/^目标主机: //p')"
SCOPE_DIGEST="$(echo "${PREVIEW_OUTPUT}" | sed -n 's/^集合摘要: //p')"
TOPOLOGY="$(echo "${PREVIEW_OUTPUT}" | sed -n 's/^目标拓扑: //p')"
[[ -n "${DB_NAME}" && -n "${TARGET_HOSTS}" && -n "${SCOPE_DIGEST}" && -n "${TOPOLOGY}" ]] || {
    echo "错误: preview 输出缺少目标数据库、主机、拓扑或集合摘要" >&2
    exit 2
}

IS_REMOTE=0
if [[ "${TOPOLOGY}" == 非\ loopback* ]]; then
    IS_REMOTE=1
    [[ "${E2E_ALLOW_REMOTE_RESET:-0}" == "1" ]] || {
        echo "错误: 目标是远程开发库（${TARGET_HOSTS}），必须显式设置 E2E_ALLOW_REMOTE_RESET=1" >&2
        exit 2
    }
    export ERP_RESET_ALLOWED_REMOTE_HOSTS="${TARGET_HOSTS}"
fi

API_BASE="${API_BASE:-http://127.0.0.1:10001}"
TARGET_DIR="$(cd "${BACKEND_DIR}" && cargo metadata --format-version 1 --no-deps | python3 -B -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
CLI_BIN="${TARGET_DIR}/debug/cli"

# 超级管理员只能由 CLI init-admin 创建。开发密码无法登录时修复为 admin / 123456。
ensure_super_admin() {
    local login_json=""
    login_json="$(
        curl -sf --max-time 8 -X POST "${API_BASE}/login" \
            -H "Content-Type: application/json" \
            -d '{"account":"admin","password":"123456","account_kind":"admin"}' || true
    )"
    if printf '%s' "${login_json}" | python3 -B -c '
import json, sys
raw = sys.stdin.read().strip()
if not raw:
    raise SystemExit(1)
payload = json.loads(raw)
token = (payload.get("data") or {}).get("token")
raise SystemExit(0 if payload.get("success") and token else 1)
'; then
        echo "超级管理员 admin 可登录"
        return 0
    fi

    echo "超级管理员无法以开发密码登录，执行 init-admin 修复"
    if [[ ! -x "${CLI_BIN}" ]]; then
        echo "未找到 ${CLI_BIN}，先构建 cli..."
        (cd "${BACKEND_DIR}" && cargo build -p cli)
    fi
    [[ -x "${CLI_BIN}" ]] || { echo "错误: 构建后仍未找到 ${CLI_BIN}" >&2; exit 2; }
    (cd "${BACKEND_DIR}" && "${CLI_BIN}" --config-path "${CONFIG_FILE}" init-admin \
        --account admin --name "系统管理员" --password "123456")
}

echo "== 开发数据库重置 =="
echo "目标数据库: ${DB_NAME}"
echo "目标主机: ${TARGET_HOSTS}"
if [[ "${RESET_ONLY}" == "1" ]]; then
    echo "完成模式: 只清库（E2E 快路径：保留已发布审批定义，web-api 保持运行）"
else
    echo "完成模式: 清库 + 岗位账号 + 审批定义 + 基础种子"
fi
if [[ "${ERP_RESET_INCLUDE_CATALOG:-0}" == "1" ]]; then
    echo "保留项: 账号/RBAC、source_systems、file_assets、审计、计数器"
    echo "清理项: 业务单据及供应商/商品/SKU/供给/仓库/分类/品牌/单位"
else
    echo "保留项: 账号/RBAC、供应商/商品/仓库主数据、source_systems、file_assets、审计、计数器"
    echo "清理项: 客户/合同/销售单/选品/采购单/票款/库存/审批实例/待办等业务数据"
fi

if [[ "${RESET_ONLY}" == "1" ]]; then
    echo "-- 跳过停止 web-api（E2E 快路径：清空集合并保留索引） --"
else
    echo "-- 排空开发 API 和 Worker（停写） --"
    bash "${SCRIPT_DIR}/stop-backend.sh" --for-reset
fi

# 2) execute：清理业务数据（远程库走 --allow-remote + 精确主机白名单）
echo "-- [2/2] execute --"
if [[ "${IS_REMOTE}" -eq 1 ]]; then
    "${RESET_SCRIPT}" \
        --execute --confirm-db "${DB_NAME}" --expect-summary "${SCOPE_DIGEST}" --allow-remote
else
    "${RESET_SCRIPT}" \
        --execute --confirm-db "${DB_NAME}" --expect-summary "${SCOPE_DIGEST}"
fi

if [[ "${RESET_ONLY}" == "1" ]]; then
    if [[ "${ERP_RESET_INCLUDE_CATALOG:-0}" == "1" ]]; then
        echo "== 只清库完成：业务数据与主数据已清空，已发布审批定义保留，web-api 保持运行 =="
    else
        echo "== 只清库完成：业务数据已清空，账号、主数据与已发布审批定义保留，web-api 保持运行 =="
    fi
    exit 0
fi

if [[ "${STOP_AFTER}" == "1" ]]; then
    cleanup_backend() {
        local status=$?
        trap - EXIT
        bash "${SCRIPT_DIR}/stop-backend.sh" >/dev/null 2>&1 || true
        if (( status == 0 )); then
            echo "== 重置与种子填充完成：种子数据已插入，web-api 已关闭 =="
        fi
        exit "${status}"
    }
    trap cleanup_backend EXIT
fi

echo "-- 启动 web-api（写账号、审批定义与种子） --"
bash "${SCRIPT_DIR}/restart-backend.sh"

echo "-- 确保超级管理员 admin 可登录 --"
ensure_super_admin

echo "-- 填充基础种子：全部岗位账号 + 仓库 + 财务责任 + 客户 + 合同 --"
node "${SCRIPT_DIR}/seed-dev-foundation.mjs"

echo "-- 按文档发布需审批单据的审批定义（供应商付款不审批） --"
node "${SCRIPT_DIR}/publish-approval-definitions.mjs"

echo "-- 填充目录种子：供应商收款账户 + 商品 + 公司商品池 --"
node "${SCRIPT_DIR}/seed-dev-catalog.mjs"

if [[ "${STOP_AFTER}" != "1" ]]; then
    echo "== 重置与种子填充完成：web-api 已运行，可直接使用 =="
fi
