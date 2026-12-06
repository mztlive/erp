//! Sales, contract, fulfillment and cost acceptance cases backed by the ERP HTTP router.

mod contract_templates;
pub(super) mod contracts;
mod costs;
pub(super) mod fixtures;
mod inquiries;
pub(super) mod inquiry_flow;
mod order_flows;
mod orders;
pub(super) mod profits;
pub(super) mod reviews;
pub(super) mod selection;
pub(super) mod selection_flow;

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, CaseHandler, RegisteredCase, ScenarioFn, bind_template, expect_field};

pub fn cases() -> Vec<RegisteredCase> {
    CASES
        .iter()
        .map(|&(module, id, expected_contract, scenario)| RegisteredCase {
            id,
            module,
            expected_contract,
            handler: CaseHandler::Scenario(scenario),
        })
        .collect()
}

pub(super) fn documented_case(module: &str, id: &str) -> Result<Case> {
    let path = crate::host::repo_root()?.join("docs/api-integration-cases").join(format!("{module}.csv"));
    let source = std::fs::read_to_string(path)?;
    crate::catalog::parse(module, &source)?
        .into_iter()
        .find(|row| row.id == id)
        .ok_or_else(|| format!("missing fixture case {id} in {module}.csv").into())
}

fn documented_request(
    session: &TestSession,
    case: &Case,
    token: &str,
    variables: &[(&str, &str)],
) -> Result<Value> {
    let path = bind_template(&case.url, variables)?;
    let payload = if case.payload.is_empty() {
        None
    } else {
        Some(serde_json::from_str(&bind_template(&case.payload, variables)?)?)
    };
    request(session, &case.method, &path, token, payload.as_ref(), case.expected_status)
}

fn request(
    session: &TestSession,
    method: &str,
    path: &str,
    token: &str,
    payload: Option<&Value>,
    status: u16,
) -> Result<Value> {
    let response = session.request(method, path, Some(token), payload, status)?;
    expect_field(&response, "success", &json!(status < 400))?;
    Ok(response)
}

fn data_request(
    session: &TestSession,
    method: &str,
    path: &str,
    token: &str,
    payload: Option<&Value>,
) -> Result<Value> {
    let mut response = request(session, method, path, token, payload, 200)?;
    Ok(response.get_mut("data").ok_or("response is missing data")?.take())
}

pub(super) fn text<'a>(body: &'a Value, field: &str) -> Result<&'a str> {
    body[field]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("expected populated string {field}, got {body}").into())
}

pub(super) fn array<'a>(body: &'a Value, field: &str) -> Result<&'a [Value]> {
    body[field]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("expected array {field}, got {body}").into())
}

fn version(body: &Value) -> Result<u64> {
    body["version"]
        .as_u64()
        .filter(|version| *version > 0)
        .ok_or_else(|| format!("expected positive version, got {body}").into())
}

fn assert_empty_page(data: &Value, size: u64) -> Result<()> {
    expect_field(data, "items", &json!([]))?;
    expect_field(data, "total", &json!(0))?;
    expect_field(data, "page", &json!(1))?;
    expect_field(data, "page_size", &json!(size))
}

fn list_empty(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let response = documented_request(
        session,
        case,
        &admin,
        &[
            ("purchase_order_id", ABSENT_FIXTURE_ID),
            ("sales_order_id", ABSENT_FIXTURE_ID),
            ("sales_line_without_fulfillment_id", ABSENT_FIXTURE_ID),
            ("unmatched_sales_order_no", "IT-ABSENT-SALES-NO"),
        ],
    )?;
    let data = &response["data"];
    match case.module.as_str() {
        "sales_order" | "sales_review" | "sales_inquiry" => {
            text(data, "scope_version")?;
        },
        "contract" if case.id == "TC_341" => {
            text(data, "scope_version")?;
        },
        _ => (),
    }
    let page_size = if case.id == "TC_373" {
        data["page_size"].as_u64().filter(|size| *size > 0).ok_or("invalid default page size")?
    } else {
        10
    };
    assert_empty_page(data, page_size)
}

fn counters(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let response = documented_request(session, case, &admin, &[])?;
    let rows = array(&response, "data")?;
    for group in ["FSY", "ZHYF", "GYL", "BDKJ"] {
        let matching: Vec<_> = rows.iter().filter(|row| row["group"] == group).collect();
        let [row] = matching.as_slice() else {
            return Err(format!("expected one current-year counter for {group}, got {rows:?}").into());
        };
        if row["year"].as_i64().is_none() || row["last_sequence"].as_u64().is_none() {
            return Err(format!("invalid counter year or sequence in {row}").into());
        }
        expect_field(row, "version", &Value::Null)?;
    }
    if rows.len() != 4 {
        return Err(format!("unexpected counter groups {rows:?}").into());
    }
    Ok(())
}

fn configure_counter(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let response = documented_request(session, case, &admin, &[])?;
    let configured = &response["data"];
    let command: Value = serde_json::from_str(&case.payload)?;
    for field in ["group", "year", "last_sequence"] {
        expect_field(configured, field, &command[field])?;
    }
    version(configured)?;
    // The list returns the current business year only. Verify the saved value there when it matches.
    let current = data_request(session, "GET", "/admin/contract-number-counters", &admin, None)?;
    if let Some(row) = current.as_array().and_then(|rows| {
        rows.iter().find(|row| row["group"] == command["group"] && row["year"] == command["year"])
    }) {
        expect_field(row, "last_sequence", &configured["last_sequence"])?;
        expect_field(row, "version", &configured["version"])?;
    }
    Ok(())
}

fn profit_basis(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let response = documented_request(session, case, &admin, &[])?;
    let data = &response["data"];
    text(data, "configurationVersion")?;
    if !array(data, "allowedPeriodBases")?.iter().any(|row| row["code"] == "sales_order_effective_date") {
        return Err("missing sales_order_effective_date from the available period bases".into());
    }
    Ok(())
}

fn empty_profit_period(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let response = documented_request(session, case, &admin, &[])?;
    let data = &response["data"];
    expect_field(&data["rows"], "items", &json!([]))?;
    expect_field(&data["rows"], "total", &json!(0))?;
    let totals = &data["totals"];
    for field in [
        "netSalesRevenue",
        "actualProcurementCostNet",
        "actualFulfillmentCostNet",
        "reductionsNet",
        "actualProfitLossNet",
    ] {
        let value = text(totals, field)?;
        let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
        if whole != "0" || !fraction.bytes().all(|digit| digit == b'0') {
            return Err(format!("expected zero {field} in the empty period, got {value}").into());
        }
    }
    Ok(())
}

fn export_profit_period(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let query: Value = serde_json::from_str(&case.payload)?;
    let path = format!(
        "/admin/actual-profit-loss?from={}&to={}&period_basis={}&page=1&page_size=20",
        text(&query, "from")?,
        text(&query, "to")?,
        text(&query, "period_basis")?
    );
    let page = data_request(session, "GET", &path, &admin, None)?;
    let response = documented_request(session, case, &admin, &[])?;
    let report = &response["data"];
    let contents = text(report, "csvContent")?;
    if !text(report, "fileName")?.ends_with(".csv") {
        return Err("the report export filename must end in .csv".into());
    }
    let mut csv = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(contents.trim_start_matches('\u{feff}').as_bytes());
    let records = csv.records().collect::<std::result::Result<Vec<_>, _>>()?;
    let detail_start = records
        .iter()
        .position(|row| row.get(0) == Some("对象") && row.iter().any(|column| column == "实际盈亏"))
        .ok_or("missing CSV report detail header")?
        + 1;
    let date_row = records[..detail_start]
        .iter()
        .find(|row| row.get(0) == Some("开始日期"))
        .ok_or("missing CSV report period")?;
    if date_row.get(1) != query["from"].as_str() || date_row.get(3) != query["to"].as_str() {
        return Err("exported CSV period differs from the list period".into());
    }
    expect_field(report, "rowCount", &json!(records.len() - detail_start))?;
    expect_field(&page["rows"], "total", &report["rowCount"])?;
    expect_field(&page["rows"], "items", &json!([]))
}

fn invalid_request(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let response = documented_request(
        session,
        case,
        &admin,
        &[
            ("sales_order_id", ABSENT_FIXTURE_ID),
            ("sales_return_case_id", ABSENT_FIXTURE_ID),
            ("purchase_order_id", ABSENT_FIXTURE_ID),
            ("supplier_payment_id", ABSENT_FIXTURE_ID),
            ("warehouse_id", ABSENT_FIXTURE_ID),
            ("idempotency_key", "commerce-invalid-input"),
        ],
    )?;
    let (code, pointer, fragment) = match case.id.as_str() {
        "TC_398" => ("INVALID_REQUEST", "errorMessage", "销售单生效日"),
        "TC_399" => ("INVALID_REQUEST", "errorMessage", "不得早于"),
        "TC_400" => ("DATA_SCOPE_CHANGED", "errorMessage", "从第一页刷新"),
        "TC_581" => ("INVALID_REQUEST", "errorMessage", "sales_order_id"),
        "TC_1046" => ("INVALID_REQUEST", "groups", "拆单组数必须在"),
        "TC_1047" => ("INVALID_REQUEST", "lines", "验收明细必须在"),
        "TC_1048" => ("INVALID_REQUEST", "lines", "明细行数必须在"),
        "TC_1049" => ("INVALID_REQUEST", "source_fact_id", "原资金事实不能为空"),
        "TC_1050" => ("INVALID_REQUEST", "reason", "原因说明不能为空"),
        _ => return Err(format!("missing invalid request checks for {}", case.id).into()),
    };
    expect_field(&response, "code", &json!(code))?;
    let detail = if pointer == "errorMessage" { &response } else { &response["fieldErrors"] };
    let result = text(detail, pointer)?;
    if !result.contains(fragment) {
        return Err(format!("expected {pointer} to contain {fragment:?}, got {result:?}").into());
    }
    Ok(())
}

const CASES: &[(&str, &str, &str, ScenarioFn)] = &[
    (
        "sales_review",
        "TC_2968",
        "原单及一张关联采购单均为同一实物行 10 件，原已交付 6 件，无补发、退货、回款或开票占用。将销售行改为 6 件并保存，用当前版本送审。success=true，生成一笔本轮审批，冻结数量为 6，审批材料列出该采购及受影响行。提交后原正式版本仍为 10、原应收金额保持。",
        reviews::floor,
    ),
    (
        "sales_review",
        "TC_3449",
        "原销售及采购同一行各 10 件，先在已交付 5 件时保存目标 5 的变更草稿，再按原单交付 1 件；没有退货、补发、回款或开票占用。重读变更草稿版本送审。success=false、code=BUSINESS_RULE_BLOCKED，提示累计已履约 6 件。未新增审批轮次，原销售数量 10、应收和原 6 件交付事实保持。",
        reviews::floor,
    ),
    (
        "sales_review",
        "TC_3450",
        "原销售和采购同一行各 10 件，先交付 5 件，再将销售数量改为 5 并成功送审。无补发、退货、回款或开票占用。终审前原单再实际交付 1 件，由合格终审人重读开放任务，用当前任务版本和新键通过。success=false、code=BUSINESS_RULE_BLOCKED；同一终审任务仍待处理，本轮未通过，原正式修订仍为 10、应收未产生减量分录、6 件交付保留。",
        reviews::floor,
    ),
    ("cost", "TC_380", "success=true，返回历史人员筛选候选目录，包含样本期间存在的候选", profits::history),
    (
        "cost",
        "TC_381",
        "success=true，返回 rows 和金额汇总，已完成样本的实盈亏等于净收入减已入账净成本并加回有效冲减",
        profits::report,
    ),
    (
        "cost",
        "TC_2071",
        "所选期间各有一笔覆盖及未覆盖订单。data.rows.items 只含覆盖订单，data.rows.total=1，筛选条件沿用销售单生效日期",
        profits::report,
    ),
    (
        "cost",
        "TC_2073",
        "success=false，code=INVALID_REQUEST，提示分页参数无效。可选分页大小为 20、50 和 100",
        profits::history,
    ),
    (
        "cost",
        "TC_2074",
        "先用相同筛选条件查询得到旧范围版本，再在可见范围内更新一笔相关业务事实。success=false，code=DATA_SCOPE_CHANGED，无 CSV 导出内容",
        profits::report,
    ),
    (
        "cost",
        "TC_3479",
        "在同一客户和期间仅预置两张已生效正式销售单，税率均为 0。实物单成交 100.00，履约完成、实际净采购成本 70.00，无履约费用或冲减；卡券单成交 200.00。以有全量报表读取权的账号查询。data.rows.total=1，明细 objectId 为实物销售单 ID；该行和 data.totals 的 netSalesRevenue=100.00、actualProcurementCostNet=70.00、actualProfitLossNet=30.00。卡券成交的 200.00 不计入本表收入或利润。",
        profits::report,
    ),
    (
        "cost",
        "TC_3480",
        "使用 TC_3479 的两张单、相同账号及该次查询返回的范围版本。解析 data.csvContent，data.rowCount=1，唯一明细为该实物单，不含税收入 100.00、实际采购成本 70.00、实际盈亏 30.00，与列表和汇总一致。",
        profits::report,
    ),
    (
        "sales_selection",
        "TC_2990",
        "success=true，携带该链接已过期的测试解锁凭证。data.kind=LOCKED，items=[]，choices=[]，未返回客户选择",
        selection_flow::historical,
    ),
    (
        "sales_order",
        "TC_1137",
        "success=true，data 返回按时间排序的销售业务事件，包含适用的分页游标",
        order_flows::read,
    ),
    (
        "sales_order",
        "TC_1138",
        "success=false，code=QUERY_INVALID，提示 page_size 格式错误",
        order_flows::read,
    ),
    (
        "sales_order",
        "TC_1139",
        "success=true，前置为已有可开单的选品方案，data 返回销售开单依据及已选明细",
        order_flows::read,
    ),
    (
        "sales_order",
        "TC_1156",
        "success=true，前置为目标账号有接手资格，data 返回交接结果，现有开放验收任务转给新负责人",
        order_flows::handover,
    ),
    (
        "sales_order",
        "TC_1157",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        order_flows::handover,
    ),
    (
        "sales_order",
        "TC_1158",
        "success=true，data 返回仍有效且具备接手资格的账号，已停用账号缺席",
        order_flows::handover,
    ),
    (
        "sales_order",
        "TC_1159",
        "success=true，前置为已生效无合同销售及可匹配已归档合同修订，data 返回合同补录检查结果",
        order_flows::contract,
    ),
    (
        "sales_order",
        "TC_1160",
        "success=false，code=QUERY_INVALID，提示 version 格式错误",
        order_flows::contract,
    ),
    (
        "sales_order",
        "TC_1162",
        "success=true，前置为允许后补合同的销售单，data 返回补录后的销售详情及冻结合同修订",
        order_flows::contract,
    ),
    (
        "sales_order",
        "TC_1163",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        order_flows::contract,
    ),
    (
        "sales_order",
        "TC_2930",
        "success=true，前置为多个有权销售单，读取第一页 scope_version 后同条件翻到第二页，两页没有重复订单",
        order_flows::read,
    ),
    (
        "sales_order",
        "TC_2935",
        "success=true，前置为客户及合同对销售账号可用。data 返回草稿且条款从指定合同修订冻结，略过无合同自填条款",
        order_flows::contract,
    ),
    (
        "sales_order",
        "TC_2942",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查销售归属与开放验收任务仍为最新版本",
        order_flows::handover,
    ),
    (
        "sales_order",
        "TC_2944",
        "success=false，code=QUERY_INVALID，缺少 requested_contract_revision_id，下一步不产生修改",
        order_flows::contract,
    ),
    (
        "sales_order",
        "TC_2945",
        "success=false，code=CONFLICT，前置为已生效无合同销售和同一合同有更新当前修订，提交被替代的旧修订，销售合同关系保持空值",
        order_flows::contract,
    ),
    (
        "sales_order",
        "TC_2946",
        "success=true，先以小页查询已存在历史，从首响应取游标，继续读取较早记录，不重复事件",
        order_flows::read,
    ),
    (
        "contract",
        "TC_376",
        "用 TC_344 返回的任务 ID 启动识别。返回 success=true，轮询 TC_375 至 data.status=review，记录该任务的最新版本。再次按合同号查询，正式档案仍为零，已识别的条款供人工核对。",
        contracts::recognition,
    ),
    (
        "contract",
        "TC_2029",
        "success=false，code=CONFLICT，前置为同一任务仍在当前领取的恢复等待期。保留正在执行的原任务，不启动重复识别",
        contracts::recognition,
    ),
    (
        "contract",
        "TC_2031",
        "success=true，前置为本人 failed 任务且源 PDF 仍可读。data.status=processing，继续执行识别且保留原任务 ID",
        contracts::recognition,
    ),
    (
        "contract",
        "TC_2032",
        "success=true，前置为已领取任务后台读 PDF 失败。data.status=failed，failure 返回安全错误和可恢复状态，没有生成正式合同",
        contracts::recognition,
    ),
    (
        "sales_selection",
        "TC_2991",
        "success=true，前置为已发布选品册当前链接超过有效期，data.kind=ENDED，data.items 和 data.choices 为空",
        selection_flow::historical,
    ),
    (
        "sales_selection",
        "TC_2993",
        "success=false，code=PERMISSION_DENIED，前置为旧版数据未设置密码的有效链接。提示联系业务员，未返回访问凭证",
        selection_flow::historical,
    ),
    (
        "sales_selection",
        "TC_3033",
        "success=false，code=PERMISSION_DENIED，前置为旧版数据未设置密码的有效链接。提示联系业务员，未返回访问凭证",
        selection_flow::historical,
    ),
    (
        "sales_review",
        "TC_1166",
        "success=true，前置为已有生效销售单及当前基准修订，data 返回变更草稿和关联原单",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_1167",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 sales_order_id",
        reviews::run,
    ),
    ("sales_review", "TC_1168", "success=true，data 包含 id、status、version", reviews::run),
    (
        "sales_review",
        "TC_1169",
        "success=true，前置为可提交变更草稿且审批流程可用，data 返回提交后的变更记录及影响确认结果",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_1170",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_1171",
        "success=true，前置为可作废的销售变更草稿，data 返回作废后的变更单",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_1172",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_1173",
        "success=true，前置为正在审批且未生效的变更，data 返回撤回后的变更详情",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_1174",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_1175",
        "success=true，data 返回原销售变更的可编辑行、条款和工作副本版本",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_1176",
        "success=true，前置为变更单和工作副本当前版本，data 返回保存后的编辑结果与新版本",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_1177",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_2963",
        "success=true，同一调用人能读取两张销售单及对应变更，仅返回指定原单的变更与总数",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_2964",
        "success=false，code=CONFLICT，已存在更新生效修订，使用仍能查到的历史基准修订，拒绝创建变更单",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_2965",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查销售变更工作副本仍为最新版本",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_2966",
        "success=true，前置为增加商品数量且无采购变更需要协调。返回当前审批提交，原采购单状态保持原样",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_2967",
        "success=true，前置为 REJECTED 变更并已修改原草稿，使用新幂等键与当前版本。原变更身份保留，提交轮次增加且启动新审批",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_2969",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查变更状态和审批轮次仍为最新版本",
        reviews::run,
    ),
    (
        "sales_review",
        "TC_2970",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查变更单当前状态仍为最新版本",
        reviews::run,
    ),
    (
        "cost",
        "TC_385",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        costs::manual,
    ),
    ("cost", "TC_386", "success=true，data 中包含所选来源的实际成本和分配范围", costs::manual),
    ("cost", "TC_387", "success=false，code=QUERY_INVALID", costs::manual),
    (
        "cost",
        "TC_388",
        "success=true，data 返回登记的成本事实，分配行 allocated_net_amount=20.00，可按来源查回明细",
        costs::manual,
    ),
    (
        "cost",
        "TC_389",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        costs::manual,
    ),
    ("cost", "TC_390", "success=true，data 返回指定成本事实及其销售分配", costs::manual),
    ("cost", "TC_391", "success=true，仅返回关联该成本事实的分配记录及其销售单归属", costs::manual),
    ("cost", "TC_392", "success=false，code=QUERY_INVALID", costs::manual),
    (
        "cost",
        "TC_393",
        "success=true，data.items 展示附加费用及当前 reductions，occurred_gross_total 扣除冲减",
        costs::extra,
    ),
    (
        "cost",
        "TC_394",
        "success=true，data.cost_entry_id 非空且 replayed=false，回查附加费用为 occurred",
        costs::extra,
    ),
    (
        "cost",
        "TC_395",
        "success=false，code=INVALID_REQUEST，errorMessage 提示缺少操作信息，无业务写入",
        costs::extra,
    ),
    (
        "cost",
        "TC_396",
        "success=true，以可冲减余额大于等于 1.00 的已发生费用执行，data 返回冲减事实 ID，原费用剩余含税金额减少 1.00",
        costs::extra,
    ),
    (
        "cost",
        "TC_397",
        "success=false，code=INVALID_REQUEST，errorMessage 提示缺少操作信息，无业务写入",
        costs::extra,
    ),
    (
        "cost",
        "TC_401",
        "先按完全相同的来源标识、成本阶段和类别成功登记一次。success=false，code=CONFLICT，成本和分配仅保留第一次的记录",
        costs::manual,
    ),
    (
        "cost",
        "TC_402",
        "success=false，code=BUSINESS_RULE_BLOCKED，提示商城消费成本范围已停用",
        costs::manual,
    ),
    (
        "cost",
        "TC_403",
        "success=false，code=INVALID_REQUEST，提示上传一个费用凭证文件，无成本写入",
        costs::extra,
    ),
    (
        "cost",
        "TC_404",
        "success=false，code=INVALID_REQUEST，提示上传一个费用凭证文件，无成本写入",
        costs::extra,
    ),
    (
        "cost",
        "TC_2063",
        "用可登记两笔销售归属的账号执行。success=true，两个 allocated_net_amount 分别为 10.01 和 9.99，合计等于净成本 20.00，指定行标记 rounding_residual_flag=true",
        costs::manual,
    ),
    (
        "cost",
        "TC_2064",
        "success=false，code=BUSINESS_RULE_BLOCKED，提示成本分配合计必须等于成本事实金额。无成本、分配和成功审计写入",
        costs::manual,
    ),
    (
        "cost",
        "TC_2065",
        "同一账号首次成功后，以同一幂等键、相同业务字段和同字节凭证重试。data.cost_entry_id 与首次相同，replayed=true，仅保留一笔成本和附件关系",
        costs::extra,
    ),
    (
        "cost",
        "TC_2066",
        "先登记说明为「第三方物流」的等额费用。使用相同幂等键和凭证重试时，code=CONFLICT，原费用金额与说明保持原值",
        costs::extra,
    ),
    (
        "cost",
        "TC_2067",
        "在业务日期早于 2099-01-01 时执行。success=false，code=BUSINESS_RULE_BLOCKED，提示发生日期不能晚于今天。没有费用事实",
        costs::extra,
    ),
    (
        "cost",
        "TC_2068",
        "原费用累计冲减后的含税余额为 1.00。success=false，code=BUSINESS_RULE_BLOCKED，提示剩余可冲减金额。无冲减事实",
        costs::extra,
    ),
    (
        "cost",
        "TC_2069",
        "原费用含税 100.04、税率 0.13，先成功冲减 100.03。本次冲减 0.01 后按原费用核对，累计冲减的含税、净额及税额分别精确等于原值，列表剩余含税金额为 0.00",
        costs::extra,
    ),
    (
        "cost",
        "TC_2072",
        "以有效 JWT 且具备销售单详情权限、缺少成本明细功能权限的测试角色读取已有成本事实。success=false，code=PERMISSION_DENIED，data=null",
        costs::manual,
    ),
    (
        "contract",
        "TC_339",
        "success=true，前置为合同当前版本，data 返回更新后的共享销售列表和合同版本",
        contracts::formal,
    ),
    (
        "contract",
        "TC_340",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        contracts::formal,
    ),
    ("contract", "TC_349", "success=true，data 包含 id、contract_no、status、version", contracts::formal),
    (
        "contract",
        "TC_350",
        "使用有效合同的当前版本和另一份已签 PDF。success=false、code=INVALID_REQUEST，提示新版本须通过 PDF 识别导入。重读合同，current_revision_id、修订数和原 PDF 关联与操作前相同，新 PDF 未挂入正式版本。",
        contracts::formal,
    ),
    (
        "contract",
        "TC_351",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        contracts::formal,
    ),
    (
        "contract",
        "TC_352",
        "success=true，前置为可终止合同当前版本，data 返回终止后的合同详情",
        contracts::formal,
    ),
    (
        "contract",
        "TC_353",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        contracts::formal,
    ),
    ("contract", "TC_371", "success=true，data 包含 id、version", contracts::formal),
    (
        "contract",
        "TC_372",
        "返回对应的 PDF 内容，Content-Type=application/pdf，Content-Disposition 为 inline",
        contracts::formal,
    ),
    (
        "contract",
        "TC_2021",
        "success=false，code=NOT_FOUND，使用有合同详情操作权限、没有此合同数据范围的账号，data=null",
        contracts::formal,
    ),
    (
        "contract",
        "TC_2022",
        "预置同一合同可查的历史版本，传入该历史版本和另一有效 PDF。success=false、code=INVALID_REQUEST，提示改走 PDF 识别导入。当前修订、完整时间线及各版本的 PDF 关联保持原值。",
        contracts::formal,
    ),
    (
        "contract",
        "TC_2023",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查合同状态仍为最新版本",
        contracts::formal,
    ),
    (
        "contract",
        "TC_2024",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查共享成员仍为最新版本",
        contracts::formal,
    ),
    (
        "contract",
        "TC_2030",
        "success=true，前置任务状态为 review。data.status=review，原识别草稿及版本不变化",
        contracts::formal,
    ),
    (
        "contract",
        "TC_2034",
        "success=false，code=CONFLICT，当前待确认版本已变化，提示刷新后确认，不新增合同修订",
        contracts::formal,
    ),
    (
        "contract",
        "TC_2038",
        "success=true，待核对命令已经完成正式归档，使用完全一样的版本和确认字段重放。返回原合同和修订，未二次归档",
        contracts::formal,
    ),
    (
        "contract",
        "TC_2039",
        "success=false，code=CONFLICT，使用已成功确认的原版本，但修改合同编号。原归档合同和版本保留",
        contracts::formal,
    ),
    (
        "contract",
        "TC_3446",
        "取 TC_377 形成的合同，读取当前版本。用新请求键上传签署的修订 PDF，合同号、客户及签约主体与原档案相同。success=true，导入任务指向原合同，记录新任务及源文件 ID。重读原合同，当前指针和首修订的 PDF 仍为原值。",
        contracts::formal,
    ),
    (
        "contract",
        "TC_3447",
        "沿用 TC_3446 的任务，经识别进入 review，核对更新条款及该任务当前版本后确认。success=true，data.result.id 为原合同 ID，revision_no=2，file_asset_id 为新版源 PDF。独立重读原合同，当前指针指向第二修订，第一修订及其 PDF 仍可回读，按编号查询仍只有一份合同。",
        contracts::formal,
    ),
    (
        "contract",
        "TC_3448",
        "按 TC_3446，以同一合同版本、不同请求键和不同已签 PDF 建立两项追加任务，识别后各自进入 review；先成功确认第一项。本人用第二项最新任务版本确认时，success=false、code=CONFLICT。回查当前修订仍为第一项的结果，未追加第三个修订，第二份源 PDF 未关联正式版本。",
        contracts::formal,
    ),
    (
        "sales_inquiry",
        "TC_1097",
        "success=true，data 返回当前销售来源可登记的询价费用、税率和可用余额，供应商付款资料缺席",
        inquiry_flow::fee_conversion,
    ),
    (
        "sales_inquiry",
        "TC_1101",
        "success=true，前置为已接受询价及有可分配余额，data 返回更新后的询价状态，费用按销售来源分配",
        inquiry_flow::fee_conversion,
    ),
    (
        "sales_inquiry",
        "TC_1133",
        "success=true，data 返回当前销售来源可采购分配的询价费用及可用余额",
        inquiry_flow::fee_conversion,
    ),
    (
        "sales_inquiry",
        "TC_2881",
        "success=false，code=BUSINESS_RULE_BLOCKED，目标采购账号存在且负责本询价另一任务。提示一人一组责任行，原任务维持原经办人",
        inquiry_flow::split_assignment,
    ),
    (
        "sales_inquiry",
        "TC_2890",
        "success=false，code=BUSINESS_RULE_BLOCKED，目标销售单已生效但不是本询价关联来源，不写入费用分配",
        inquiry_flow::fee_conversion,
    ),
    (
        "sales_selection",
        "TC_2979",
        "success=true，前置为选择满足价格与数量规则的 SKU。返回 PACKAGE 形态与准备状态。等待任务完成，可见符合档位规则的组合",
        selection_flow::package,
    ),
    (
        "sales_inquiry",
        "TC_1088",
        "使用 multipart/form-data。success=true，data 返回预览身份、输入指纹和逐行校验结果，没有创建新询价",
        inquiry_flow::workbook,
    ),
    (
        "sales_inquiry",
        "TC_1090",
        "success=true，前置为当前用户有效可确认的预览，data 返回新询价身份及草稿版本",
        inquiry_flow::workbook,
    ),
    (
        "sales_inquiry",
        "TC_1091",
        "先用同账号和相同请求执行成功。success=true，返回原询价身份，只有一张草稿",
        inquiry_flow::workbook,
    ),
    (
        "sales_inquiry",
        "TC_1092",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::workbook,
    ),
    (
        "sales_inquiry",
        "TC_1093",
        "使用 multipart/form-data。success=true，前置为可编辑询价草稿，data 返回客户选品导入预览、指纹及逐行校验",
        inquiry_flow::workbook,
    ),
    (
        "sales_inquiry",
        "TC_1095",
        "success=true，前置为本询价当前版本及有效预览，data 返回导入结果及更新后的询价版本",
        inquiry_flow::workbook,
    ),
    (
        "sales_inquiry",
        "TC_1096",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::workbook,
    ),
    (
        "sales_inquiry",
        "TC_2869",
        "success=true，仅返回授权范围内超期且处于指定处理状态的询价，结果按 deadline_asc 排列",
        inquiry_flow::sorted,
    ),
    (
        "sales_selection",
        "TC_1178",
        "返回与陈列资产一致的图片内容，Content-Type 为对应图片类型，Cache-Control=private, no-store",
        selection_flow::image,
    ),
    (
        "sales_selection",
        "TC_1247",
        "返回与陈列资产一致的图片内容，Cache-Control=private, no-store，Referrer-Policy=no-referrer",
        selection_flow::image,
    ),
    (
        "sales_selection",
        "TC_1249",
        "返回与陈列资产一致的图片内容，Cache-Control=private, no-store，Referrer-Policy=no-referrer",
        selection_flow::image,
    ),
    (
        "sales_selection",
        "TC_1257",
        "返回与陈列资产一致的图片内容，Cache-Control=private, no-store，Referrer-Policy=no-referrer",
        selection_flow::image,
    ),
    (
        "sales_selection",
        "TC_1258",
        "返回与陈列资产一致的图片内容，Cache-Control=private, no-store，Referrer-Policy=no-referrer",
        selection_flow::image,
    ),
    (
        "sales_inquiry",
        "TC_1069",
        "success=true，返回询价责任任务对应费用依据的附件字节，文件元信息与夹具一致",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1070",
        "success=false，code=QUERY_INVALID，提示 feedback_round 格式错误",
        inquiry_flow::run,
    ),
    ("sales_inquiry", "TC_1072", "success=false，code=QUERY_INVALID，提示 page 格式错误", inquiry_flow::run),
    (
        "sales_inquiry",
        "TC_1077",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1079",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1081",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1082",
        "success=true，前置为有效待销售确认反馈，data 返回接受反馈后的已确认状态及版本",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1083",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1084",
        "success=true，前置为可重询反馈，data 返回新重询状态，历史反馈保留",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1085",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1087",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1089",
        "使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1094",
        "使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1098",
        "success=true，前置为询价已接受并有效的反馈轮次，data 返回转单商品、稳定地址和可用数量",
        inquiry_flow::run,
    ),
    ("sales_inquiry", "TC_1099", "success=false，code=QUERY_INVALID，提示 round 格式错误", inquiry_flow::run),
    (
        "sales_inquiry",
        "TC_1100",
        "success=true，data 返回当前询价关联的销售最小身份及费用可归属标识",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1102",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1106",
        "success=false，code=QUERY_INVALID，提示查询条件格式不正确",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1110",
        "success=false，code=QUERY_INVALID，提示查询条件格式不正确",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1111",
        "success=true，已有同账号采购命令回执时 data 返回安全摘要，内部报价和供应商字段缺席",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1112",
        "success=false，code=QUERY_INVALID，提示查询条件格式不正确",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1114",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1115",
        "success=true，前置为当前任务及有效目标采购，data 返回改派结果，任务归属更新",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1116",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1117",
        "success=true，前置为同一采购处理人曾完成原责任询价任务且满足续询条件，data 返回新一轮处理状态及版本",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1118",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1119",
        "success=true，前置为当前采购责任任务，data 返回保存后的询价状态。发布前销售端读取不到未发布反馈",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1120",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1121",
        "success=true，前置为已保存并完整的采购反馈，data 返回已发布状态及版本，销售端可读取发布轮次",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1122",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1123",
        "success=true，前置为当前采购责任任务及对应需求与反馈版本，data 返回导入后的安全变更视图",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1124",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1125",
        "success=true，data 返回当前责任行内部报价，其他采购任务的内部报价缺席",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1126",
        "success=false，code=QUERY_INVALID，提示查询条件格式不正确",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1127",
        "success=true，前置为当前采购责任任务和有效责任行，data 返回保存结果，查询该任务可见报价",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1128",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1129",
        "success=true，data 返回当前采购任务和反馈轮次已有费用依据",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1130",
        "success=false，code=QUERY_INVALID，提示 feedback_round 格式错误",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1131",
        "success=true，前置为当前采购责任任务且费用依据合法，data 返回保存结果，当前任务可查询该依据",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_1132",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_key",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2871",
        "success=true，预置已完成与开放任务。仅返回调用人已完成的任务及可见需求摘要",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2873",
        "success=false，code=NOT_FOUND，使用有询价详情操作资格、但无目标询价数据范围的销售账号，data=null",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2874",
        "success=false，code=NOT_FOUND，使用有采购询价详情权限但非该任务经办人的采购账号，不返回内部需求",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2880",
        "success=false，code=INVALID_REQUEST，前置为命中一条采购责任规则但规则人员已停用。提交失败，保留草稿且不新建采购任务",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2882",
        "success=true，前置为自己已办的原采购任务且询价反馈允许续询，旧任务保持完成，新轮次生成当前责任任务",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2883",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 指向 quote.terms.unit_cost_gross，应使用十进制字符串",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2884",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 指向 rows[0].quote.terms.freight_gross，不写入任何内部报价",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2885",
        "success=false，code=CONFLICT，前置为当前任务仍可操作。以已过期的报价表需求版本提交被拒绝，不产生导入记录",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2886",
        "success=false，code=INVALID_REQUEST，提示供应商商品重复，整批未写入",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2887",
        "success=true，允许草稿保存空单价和空税率，采购详情可读未发布草稿，销售端仍只返回公开轮次",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2888",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 指向 data.fees[0].amount_gross",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2889",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 指向 data.lines[0].prices[0].unit_price_gross，原反馈草稿未改动",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2891",
        "success=false，code=INVALID_REQUEST，使用 multipart/form-data。提示缺少 expected_version，不生成导入预览",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2892",
        "success=false，code=INVALID_REQUEST，使用 multipart/form-data。提示请选择客户，不生成待确认预览或草稿",
        inquiry_flow::run,
    ),
    (
        "sales_inquiry",
        "TC_2893",
        "success=false，code=INVALID_REQUEST，使用 multipart/form-data。提示仅支持 XLSX，不创建询价草稿",
        inquiry_flow::run,
    ),
    (
        "sales_selection",
        "TC_1179",
        "success=false，code=QUERY_INVALID，提示查询条件格式不正确",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1181",
        "success=false，code=QUERY_INVALID，提示 page 格式错误",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1182",
        "success=true，data 返回对应选品方案及冻结的选择项与份数",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1184",
        "success=false，code=QUERY_INVALID，提示 page 格式错误",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1186",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1190",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1192",
        "success=true，前置为待发布且批次当前有效，data 返回调价后的陈列售价及版本",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1193",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1194",
        "success=true，前置为待发布且批次当前有效，data 返回调价后的陈列售价及版本",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1197",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1198",
        "success=true，前置为当前批次可编辑，data 返回移除后的陈列及版本",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1199",
        "success=false，code=QUERY_INVALID，提示 expected_version 格式错误",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1200",
        "success=true，前置为当前批次可编辑，data 返回移除后的陈列及版本",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1201",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1204",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1207",
        "success=true，前置为已发布且未提交的选品册，data.public_path 和 data.public_url 为 null，随后调用 /link 得到新地址，旧地址停止访问",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1208",
        "success=true，前置为已发布且未提交的选品册，data.public_path 和 data.public_url 为 null，随后调用 /link 得到新地址，旧地址停止访问",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1209",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1210",
        "success=true，前置为可关闭的已发布选品册，data 返回关闭状态，访客不能再提交",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1211",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1212",
        "success=true，前置为已提交的 SUBMITTED 选品册，data 返回撤销链接结果，原销售方案和已提交状态保留",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1213",
        "success=true，前置为已提交的 SUBMITTED 选品册，data 返回撤销链接结果，原销售方案和已提交状态保留",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1214",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1216",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1220",
        "success=true，前置为当前批次可编辑，data 返回移除后的陈列及版本",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1221",
        "success=true，前置为当前批次可编辑，data 返回移除后的陈列及版本",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1225",
        "success=true，前置为已发布且未提交的选品册，data.public_path 和 data.public_url 为 null，随后调用 /link 得到新地址，旧地址停止访问",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1226",
        "success=true，前置为已发布且未提交的选品册，data.public_path 和 data.public_url 为 null，随后调用 /link 得到新地址，旧地址停止访问",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1227",
        "success=true，前置为可关闭的已发布选品册，data 返回关闭状态，访客不能再提交",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1228",
        "success=true，前置为已提交的 SUBMITTED 选品册，data 返回撤销链接结果，原销售方案和已提交状态保留",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1229",
        "success=true，前置为已提交的 SUBMITTED 选品册，data 返回撤销链接结果，原销售方案和已提交状态保留",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1260",
        "success=true，data 返回更新后的选品册与新版本，密码与哈希字段缺席，原解锁凭证失效",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1261",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1262",
        "success=true，data 返回更新后的选品册与新版本，密码与哈希字段缺席，原解锁凭证失效",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_2981",
        "success=false，code=NOT_FOUND，使用具有册查看权限但无该册数据范围的账号，不交付册内容",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_2983",
        "success=false，code=INVALID_REQUEST，访问未发布的草稿或待发布册，提示当前没有可复制的选品链接",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_2984",
        "success=false，code=INVALID_REQUEST，前置为已撤销公开链接的已提交册，提示当前没有可复制的链接",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_2986",
        "success=false，code=INVALID_REQUEST，前置为待发布选品册已有新准备批次，提交上一个批次 ID，提示重新预览后发布，原册未发布",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_2987",
        "success=true，使用当前待发布批次，改价后 data 中同一 SKU 的各项陈列价格一致，套餐合计同步变化，公司 SKU 参考价保持原值",
        selection_flow::package,
    ),
    (
        "sales_selection",
        "TC_2988",
        "success=false，code=INVALID_REQUEST，前置为选品册已发布。提示只有待发布可以删除陈列项，当前陈列项保留",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_2989",
        "success=false，code=NOT_FOUND，路径陈列项是未分配给该待发布批次的不存在 ID，其他陈列项不改变",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3007",
        "success=false，code=NOT_FOUND，具备方案详情功能但没有该方案的数据授权，提示方案不存在或无权查看",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3008",
        "success=false，code=QUERY_INVALID，提示 page 格式错误",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3009",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3010",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3011",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3012",
        "success=false，code=NOT_FOUND，使用具有册查看权限但无该册数据范围的账号，不交付册内容",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3013",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3014",
        "success=false，code=NOT_FOUND，路径陈列项是未分配给该待发布批次的不存在 ID，其他陈列项不改变",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3015",
        "success=false，code=INVALID_REQUEST，前置为选品册已发布。提示只有待发布可以删除陈列项，当前陈列项保留",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3016",
        "success=false，code=INVALID_REQUEST，前置为待发布选品册已有新准备批次，提交上一个批次 ID，提示重新预览后发布，原册未发布",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3017",
        "success=false，code=INVALID_REQUEST，访问未发布的草稿或待发布册，提示当前没有可复制的选品链接",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3018",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3019",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3020",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3021",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3022",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3023",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3024",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3025",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3026",
        "success=false，code=NOT_FOUND，使用可读取尚未进入公开选品的册，提示尚无选品会话",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_3027",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        selection_flow::admin,
    ),
    (
        "sales_selection",
        "TC_1232",
        "请求头 X-Selection-Access 使用该链接的有效解锁凭证。success=true，data 返回已解锁的选品页、展示项和会话版本",
        selection_flow::public,
    ),
    ("sales_selection", "TC_1234", "success=false，code=NOT_FOUND，提示选品链接无效", selection_flow::public),
    (
        "sales_selection",
        "TC_1235",
        "前置为曾发布但已关闭的选品册。success=true，data.kind=ENDED",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1238",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 password",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1239",
        "请求头 X-Selection-Access 使用该链接的有效解锁凭证。success=true，data 返回更新后的 choices、session_version 与按份采购合计",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1240",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1241",
        "请求头 X-Selection-Access 使用该链接的有效解锁凭证。success=true，data 返回更新后的 choices、session_version 与按份采购合计",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1242",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1243",
        "请求头 X-Selection-Access 使用该链接的有效解锁凭证。success=true，前置为选品会话已保存有效选择，expected_session_version 取暂存返回版本，data 返回提交回执及方案编号，生成唯一销售方案",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1244",
        "不送出 X-Selection-Access。success=false，code=PERMISSION_DENIED，选品未提交",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1245",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1246",
        "前置为已提交会话，请求头 X-Selection-Access 使用有效解锁凭证。success=true，data.receipt 返回原方案编号和已提交选择",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1248",
        "success=false，code=QUERY_INVALID，提示查询条件格式不正确",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1250",
        "success=false，code=BUSINESS_RULE_BLOCKED，提示当前仅支持整套选择",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1251",
        "请求头 X-Selection-Access 使用该链接的有效解锁凭证。success=true，data 返回已解锁的选品页、展示项和会话版本",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1253",
        "请求头 X-Selection-Access 使用该链接的有效解锁凭证。success=true，data 返回更新后的 choices、session_version 与按份采购合计",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1254",
        "请求头 X-Selection-Access 使用该链接的有效解锁凭证。success=true，data 返回更新后的 choices、session_version 与按份采购合计",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1255",
        "请求头 X-Selection-Access 使用该链接的有效解锁凭证。success=true，前置为选品会话已保存有效选择，expected_session_version 取暂存返回版本，data 返回提交回执及方案编号，生成唯一销售方案",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1256",
        "前置为已提交会话，请求头 X-Selection-Access 使用有效解锁凭证。success=true，data.receipt 返回原方案编号和已提交选择",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_1259",
        "success=false，code=BUSINESS_RULE_BLOCKED，提示当前仅支持整套选择",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_2992",
        "success=false，code=NOT_FOUND，前置为管理员已经轮换链接，当前路径使用轮换前令牌，data=null",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_2994",
        "success=true，携带有效 X-Selection-Access，前置为已成功暂存同一载荷。返回当前选择和合计，连续无其他更新时版本不重复增加",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_2995",
        "success=false，code=CONFLICT，携带有效 X-Selection-Access，前置为另一有效写入已更新会话。返回版本冲突并保留现有选择",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_2996",
        "success=false，code=INVALID_REQUEST，携带有效 X-Selection-Access，同一项重复时整次拒绝，现有选择、合计与版本保留",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_2997",
        "success=false，code=INVALID_REQUEST，携带有效 X-Selection-Access，提示填写 1 至 100000 的份数，选择未保存",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_2998",
        "success=false，code=INVALID_REQUEST，携带有效 X-Selection-Access，提示填写 1 至 100000 的份数，选择未保存",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_2999",
        "success=false，code=INVALID_REQUEST，携带有效 X-Selection-Access，提示填写 1 至 100000 的份数，选择未保存",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3000",
        "success=true，携带有效 X-Selection-Access，以服务端陈列单价乘份数计算合计，版本更新",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3001",
        "success=true，携带有效 X-Selection-Access，以服务端陈列单价乘份数计算合计，版本更新",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3002",
        "success=true，携带有效 X-Selection-Access，发送空 choices 后返回空选择，原已选项目全部清除",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3003",
        "success=true，携带有效 X-Selection-Access，先成功提交同一请求，重放返回原 proposal_no 和合计，方案只存在一份",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3004",
        "success=true，携带提交会话仍有效的 X-Selection-Access。data.kind=RECEIPT，proposal_no、冻结份数和合计保持不变",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3005",
        "success=true，前置为已提交的册被撤销访问，使用撤销前原载荷和该册原解锁凭证重试。data.kind=ENDED，items=[]，choices=[]，receipt=null，原方案保持",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3006",
        "success=true，前置为已提交的册被撤销访问，使用撤销前原载荷和该册原解锁凭证重试。data.kind=ENDED，items=[]，choices=[]，receipt=null，原方案保持",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3028",
        "success=false，code=CONFLICT，携带有效 X-Selection-Access，前置为另一有效写入已更新会话。返回版本冲突并保留现有选择",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3029",
        "success=false，code=CONFLICT，携带有效 X-Selection-Access，前置为另一有效写入已更新会话。返回版本冲突并保留现有选择",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3030",
        "success=false，code=NOT_FOUND，前置为管理员已经轮换链接，当前路径使用轮换前令牌，data=null",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3031",
        "success=false，code=QUERY_INVALID，提示查询条件格式不正确",
        selection_flow::public,
    ),
    (
        "sales_selection",
        "TC_3032",
        "不送出 X-Selection-Access。success=false，code=PERMISSION_DENIED，选品未提交",
        selection_flow::public,
    ),
    (
        "contract",
        "TC_344",
        "使用 multipart/form-data 上传带唯一未使用合同号的已签 PDF。我方签约主体、结算主体和客户均已建档且有权使用。success=true，记录 data.id 与 source_file_asset_id。用该编号回查正式合同为零，PDF 此时仅作为导入源文件，尚无正式修订关联。",
        contracts::run,
    ),
    (
        "contract",
        "TC_345",
        "使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示合同仅支持 PDF",
        contracts::run,
    ),
    (
        "contract",
        "TC_346",
        "使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段",
        contracts::run,
    ),
    (
        "contract",
        "TC_347",
        "使用未占用的合同号及可用的已签 PDF 资产，合法字段也须返回 success=false、code=INVALID_REQUEST，提示通过 PDF 识别导入。回查合同号无档案、无首修订、无正式合同与该 PDF 的关联。",
        contracts::run,
    ),
    (
        "contract",
        "TC_348",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 contract_no",
        contracts::run,
    ),
    (
        "contract",
        "TC_375",
        "success=true，data 返回本人的识别任务状态、版本和审核草稿，存储键及全文字段缺席",
        contracts::run,
    ),
    (
        "contract",
        "TC_377",
        "沿用 TC_344、TC_376 的同一任务及已核对的编号、主体和条款，version 取进入 review 后重读的版本。success=true、data.status=succeeded，data.result.file_asset_id 等于上传时的 source_file_asset_id。独立按编号回查恰有一份合同，详情的 current_revision_id 等于 data.result.revision_id，只有一份首修订，所关联 PDF 可回读且字节与已签原件一致。",
        contracts::run,
    ),
    (
        "contract",
        "TC_378",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        contracts::run,
    ),
    (
        "contract",
        "TC_379",
        "返回对应的 PDF 内容，Content-Type=application/pdf，Content-Disposition 为 inline",
        contracts::run,
    ),
    (
        "contract",
        "TC_2025",
        "success=false，code=NOT_FOUND，使用同权限的另一账号，提示任务不存在或无权，data=null",
        contracts::run,
    ),
    (
        "contract",
        "TC_2026",
        "success=false，code=NOT_FOUND，使用同权限的另一账号，提示任务不存在或无权，data=null",
        contracts::run,
    ),
    (
        "contract",
        "TC_2027",
        "success=true，使用 multipart/form-data。前置为本人已提交同一请求键和 PDF，返回原导入任务，不新增正式合同及源文件引用",
        contracts::run,
    ),
    (
        "contract",
        "TC_2028",
        "success=false，code=INVALID_REQUEST，提示识别请求不接受手填字段，原任务阶段不变化",
        contracts::run,
    ),
    (
        "contract",
        "TC_2033",
        "success=false，code=CONFLICT，前置为未进入 review 的本人任务。提示识别结果或版本已变化，未生成正式合同",
        contracts::run,
    ),
    (
        "contract",
        "TC_2035",
        "success=false，code=INVALID_REQUEST，任务仍处于 review，确认输入缺少必填签订日期，不新增正式合同",
        contracts::run,
    ),
    (
        "contract",
        "TC_2036",
        "success=false，code=INVALID_REQUEST，发票类型须属于受控选项，任务仍可审核，不产生合同",
        contracts::run,
    ),
    (
        "contract",
        "TC_2037",
        "success=false，code=INVALID_REQUEST，提示有效期结束日不得早于开始日，不归档",
        contracts::run,
    ),
    ("contract", "TC_341", "success=true，data 包含 scope_version、page", list_empty),
    (
        "contract",
        "TC_354",
        "success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页",
        list_empty,
    ),
    ("contract", "TC_362", "success=true，data 返回操作者有权配置的编号分组、年度流水及版本", counters),
    (
        "contract",
        "TC_363",
        "success=true，前置为待初始化编号分组年度，data 返回分组、年份、流水及版本",
        configure_counter,
    ),
    ("contract", "TC_365", "success=true，data 返回当前操作者的领号记录及分页信息", list_empty),
    ("contract", "TC_373", "success=true，data 返回当前账号的导入任务分页，其他账号任务缺席", list_empty),
    (
        "cost",
        "TC_2070",
        "样本授权全量可读，指定期间没有符合条件的正式销售单。success=true，data.rows.items 为空，data.rows.total=0，金额汇总为零",
        empty_profit_period,
    ),
    (
        "cost",
        "TC_383",
        "success=true，data.allowedPeriodBases 含 sales_order_effective_date，返回 configurationVersion",
        profit_basis,
    ),
    (
        "cost",
        "TC_384",
        "success=true，data 返回 csvContent、fileName 及 rowCount，导出行及金额与同筛选条件下列表全量结果一致",
        export_profit_period,
    ),
    ("cost", "TC_398", "success=false，code=INVALID_REQUEST，提示选择销售单生效日口径", invalid_request),
    ("cost", "TC_399", "success=false，code=INVALID_REQUEST，提示结束日不得早于开始日", invalid_request),
    ("cost", "TC_400", "success=false，code=DATA_SCOPE_CHANGED，提示从第一页刷新", invalid_request),
    ("fulfillment", "TC_2259", "success=true，data.items=[] 且 total=0", list_empty),
    ("fulfillment", "TC_2264", "success=true，data.items=[] 且 total=0", list_empty),
    (
        "fulfillment",
        "TC_542",
        "success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页",
        list_empty,
    ),
    (
        "fulfillment",
        "TC_551",
        "success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页",
        list_empty,
    ),
    (
        "fulfillment",
        "TC_560",
        "success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页",
        list_empty,
    ),
    (
        "fulfillment",
        "TC_568",
        "success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页",
        list_empty,
    ),
    (
        "fulfillment",
        "TC_576",
        "success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页",
        list_empty,
    ),
    (
        "fulfillment",
        "TC_581",
        "success=false，code=INVALID_REQUEST，提示 sales_order_id 不能为空",
        invalid_request,
    ),
    (
        "returns",
        "TC_1046",
        "success=false，code=INVALID_REQUEST，fieldErrors.groups 提示拆单组数必须在 1–50 之间",
        invalid_request,
    ),
    (
        "returns",
        "TC_1047",
        "success=false，code=INVALID_REQUEST，fieldErrors.lines 提示验收明细必须在 1–200 之间",
        invalid_request,
    ),
    (
        "returns",
        "TC_1048",
        "success=false，code=INVALID_REQUEST，fieldErrors.lines 提示明细行数必须在 1–200 之间",
        invalid_request,
    ),
    (
        "returns",
        "TC_1049",
        "success=false，code=INVALID_REQUEST，fieldErrors.source_fact_id 提示原资金事实不能为空",
        invalid_request,
    ),
    (
        "returns",
        "TC_1050",
        "success=false，code=INVALID_REQUEST，fieldErrors.reason 提示原因说明不能为空",
        invalid_request,
    ),
    (
        "sales_inquiry",
        "TC_1071",
        "success=true，data 返回当前销售授权范围内的询价清单与分页",
        inquiries::draft,
    ),
    ("sales_inquiry", "TC_1073", "success=true，data 包含 status、draft", inquiries::draft),
    (
        "sales_inquiry",
        "TC_1074",
        "success=true，data 返回逐 SKU 的模板销售资格校验结果，可选商品与不可选商品分别标识",
        inquiries::template_products,
    ),
    (
        "sales_inquiry",
        "TC_1076",
        "success=true，data 返回新建询价草稿身份、初始版本及安全状态",
        inquiries::draft,
    ),
    (
        "sales_inquiry",
        "TC_1078",
        "success=true，前置为可编辑询价草稿，data 返回保存后的新版本，逐行核对稳定需求",
        inquiries::draft,
    ),
    (
        "sales_inquiry",
        "TC_1086",
        "success=true，前置为可关闭询价，data 返回关闭后的状态并记录原因",
        inquiries::draft,
    ),
    (
        "sales_inquiry",
        "TC_1103",
        "success=true，已有同账号创建命令回执时 data 返回原创建结果，原询价身份保持一致",
        inquiries::draft,
    ),
    ("sales_inquiry", "TC_1104", "success=true，data=null，不生成询价", inquiries::missing_receipt),
    ("sales_inquiry", "TC_1107", "success=true，data 返回当前账号负责采购的询价及任务状态分页", list_empty),
    ("sales_inquiry", "TC_2870", "success=true，data.items=[]，data.total=0", inquiries::draft),
    (
        "sales_inquiry",
        "TC_2877",
        "success=true，草稿可编辑且携带当前版本，data 返回新版本，详情显示变更后的截止时间",
        inquiries::draft,
    ),
    (
        "sales_inquiry",
        "TC_2878",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 指向 deadline_at，草稿不改动",
        inquiries::draft,
    ),
    (
        "sales_inquiry",
        "TC_2879",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查询价草稿仍为最新版本",
        inquiries::draft,
    ),
    (
        "sales_order",
        "TC_1140",
        "success=true，data 返回销售授权范围内的订单分页和范围版本，按条件筛选",
        list_empty,
    ),
    ("sales_order", "TC_2931", "success=true，data.items=[]，总量为零，返回当前范围版本", list_empty),
    ("sales_review", "TC_1164", "success=true，data 包含 page、scope_version", list_empty),
    ("sales_selection", "TC_1180", "success=true，data 返回当前授权范围内销售方案分页", selection::booklets),
    (
        "sales_selection",
        "TC_1183",
        "success=true，data 返回当前授权范围内选品册分页和范围版本",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1185",
        "success=true，前置为可选客户及可售 SKU，data 返回新选品册状态、版本及准备进度",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1187",
        "success=true，data 返回当前授权范围内选品册分页和范围版本",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1188",
        "success=true，前置为可选客户及可售 SKU，data 返回新选品册状态、版本及准备进度",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1189",
        "success=true，前置为当前账号可读原册，data 返回目标客户的新册身份，原册未被修改",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1191",
        "success=true，前置为当前账号可读原册，data 返回目标客户的新册身份，原册未被修改",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1195",
        "success=true，data 返回选品册 ID、状态、版本、批次及允许的后续操作",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1218",
        "success=true，data 返回选品册 ID、状态、版本、批次及允许的后续操作",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_2980",
        "success=true，前置为当前账号同一幂等键已成功创建，重试返回原选品册身份且不额外创建准备任务",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_2982",
        "success=false，code=NOT_FOUND，使用可读取尚未进入公开选品的册，提示尚无选品会话",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_2985",
        "success=true，当前账号可读原册且有创建权，目标客户可选。新册和原册 ID 不同，来源规则保留，原册状态与版本不变",
        selection::booklets,
    ),
    (
        "sales_inquiry",
        "TC_2875",
        "success=true，前置为同账号已成功创建，重放返回原询价 ID，当前账户只产生一份草稿",
        inquiries::draft,
    ),
    (
        "sales_inquiry",
        "TC_2876",
        "success=false，code=CONFLICT，前置为同账号已成功创建。提示同一操作号已用于不同询价内容，未二次建单",
        inquiries::draft,
    ),
    (
        "sales_inquiry",
        "TC_1080",
        "success=true，前置为需求行及配送完整且已配置采购责任规则，data 返回已提交状态及版本，生成相应采购任务",
        inquiries::draft,
    ),
    (
        "sales_inquiry",
        "TC_1105",
        "success=true，已有同账号该动作回执时 data 返回原安全结果及版本",
        inquiries::draft,
    ),
    (
        "sales_inquiry",
        "TC_1109",
        "success=true，data 返回当前账号任务相关的询价需求及处理视图",
        inquiries::draft,
    ),
    (
        "sales_inquiry",
        "TC_1113",
        "success=true，前置为当前处理任务，data 返回退回销售补充后的询价状态及版本",
        inquiries::draft,
    ),
    (
        "sales_selection",
        "TC_1196",
        "success=true，前置为待发布选品册当前版本，data 返回已排入准备的状态及批次进度",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1219",
        "success=true，前置为待发布选品册当前版本，data 返回已排入准备的状态及批次进度",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1215",
        "success=true，前置为可作废的选品册，data 返回作废状态",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1230",
        "success=true，前置为可作废的选品册，data 返回作废状态",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1202",
        "success=true，前置为有效且已确认的当前准备批次，data.status=PUBLISHED，data.public_path 和 data.public_url 为 null，随后调用 /link 获取公开地址",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1222",
        "success=true，前置为有效且已确认的当前准备批次，data.status=PUBLISHED，data.public_path 和 data.public_url 为 null，随后调用 /link 获取公开地址",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1203",
        "success=false，code=INVALID_REQUEST，提示重新预览准备结果，选品册仍未发布",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1205",
        "success=true，前置为已发布选品册，data.public_url 和 data.public_path 相等且为当前 /s/ 开头的相对地址",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1206",
        "success=true，前置为已发布选品册，data 返回该册分享信息及当前有效链接",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1217",
        "success=true，data 返回当前选品会话、版本、已选条目及提交状态",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1223",
        "success=true，前置为已发布选品册，data.public_url 和 data.public_path 相等且为当前 /s/ 开头的相对地址",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1224",
        "success=true，前置为已发布选品册，data 返回该册分享信息及当前有效链接",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1231",
        "success=true，data 返回当前选品会话、版本、已选条目及提交状态",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1233",
        "省略 X-Selection-Access。success=true，data.kind=LOCKED，陈列和已选列表为空",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1236",
        "success=true，前置为已发布且使用该测试密码的选品册，data 返回访问凭证和解锁后的页面",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1237",
        "success=false，code=PERMISSION_DENIED，提示访问密码有误，未签发凭证",
        selection::booklets,
    ),
    (
        "sales_selection",
        "TC_1252",
        "success=true，前置为已发布且使用该测试密码的选品册，data 返回访问凭证和解锁后的页面",
        selection::booklets,
    ),
    (
        "sales_order",
        "TC_1134",
        "success=true，data 返回当前销售单的收货安排、可调整数量及并发版本",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1135",
        "前置为已生效且未关闭的销售单，只有一条可调整数量不少于 1 的实物明细，尚无供应商直连订单或已登记包裹。由有销售详情和交接权限及该单数据范围的账号先 GET 本接口，取 data.version 和 data.lines 中的 line_id。保存返回 success=true、data=null；再次 GET，核对版本已变化且同一销售行保存了请求中的收件人、电话、地区、地址与数量 1。回查销售单的 current_revision_id 保持原值",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1136",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1143",
        "前置为销售账号有建单权限并已归属业务组织，客户有效、SKU 修订可销售、我方结算主体启用且可选，销售账号可引用已上传且可用的 PDF 或图片凭证。success=true，data.commercial_status=DRAFT，首版工作副本及一条稳定销售明细已保存，返回的结算主体和凭证资产 ID 与请求一致，提交历史为空",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1144",
        "前置为销售账号有建单权限并已归属业务组织，客户有效、SKU 修订可销售、我方结算主体启用且可选，销售账号可引用已上传且可用的 PDF 或图片凭证。操作人另有提交权限，实物与服务销售审批定义已发布且存在可受理的人工节点，采购责任路径可解析。success=true，data.commercial_status=PENDING_REVIEW，存在且仅存在一笔冻结提交及对应审批实例，冻结材料包含本次建单凭证",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1145",
        "以 TC_1143 的有效无合同建单载荷为基准，仅省略 order_no。success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 order_no，无销售单或审批写入",
        orders::run,
    ),
    ("sales_order", "TC_1146", "success=true，data 包含 id、version", orders::run),
    (
        "sales_order",
        "TC_1147",
        "success=true，前置为可编辑销售草稿当前版本，data 返回新版本工作副本及请求提供的完整明细",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1148",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1149",
        "success=true，前置为可提交草稿及已启用审批配置，data 返回冻结提交快照，单据进入审核",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1150",
        "先用相同幂等键和载荷成功提交再重试。success=true，返回原冻结快照且只存在一条对应审批",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1151",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1152",
        "success=true，前置为审核中且尚未最终批准，data 返回撤回后销售详情并记录原因",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1153",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1154",
        "success=true，前置为 DRAFT 销售单当前版本，data 返回 VOIDED 的销售详情",
        orders::run,
    ),
    (
        "sales_order",
        "TC_1155",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        orders::run,
    ),
    ("sales_order", "TC_1161", "返回归属当前业务记录的凭证文件，文件类型和内容与夹具一致", orders::run),
    (
        "sales_order",
        "TC_2928",
        "success=false，code=CONFLICT，先更新同一收货安排，再用原版本保存。口径变化导致拒绝，最新收货安排保留",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2929",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 指向 lines[0].allocations[0].quantity",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2932",
        "success=false，code=NOT_FOUND，使用有销售详情权限但不具备该单数据范围的销售账号，data=null",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2933",
        "按 TC_1143 准备有效的无合同建单数据。首次成功后用同账号、同幂等键和同一完整载荷重试。success=true，返回同一销售单 ID、工作副本及凭证，销售单、稳定明细和凭证关联均未重复",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2934",
        "按 TC_1143 先用同一账号和幂等键成功保存原草稿，再仅将 order_no 改成另一个未使用的单号。success=false，code=CONFLICT，原草稿、稳定明细和凭证关联保持原样，未创建新销售单",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2936",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查工作副本和稳定明细仍为最新版本",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2937",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查销售草稿和审批记录仍为最新版本",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2938",
        "success=false，code=CONFLICT，使用符合提交条件的草稿及正确版本，预置该业务类型没有启用流程，不创建审批提交或冻结版本",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2939",
        "success=false，code=CONFLICT，当前草稿从未提交审批，不产生审批历史或更改订单状态",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2940",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查销售状态和审批任务仍为最新版本",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2941",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查销售草稿状态仍为最新版本",
        orders::run,
    ),
    (
        "sales_order",
        "TC_2943",
        "success=false，code=NOT_FOUND，有权查看销售单，但该文件属于另一销售单。提示材料不可用，不交付文件字节",
        orders::run,
    ),
    (
        "contract",
        "TC_356",
        "使用 multipart/form-data。success=true，data 返回新模板身份、名称、公司主体和编号分组，可查询已保存的 DOCX",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_357",
        "使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示只支持 Word DOCX 模板",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_358",
        "使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_359",
        "success=true，data 包含 id、version，复查业务数据反映本次操作",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_360",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_361",
        "返回 DOCX 文件，Content-Disposition 为 attachment，文件内编号占位符已替换",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_367",
        "success=true，前置为启用合同模板及当年流水已配置，data 返回领号记录、唯一合同号和模板身份",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_368",
        "前置为同一账号已成功执行该命令。success=true，返回原领号记录，同一流水只增加一次",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_369",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 command_id",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_370",
        "返回 DOCX 文件，Content-Disposition 为 attachment，文件内编号占位符已替换",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_1997",
        "success=true，预置同组织下启用和停用模板，省略 include_disabled 时只返回启用模板",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_1998",
        "success=true，预置四条可见记录，先查第一页每页两条，再查第二页。两页不重叠，total 相同，重复查第一页内容相同",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_1999",
        "success=true，前置为可见记录总量少于 100。data.items=[]，data.total 为真实命中数",
        contract_templates::run,
    ),
    ("contract", "TC_2000", "success=true，data.page_size=100，返回条数至多 100", contract_templates::run),
    (
        "contract",
        "TC_2001",
        "success=true，预置四条可见记录，先查第一页每页两条，再查第二页。两页不重叠，total 相同，重复查第一页内容相同",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2002",
        "success=true，前置为可见记录总量少于 100。data.items=[]，data.total 为真实命中数",
        contract_templates::run,
    ),
    ("contract", "TC_2003", "success=true，data.page_size=100，返回条数至多 100", contract_templates::run),
    (
        "contract",
        "TC_2004",
        "success=false，code=INVALID_REQUEST，使用 multipart/form-data。提示非预期上传字段，模板目录及流水无变动",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2005",
        "success=false，code=INVALID_REQUEST，使用 multipart/form-data。提示非预期上传字段，模板目录及流水无变动",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2006",
        "success=true，使用 multipart/form-data。登记模板并保留公司主体、文件名和编号组",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2007",
        "success=false，code=CONFLICT，使用 multipart/form-data。前置为该公司已用 FSY。提示沿用原编号组，流水不推进",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2008",
        "success=false，code=PERMISSION_DENIED，使用 multipart/form-data 和能申请合同编号的普通销售账号。缺少模板维护权限，模板不写入",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2009",
        "success=true，data.enabled=false，版本递增，已有领号的销售仍能下载同一 Word 正文",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2010",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查合同模板状态仍为最新版本",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2011",
        "success=false，code=PERMISSION_DENIED，使用仅有合同申请权限的普通销售账号，所请求的管理数据不交付",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2012",
        "success=false，code=PERMISSION_DENIED，使用仅有合同申请权限的普通销售账号，所请求的管理数据不交付",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2013",
        "success=false，code=CONFLICT，前置为同账号已用该命令标识成功领号，拒绝新用途，原编号和年度流水不变",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2014",
        "success=false，code=BUSINESS_RULE_BLOCKED，使用新的命令标识和已停用的模板，提示模板已停用，流水不变化",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2015",
        "success=false，code=INVALID_REQUEST，前置为模板对应公司主体停用。提示请选择启用的公司，流水不改变",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2016",
        "success=false，code=INVALID_REQUEST，提示申请信息无效，流水不推进",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2017",
        "success=false，code=INVALID_REQUEST，提示用途长度上限，流水不推进",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2018",
        "success=false，code=PERMISSION_DENIED，使用仅能维护模板的管理员账号，角色权限拒绝，流水不推进",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2019",
        "success=false，code=NOT_FOUND，使用拥有申请下载资格的另一账号，提示记录不存在或无权查看，未返回文件字节",
        contract_templates::run,
    ),
    (
        "contract",
        "TC_2020",
        "success=true，预置本人及其他账号申请记录，items 仅含本人申请和对应合同编号",
        contract_templates::run,
    ),
];
