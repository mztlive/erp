#!/usr/bin/env bash
# reset-dev-business-data.sh 的离线合同测试；不得连接 MongoDB。
# 本文件只做语法、静态合同与 PATH 隔离的假 mongosh 断言，禁止真实 mongo/mongosh 连接。
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RESET_SCRIPT="${SCRIPT_DIR}/reset-dev-business-data.sh"
MONGOSH_SCRIPT="${SCRIPT_DIR}/reset-dev-business-data.mongosh.js"
TEST_DIR="$(mktemp -d)"
trap 'rm -rf "${TEST_DIR}"' EXIT

fail() {
    echo "测试失败: $*" >&2
    exit 1
}

bash -n "${RESET_SCRIPT}"
node --check "${MONGOSH_SCRIPT}" >/dev/null
if grep -Eq '\.dropDatabase[[:space:]]*\(' "${MONGOSH_SCRIPT}" "${RESET_SCRIPT}"; then
    fail "重置脚本禁止调用 dropDatabase()"
fi
for collection in \
    finance_command_receipts \
    sales_command_receipts \
    purchase_command_receipts \
    returns_command_receipts \
    fulfillment_command_receipts \
    supply_command_receipts \
    import_command_receipts \
    integration_command_receipts \
    work_item_command_receipts \
    stock_adjustment_cancellations \
    approval_cancellation_facts \
    supplier_offering_handover_command_receipts \
    product_handover_command_receipts \
    supplier_handover_command_receipts \
    audit_attempts \
    system_safety_pause_operations \
    low_margin_manager_confirmations \
    supplier_api_health_check_runs \
    supplier_api_connection_command_receipts \
    supplier_settlement_source_evidence \
    supplier_settlement_difference_evidence \
    product_publication_deliveries \
    product_publication_revision_media \
    product_publication_revisions \
    product_publications \
    supplier_offerings \
    supplier_offering_revisions \
    supplier_offering_availabilities \
    supplier_offering_commands \
    supplier_delivery_templates \
    sku_delivery_coverages \
    sku_delivery_coverage_state \
    sellable_sku_projections \
    sellable_sku_projection_state \
    products \
    product_revisions \
    skus \
    sku_revisions \
    voucher_category_profile_revisions \
    warehouse_sku_policies \
    warehouses \
    warehouse_revisions \
    product_categories \
    product_brands \
    unit_of_measures \
    sku_attributes \
    sku_attribute_values \
    product_category_attributes \
    supplier_accounts \
    supplier_commercial_profile_revisions \
    supplier_profile_commands \
    approval_definitions \
    approval_step_definitions \
    approval_instances \
    approval_step_instances \
    approval_process_definitions \
    approval_node_definitions \
    approval_transition_definitions \
    approval_process_instances \
    approval_node_executions \
    approval_instance_assignees \
    approval_command_receipts \
    approval_subject_snapshots \
    approval_notification_outbox \
    work_items \
    sales_invoice_requests \
    purchase_payment_requests \
    purchase_payment_request_snapshots \
    sales_selection_booklets \
    sales_selection_prepare_tasks \
    sales_selection_display_items \
    sales_selection_pool_members \
    sales_selection_sessions \
    sales_selection_proposals \
    sales_selection_proposal_display_lines \
    sales_selection_proposal_sku_lines \
    sales_selection_idempotency \
    sales_selection_rate_windows; do
    grep -q "\"${collection}\"" "${MONGOSH_SCRIPT}" ||
        fail "审批或业务重置集合未纳入合同: ${collection}"
done
for token in \
    CARD_SALES_MANAGER_APPROVAL \
    CARD_SALES_OPERATION_APPROVAL \
    DOCUMENT_APPROVAL \
    approval_step_instance_id \
    approval_node_execution_id \
    uk_work_items_open_approval_step \
    idx_work_items_team_pool; do
    grep -q "${token}" "${MONGOSH_SCRIPT}" ||
        fail "审批 WorkItem 或冲突索引 allowlist 缺失: ${token}"
done

party_delete_line="$(grep -n 'let deletedPartyTargets' "${MONGOSH_SCRIPT}" | cut -d: -f1)"
business_drop_line="$(
    grep -n 'for (const group of dropGroups)' "${MONGOSH_SCRIPT}" |
        cut -d: -f1 |
        awk -v party_line="${party_delete_line}" '$1 > party_line { print; exit }'
)"
[[ -n "${party_delete_line}" && -n "${business_drop_line}" ]] ||
    fail "未找到 Party 清理或业务集合 drop 步骤"
(( party_delete_line < business_drop_line )) ||
    fail "Party 专属链必须在业务来源集合 drop 前删除，保证中断后可重建候选集"

help_output="${TEST_DIR}/help.txt"
"${RESET_SCRIPT}" --config "${TEST_DIR}/missing.toml" --help >"${help_output}"
grep -q "默认行为" "${help_output}" || fail "--help 未输出合同"
grep -q -- "--verify" "${help_output}" || fail "--help 未声明 --verify"
grep -q -- "--expect-summary" "${help_output}" || fail "--help 未声明 --expect-summary"
grep -q "dropDatabase" "${help_output}" || fail "--help 未声明禁止 dropDatabase()"
grep -q "ERP_RESET_INCLUDE_CATALOG" "${help_output}" || fail "--help 未声明 ERP_RESET_INCLUDE_CATALOG"
grep -q "ERP_RESET_E2E" "${help_output}" || fail "--help 未声明 ERP_RESET_E2E"
grep -q "CATALOG_DROP_GROUPS" "${MONGOSH_SCRIPT}" || fail "供应商/商品主数据重置分组未纳入合同"
grep -q "KEPT_PUBLISHED_DEFINITION_COLLECTIONS" "${MONGOSH_SCRIPT}" || fail "E2E 保留审批定义集合未纳入合同"
grep -q "ERP_RESET_E2E" "${MONGOSH_SCRIPT}" || fail "mongosh 未读取 ERP_RESET_E2E"

# 调用生产纯分组函数核对实际模式边界；不执行 run()，不加载 Mongo 连接。
node - "${MONGOSH_SCRIPT}" <<'JS'
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const source = fs.readFileSync(process.argv[2], 'utf8');
const start = source.indexOf('async function run()');
assert.ok(start > 0, '必须截断真实数据库入口');
const context = vm.createContext({});
vm.runInContext(source.slice(0, start), context);
const business = [
  'finance_command_receipts', 'sales_command_receipts', 'purchase_command_receipts',
  'returns_command_receipts', 'fulfillment_command_receipts', 'supply_command_receipts',
  'import_command_receipts', 'integration_command_receipts', 'work_item_command_receipts',
  'stock_adjustment_cancellations', 'approval_cancellation_facts',
  'purchase_payment_requests', 'purchase_payment_request_snapshots',
];
const masterReceipts = [
  'supplier_offering_handover_command_receipts', 'product_handover_command_receipts',
  'supplier_handover_command_receipts',
];
for (const includeCatalog of [false, true]) {
  for (const e2eFast of [false, true]) {
    const names = context.dropCollectionNames(includeCatalog, e2eFast);
    const active = new Set(names);
    assert.equal(active.size, names.length, '每个模式不得重复清理集合');
    for (const name of business) assert.ok(active.has(name), `${name} 必须随原业务重置`);
    for (const name of masterReceipts) {
      assert.equal(active.has(name), includeCatalog || e2eFast, `${name} 必须遵守主数据/隔离模式`);
    }
    assert.equal(active.has('audit_attempts'), e2eFast, '普通开发重置保留审计尝试，E2E清空');
    for (const name of ['audit_logs', 'accounts', 'roles', 'policies']) {
      assert.ok(!active.has(name), `${name} 不得进入清理范围`);
    }
    for (const name of ['approval_process_definitions', 'approval_node_definitions', 'approval_transition_definitions']) {
      assert.equal(active.has(name), !e2eFast, '隔离E2E必须保留已发布审批定义');
    }
    assert.equal(active.has('products'), includeCatalog, '保留主数据模式不得清商品');
    assert.equal(active.has('supplier_accounts'), includeCatalog, '保留主数据模式不得清供应商');
  }
}
JS

mkdir -p "${TEST_DIR}/bin"
fixture_config="${TEST_DIR}/config.toml"
cat >"${fixture_config}" <<'EOF'
[database]
uri = "mongodb://sentinel-user:sentinel-password@127.0.0.1:27017/admin"
db_name = "reset_contract_test"
EOF

cat >"${TEST_DIR}/bin/mongosh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ "${ERP_RESET_MONGO_URI:-}" == "${EXPECTED_URI:-mongodb://sentinel-user:sentinel-password@127.0.0.1:27017/admin}" ]]
[[ "${ERP_RESET_DB_NAME:-}" == "reset_contract_test" ]]
[[ "${ERP_RESET_EXECUTE:-}" == "${EXPECTED_EXECUTE:-0}" ]]
[[ "${ERP_RESET_VERIFY:-}" == "${EXPECTED_VERIFY:-0}" ]]
[[ "${ERP_RESET_CONFIRMED_DB:-}" == "${EXPECTED_CONFIRMED_DB:-}" ]]
[[ "$*" == *"--nodb"* ]]
[[ "$*" == *"--norc"* ]]
[[ "$*" == *"--file"* ]]
echo "fake mongosh invoked"
EOF
chmod +x "${TEST_DIR}/bin/mongosh"

scope_digest() {
    local db_name="$1"
    python3 -B - "${db_name}" "${MONGOSH_SCRIPT}" <<'PY'
import hashlib
import os
import pathlib
import sys

db_name = sys.argv[1]
script = pathlib.Path(sys.argv[2]).read_bytes()
flag = b"1" if os.environ.get("ERP_RESET_INCLUDE_CATALOG", "0") == "1" else b"0"
e2e = b"1" if os.environ.get("ERP_RESET_E2E", "0") == "1" else b"0"
print(hashlib.sha256(db_name.encode("utf-8") + b"\n" + script + b"\ninclude-catalog=" + flag + b"\ne2e=" + e2e).hexdigest())
PY
}

assert_no_secret_leak() {
    local output_file="$1" label="$2"
    if grep -Eq 'sentinel-user|sentinel-password|mongodb://' "${output_file}"; then
        fail "${label} 泄露 MongoDB 连接信息"
    fi
}

run_expect_ok() {
    local label="$1" output_file="$2"
    shift 2
    PATH="${TEST_DIR}/bin:${PATH}" "$@" >"${output_file}" 2>&1 || fail "${label} 预期成功却失败"
    assert_no_secret_leak "${output_file}" "${label}"
}

run_expect_fail() {
    local label="$1" output_file="$2" expected_pattern="$3" forbid_mongosh="$4"
    shift 4
    if PATH="${TEST_DIR}/bin:${PATH}" "$@" >"${output_file}" 2>&1; then
        fail "${label} 预期阻断却成功"
    fi
    grep -q -- "${expected_pattern}" "${output_file}" || fail "${label} 未输出预期错误 (${expected_pattern})"
    assert_no_secret_leak "${output_file}" "${label}"
    if [[ "${forbid_mongosh}" == "1" ]] && grep -q "fake mongosh invoked" "${output_file}"; then
        fail "${label} 门禁失败后仍调用 mongosh"
    fi
}

PREVIEW_DIGEST="$(scope_digest reset_contract_test)"
CATALOG_DIGEST="$(ERP_RESET_INCLUDE_CATALOG=1 scope_digest reset_contract_test)"
E2E_DIGEST="$(ERP_RESET_E2E=1 scope_digest reset_contract_test)"
[[ "${PREVIEW_DIGEST}" != "${CATALOG_DIGEST}" ]] || fail "主数据重置开关未计入集合摘要"
[[ "${PREVIEW_DIGEST}" != "${E2E_DIGEST}" ]] || fail "E2E 快路径未计入集合摘要"

preview_output="${TEST_DIR}/preview.txt"
EXPECTED_EXECUTE=0 EXPECTED_VERIFY=0 run_expect_ok "预览" "${preview_output}" "${RESET_SCRIPT}" --config "${fixture_config}"
grep -q "运行模式: PREVIEW" "${preview_output}" || fail "默认模式不是 PREVIEW"
grep -q "目标主机: 127.0.0.1" "${preview_output}" || fail "预览未输出脱敏目标主机"
grep -q "集合摘要: ${PREVIEW_DIGEST}" "${preview_output}" || fail "预览未输出集合摘要"
grep -q "fake mongosh invoked" "${preview_output}" || fail "预览未调用受控 mongosh"

xtrace_output="${TEST_DIR}/xtrace.txt"
EXPECTED_EXECUTE=0 run_expect_ok "继承 xtrace" "${xtrace_output}" bash -x "${RESET_SCRIPT}" --config "${fixture_config}"

EXPECTED_EXECUTE=1 run_expect_fail "缺少 --confirm-db" "${TEST_DIR}/blocked.txt" "--confirm-db" 1 \
    "${RESET_SCRIPT}" --config "${fixture_config}" --execute
EXPECTED_EXECUTE=1 EXPECTED_CONFIRMED_DB=reset_contract_test run_expect_fail "缺少 --expect-summary" "${TEST_DIR}/missing-summary.txt" "expect-summary" 1 \
    "${RESET_SCRIPT}" --config "${fixture_config}" --execute --confirm-db reset_contract_test
EXPECTED_EXECUTE=1 EXPECTED_CONFIRMED_DB=reset_contract_test run_expect_fail "集合摘要不一致" "${TEST_DIR}/mismatch.txt" "集合摘要" 1 \
    "${RESET_SCRIPT}" --config "${fixture_config}" --execute --confirm-db reset_contract_test --expect-summary deadbeef

execute_output="${TEST_DIR}/execute.txt"
EXPECTED_EXECUTE=1 EXPECTED_VERIFY=0 EXPECTED_CONFIRMED_DB=reset_contract_test run_expect_ok "EXECUTE" "${execute_output}" \
    "${RESET_SCRIPT}" --config "${fixture_config}" --execute --confirm-db reset_contract_test --expect-summary "${PREVIEW_DIGEST}"
grep -q "运行模式: EXECUTE" "${execute_output}" || fail "显式确认未进入 EXECUTE"
grep -q "集合摘要: ${PREVIEW_DIGEST}" "${execute_output}" || fail "执行未复用同一集合摘要"

verify_output="${TEST_DIR}/verify.txt"
EXPECTED_EXECUTE=0 EXPECTED_VERIFY=1 run_expect_ok "VERIFY" "${verify_output}" \
    "${RESET_SCRIPT}" --config "${fixture_config}" --verify --expect-summary "${PREVIEW_DIGEST}"
grep -q "运行模式: VERIFY" "${verify_output}" || fail "校验模式未进入 VERIFY"
grep -q "集合摘要: ${PREVIEW_DIGEST}" "${verify_output}" || fail "校验未复用同一集合摘要"

EXPECTED_EXECUTE=1 EXPECTED_VERIFY=1 run_expect_fail "模式冲突" "${TEST_DIR}/mode-conflict.txt" "不能同时使用" 1 \
    "${RESET_SCRIPT}" --config "${fixture_config}" --execute --verify --confirm-db reset_contract_test --expect-summary "${PREVIEW_DIGEST}"

remote_config="${TEST_DIR}/remote.toml"
cat >"${remote_config}" <<'EOF'
[database]
uri = "mongodb://sentinel-user:sentinel-password@mongo.example.invalid:27017/admin"
db_name = "reset_contract_test"
EOF
EXPECTED_EXECUTE=1 run_expect_fail "远程缺少 --allow-remote" "${TEST_DIR}/remote.txt" "--allow-remote" 1 \
    "${RESET_SCRIPT}" --config "${remote_config}" --execute --confirm-db reset_contract_test
EXPECTED_EXECUTE=1 run_expect_fail "远程缺少白名单" "${TEST_DIR}/remote-allowlist.txt" "ERP_RESET_ALLOWED_REMOTE_HOSTS" 1 \
    "${RESET_SCRIPT}" --config "${remote_config}" --execute --confirm-db reset_contract_test --allow-remote

remote_execute_output="${TEST_DIR}/remote-execute.txt"
EXPECTED_EXECUTE=1 EXPECTED_VERIFY=0 EXPECTED_CONFIRMED_DB=reset_contract_test \
    EXPECTED_URI="mongodb://sentinel-user:sentinel-password@mongo.example.invalid:27017/admin" \
    ERP_RESET_ALLOWED_REMOTE_HOSTS="mongo.example.invalid" \
    run_expect_ok "远程精确白名单执行" "${remote_execute_output}" \
    "${RESET_SCRIPT}" --config "${remote_config}" --execute --confirm-db reset_contract_test --expect-summary "${PREVIEW_DIGEST}" --allow-remote
grep -q "运行模式: EXECUTE" "${remote_execute_output}" || fail "远程精确白名单未通过"
grep -q "目标主机: mongo.example.invalid" "${remote_execute_output}" || fail "远程执行未输出脱敏主机"

if grep -En '(echo|printf)[^#\n]*MONGO_URI' "${RESET_SCRIPT}" >/dev/null; then
    fail "入口脚本存在直接输出 MONGO_URI 的静态风险"
fi
if grep -En 'console\.(log|error)\((uri|process\.env)|\$\{uri\}' "${MONGOSH_SCRIPT}" >/dev/null; then
    fail "mongosh 脚本存在直接输出 URI 的静态风险"
fi

reset_workspace="${TEST_DIR}/workspace.[test]"
mkdir -p "${reset_workspace}/scripts" "${reset_workspace}/backend"
cp "${SCRIPT_DIR}/../../scripts/stop-backend.sh" "${reset_workspace}/scripts/"
export RESET_STOP_TARGET="${TEST_DIR}/build.[test]"
export RESET_STOP_WORKSPACE="$(cd "${reset_workspace}" && pwd -P)"
export RESET_STOP_PROCESSES="${TEST_DIR}/processes" RESET_STOP_SIGNALS="${TEST_DIR}/signals"
cat >"${TEST_DIR}/bin/cargo" <<'EOF'
#!/usr/bin/env bash
printf '{"target_directory":"%s"}\n' "${RESET_STOP_TARGET}"
EOF
cat >"${TEST_DIR}/bin/pgrep" <<'EOF'
#!/usr/bin/env bash
[[ "${RESET_STOP_QUERY_FAIL:-0}" != 1 ]] || exit 2
[[ "$1" == -fx && "$2" == -- ]] || exit 2
pattern="^($3)$"
found=1
while read -r pid command; do
    if [[ "${command}" =~ ${pattern} ]]; then
        printf '%s\n' "${pid}"
        found=0
    fi
done <"${RESET_STOP_PROCESSES}"
exit "${found}"
EOF
cat >"${TEST_DIR}/bin/lsof" <<'EOF'
#!/usr/bin/env bash
case "$3" in
    104) printf 'n%s/backend\n' "${RESET_STOP_WORKSPACE}" ;;
    105) printf 'n%s/other/backend\n' "${RESET_STOP_WORKSPACE}" ;;
    *) exit 1 ;;
esac
EOF
chmod +x "${TEST_DIR}/bin/cargo" "${TEST_DIR}/bin/pgrep" "${TEST_DIR}/bin/lsof"
cat >"${TEST_DIR}/stop-fake-shell" <<'EOF'
kill() {
    printf '%s\n' "$*" >>"${RESET_STOP_SIGNALS}"
    sed '/^101 /d; /^102 /d; /^104 /d' "${RESET_STOP_PROCESSES}" >"${RESET_STOP_PROCESSES}.next"
    mv "${RESET_STOP_PROCESSES}.next" "${RESET_STOP_PROCESSES}"
}
EOF
{
    printf '101 %s/debug/web-api --config-path %s/backend/config.toml\n' "${RESET_STOP_TARGET}" "${reset_workspace}"
    printf '102 %s/debug/erp-worker --config-path=%s/backend/config.worker.local.toml\n' "${RESET_STOP_TARGET}" "${reset_workspace}"
    printf '103 %s/debug/erp-worker --config-path /tmp/isolated-worker.toml\n' "${RESET_STOP_TARGET}"
    printf '104 %s/debug/web-api\n' "${RESET_STOP_TARGET}"
    printf '105 %s/debug/web-api\n' "${RESET_STOP_TARGET}"
} >"${RESET_STOP_PROCESSES}"
stop_script="${reset_workspace}/scripts/stop-backend.sh"
BASH_ENV="${TEST_DIR}/stop-fake-shell" run_expect_ok "排空本地写入方" "${TEST_DIR}/stop.txt" \
    bash "${stop_script}" --for-reset
grep -qx -- '-TERM 101 102 104' "${RESET_STOP_SIGNALS}" || fail "重置没有定向排空开发 API 和 Worker"
grep -q '^103 ' "${RESET_STOP_PROCESSES}" || fail "重置停止了隔离 Worker"
grep -q '^105 ' "${RESET_STOP_PROCESSES}" || fail "重置停止了共用构建目录的其他工作区 API"
RESET_STOP_QUERY_FAIL=1 BASH_ENV="${TEST_DIR}/stop-fake-shell" \
    run_expect_fail "无法检查进程" "${TEST_DIR}/stop-blocked.txt" "已中止重置" 1 \
    bash "${stop_script}" --for-reset

echo "reset-dev-business-data 离线合同测试通过。"
