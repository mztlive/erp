use serde_json::{Value, json};

use crate::cases::commerce::fixtures::SalesFixture;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::payment_execution::alter_frozen_bank;
use super::purchase_fixtures::{PendingPurchase, decision_body, open_approval_task};
use super::{
    array, assign_home_department, data, doc_request, expected_error, nonempty, provision_account,
    publish_single_node_approval, scenario,
};

const REQUESTS: &str = "/admin/purchase-payment-requests";
const VALID_GROSS: &str = "106.00";
const SUBMIT_KEY: &str = "erp-it-submit-payment-request";
const BATCH_KEY: &str = "erp-it-batch-payment-request";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, contract)| scenario("purchase_payment_request", id, contract, payment_request))
        .collect()
}

fn payment_request(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)
        .map_err(|error| format!("CSV_BLOCKED could not prepare the sales fixture: {error}"))?;
    let sale = sales
        .create_effective("ERP-IT-PAYMENT-SALES", 1)
        .map_err(|error| format!("CSV_BLOCKED could not approve the sales fixture: {error}"))?;
    let admin = session.login_admin()?;
    let fixture = PendingPurchase::from_expense(session, &admin, &nonempty(&sale, "id")?)
        .map_err(|error| format!("CSV_BLOCKED could not prepare a pending purchase: {error}"))?;
    fixture
        .approve(&fixture.decision("erp-it-purchase-for-payment")?)
        .map_err(|error| format!("CSV_BLOCKED could not approve fixture purchase: {error}"))?;
    let approved = fixture
        .verify_approved(VALID_GROSS)
        .map_err(|error| format!("CSV_BLOCKED could not read the approved purchase fixture: {error}"))?;
    let account = nonempty(&approved.payable, "id")?;
    let supplier = fixture.supplier_id.as_str();
    if matches!(case.id.as_str(), "TC_852" | "TC_857" | "TC_859") {
        return verify_candidates(case, session, &admin, supplier, &account, &approved.candidate);
    }
    let bank_accounts = array(&approved.candidate["bank_accounts"], "supplier bank account choices")?;
    let [bank] = bank_accounts else {
        return Err(format!(
            "CSV_BLOCKED expected one valid bank account for the purchase, got {bank_accounts:?}"
        )
        .into());
    };
    let bank_id = nonempty(bank, "id")?;

    let base_vars = [
        ("supplier_id", supplier),
        ("payable_account_id", account.as_str()),
        ("bank_account_id", bank_id.as_str()),
    ];
    let request = json!({
        "supplier_id":supplier,"payee_bank_account_id":bank_id,
        "lines":[{"payable_account_id":account,"amount":"1.00"}],
        "desired_payment_date":"2027-02-01","reason":"采购合同付款","attachment_ids":[],
    });

    if matches!(case.id.as_str(), "TC_860" | "TC_2697" | "TC_2698") {
        return batch_request(case, session, &admin, &request, &base_vars);
    }
    if case.id == "TC_862" {
        let response = doc_request(session, case, &admin, &base_vars)?;
        expect_field(&response, "success", &json!(true))?;
        verify_request(&response["data"], "draft", &account)?;
        let id = nonempty(&response["data"], "id")?;
        let stored = detail(session, &admin, &id)?;
        expect_field(&stored, "id", &json!(id))?;
        return verify_request(&stored, "draft", &account);
    }

    let draft = data(session, &admin, "POST", REQUESTS, Some(&json!({"data":request})))?;
    let id = nonempty(&draft, "id")?;
    verify_request(&draft, "draft", &account)?;
    let version = draft["version"].as_u64().ok_or("purchase payment draft has no lock version")?;
    let mut vars = base_vars.to_vec();
    vars.extend([("purchase_payment_request_id", id.as_str()), ("idempotency_key", SUBMIT_KEY)]);
    match case.id.as_str() {
        "TC_850" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "total", &json!(1))?;
            let [row] = array(&response["data"]["items"], "payment request list")? else {
                return Err(format!("expected one request for {supplier}: {response}").into());
            };
            expect_field(row, "id", &json!(id))?;
            expect_field(row, "supplier_id", &json!(supplier))
        },
        "TC_853" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let read = &response["data"];
            expect_field(read, "id", &json!(id))?;
            expect_field(read, "payments", &json!([]))?;
            verify_request(read, "draft", &account)
        },
        "TC_864" | "TC_883" => {
            let mut command = json!({"data":request, "expected_version":version});
            command["data"]["reason"] = json!("更新采购付款说明");
            let response = if case.id == "TC_864" {
                request_with_version(case, session, &admin, &vars, version)?
            } else {
                data(session, &admin, "PUT", &format!("{REQUESTS}/{id}"), Some(&command))?;
                let conflict = doc_request(session, case, &admin, &vars)?;
                expected_error(&conflict, "CONFLICT")?;
                detail(session, &admin, &id)?
            };
            expect_field(&response, "id", &json!(id))?;
            expect_field(&response, "version", &json!(version + 1))?;
            expect_field(&response["data"], "reason", &json!("更新采购付款说明"))?;
            verify_request(&detail(session, &admin, &id)?, "draft", &account)
        },
        "TC_2702" | "TC_2703" => {
            let response = session.request(
                &case.method,
                &bind_template(&case.url, &vars)?,
                Some(&admin),
                Some(&json!({"expected_version":version,"reason":"业务调整，申请终止","idempotency_key":SUBMIT_KEY})),
                case.expected_status,
            )?;
            expected_error(
                &response,
                if case.id == "TC_2702" { "CONFLICT" } else { "BUSINESS_RULE_BLOCKED" },
            )?;
            let read = detail(session, &admin, &id)?;
            verify_request(&read, "draft", &account)?;
            expect_field(&read, "version", &json!(version))?;
            expect_field(&read, "approval_instance_id", &Value::Null)?;
            verify_reserved(&read, "0.00")
        },
        _ => approval_requests(case, session, &admin, &id, &account, version, &vars),
    }
}

fn approval_requests(
    case: &Case,
    session: &TestSession,
    admin: &str,
    id: &str,
    account: &str,
    version: u64,
    vars: &[(&str, &str)],
) -> Result<()> {
    let approver = payment_approver(session, admin)?;
    let initial = if case.id == "TC_866" {
        request_with_version(case, session, admin, vars, version)?
    } else {
        data(
            session,
            admin,
            "POST",
            &format!("{REQUESTS}/{id}/submit"),
            Some(&json!({
                "expected_version":version,"idempotency_key":SUBMIT_KEY,
            })),
        )?
    };
    verify_request(&initial, "in_approval", account)?;
    let instance = nonempty(&initial, "approval_instance_id")?;
    let task = open_approval_task(session, &approver, "purchase_payment_request", id)?;
    let submitted = detail(session, admin, id)?;
    verify_request(&submitted, "in_approval", account)?;
    verify_reserved(&submitted, "1.00")?;
    match case.id.as_str() {
        "TC_3440" | "TC_3441" => {
            let supplier = nonempty(&submitted, "supplier_id")?;
            let bank = nonempty(&submitted["payee_account"], "account_id")?;
            alter_frozen_bank(session, admin, &supplier, &bank, case.id == "TC_3440")?;
            let response = session.request(
                "POST",
                &case.url,
                Some(&approver),
                Some(&decision_body(&task, "erp-it-frozen-bank-approve")?),
                case.expected_status,
            )?;
            expected_error(&response, "CONFLICT")?;
            let after = detail(session, admin, id)?;
            expect_field(&after, "status", &json!("in_approval"))?;
            for field in ["version", "payee_account", "payments", "work_item_id"] {
                expect_field(&after, field, &submitted[field])?;
            }
            verify_reserved(&after, "1.00")?;
            let after_task = open_approval_task(session, &approver, "purchase_payment_request", id)?;
            expect_field(&after_task, "task_version", &task["task_version"])
        },
        "TC_866" => Ok(()),
        "TC_854" => {
            let response = doc_request(session, case, admin, vars)?;
            expect_field(&response, "success", &json!(true))?;
            let frozen = &response["data"];
            expect_field(frozen, "id", &json!(id))?;
            expect_field(frozen, "submission_version", &json!(1))?;
            expect_field(frozen, "lines", &initial["lines"])?;
            expect_field(frozen, "payee_account", &initial["payee_account"])
        },
        "TC_856" => {
            let task_id = nonempty(&task, "id")?;
            let response =
                doc_request(session, case, &approver, &[("payment_request_work_item_id", &task_id)])?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &task["business_object_id"])?;
            verify_request(&response["data"], "in_approval", account)
        },
        "TC_868" => {
            let current = submitted["version"].as_u64().ok_or("submitted request lacks lock version")?;
            let result = request_with_version(case, session, admin, vars, current)?;
            expect_field(&result, "status", &json!("withdrawn"))?;
            let read = detail(session, admin, id)?;
            expect_field(&read, "status", &json!("withdrawn"))?;
            verify_reserved(&read, "0.00")?;
            let task =
                data(session, admin, "GET", &format!("/admin/work-items/{}", nonempty(&task, "id")?), None)?;
            expect_field(&task, "status", &json!("CLOSED"))
        },
        "TC_2701" => {
            let replay = request_with_version(case, session, admin, vars, version)?;
            expect_field(&replay, "id", &json!(id))?;
            expect_field(&replay, "approval_instance_id", &json!(instance))?;
            let after = open_approval_task(session, &approver, "purchase_payment_request", id)?;
            expect_field(&after, "id", &task["id"])?;
            verify_reserved(&detail(session, admin, id)?, "1.00")
        },
        _ => Err(format!("unrecognized payment request approval case {}", case.id).into()),
    }
}

fn batch_request(
    case: &Case,
    session: &TestSession,
    admin: &str,
    request: &Value,
    vars: &[(&str, &str)],
) -> Result<()> {
    let approver = payment_approver(session, admin)?;
    let batch = json!({"requests":[request], "idempotency_key":BATCH_KEY});
    let mut vars = vars.to_vec();
    vars.push(("idempotency_key", BATCH_KEY));
    let before = if case.id == "TC_860" {
        Value::Null
    } else {
        data(session, admin, "POST", &format!("{REQUESTS}/batch"), Some(&batch))?
    };
    let response = doc_request(session, case, admin, &vars)?;
    let saved = if case.id == "TC_2698" {
        expected_error(&response, "CONFLICT")?;
        &before
    } else {
        expect_field(&response, "success", &json!(true))?;
        &response["data"]
    };
    let [item] = array(saved, "submitted batch of payment requests")? else {
        return Err(format!("the submitted batch did not return one request: {saved}").into());
    };
    let id = nonempty(item, "id")?;
    if !before.is_null() {
        expect_field(item, "id", &before[0]["id"])?;
        expect_field(item, "approval_instance_id", &before[0]["approval_instance_id"])?;
    }
    let purchase_account = nonempty(&request["lines"][0], "payable_account_id")?;
    verify_request(item, "in_approval", &purchase_account)?;
    let task = open_approval_task(session, &approver, "purchase_payment_request", &id)?;
    expect_field(&task, "business_object_id", &json!(id))?;
    let read = detail(session, admin, &id)?;
    expect_field(&read["data"], "reason", &request["reason"])?;
    verify_reserved(&read, "1.00")?;
    let page = data(session, admin, "GET", REQUESTS, None)?;
    expect_field(&page, "total", &json!(1))
}

fn verify_candidates(
    case: &Case,
    session: &TestSession,
    admin: &str,
    supplier: &str,
    account: &str,
    candidate: &Value,
) -> Result<()> {
    let response = doc_request(session, case, admin, &[("supplier_id", supplier)])?;
    expect_field(&response, "success", &json!(true))?;
    match case.id.as_str() {
        "TC_852" => expect_field(&response, "data", &json!([candidate])),
        "TC_857" => {
            let page = &response["data"];
            expect_field(page, "total", &json!(1))?;
            expect_field(page, "page", &json!(1))?;
            expect_field(page, "page_size", &json!(10))?;
            expect_field(page, "items", &json!([candidate]))
        },
        "TC_859" => {
            let page = data(
                session,
                admin,
                "GET",
                &format!("{REQUESTS}/candidates/page?supplier_id={supplier}&page=1&page_size=10"),
                None,
            )?;
            expect_field(&page, "total", &json!(1))?;
            expect_field(&page, "items", &json!([candidate]))?;
            expect_field(&response, "data", &json!([account]))
        },
        _ => Err(format!("unrecognized payment candidate case {}", case.id).into()),
    }
}

fn request_with_version(
    case: &Case,
    session: &TestSession,
    token: &str,
    vars: &[(&str, &str)],
    version: u64,
) -> Result<Value> {
    let path = bind_template(&case.url, vars)?;
    let mut body: Value = serde_json::from_str(&bind_template(&case.payload, vars)?)?;
    body["expected_version"] = json!(version);
    let response = session.request(&case.method, &path, Some(token), Some(&body), case.expected_status)?;
    expect_field(&response, "success", &json!(true))?;
    Ok(response["data"].clone())
}

fn detail(session: &TestSession, admin: &str, id: &str) -> Result<Value> {
    data(session, admin, "GET", &format!("{REQUESTS}/{id}"), None)
}

fn verify_request(request: &Value, status: &str, account: &str) -> Result<()> {
    expect_field(request, "status", &json!(status))?;
    expect_field(request, "total_amount", &json!("1.00"))?;
    let [line] = array(&request["lines"], "payment request lines")? else {
        return Err(format!("expected one purchase line in the request: {request}").into());
    };
    expect_field(line, "payable_account_id", &json!(account))?;
    expect_field(line, "requested_amount", &json!("1.00"))
}

fn verify_reserved(request: &Value, amount: &str) -> Result<()> {
    let [line] = array(&request["current_lines"], "payment request current lines")? else {
        return Err(format!("expected one current purchase line in the request: {request}").into());
    };
    expect_field(line, "current_reserved_total", &json!(amount))
}

pub(super) fn payment_approver(session: &TestSession, admin: &str) -> Result<String> {
    let account = "finance-payment-request-approver";
    let user = provision_account(
        session,
        admin,
        account,
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:list",
            "work_item:detail",
            "purchase_payment_request:detail",
        ],
    )?;
    assign_home_department(session, admin, &user)?;
    publish_single_node_approval(session, admin, "purchase_payment_request", &user)?;
    session.login(account, session.admin_password())
}

const CONTRACTS: &[(&str, &str)] = &[
    (
        "TC_3440",
        "财务末审前，付款申请已冻结供应商账户 A 及其版本，批准前净已付 0.00，申请占用 1.00。停用 A 并启用另一默认账户 B。独立审批人以当前末审任务版本办理，申请仍为 in_approval，快照仍指原 A 与原版本，审批任务仍开放；出纳任务、付款、核销、回单关联均未新增，占用仍为 1.00。",
    ),
    (
        "TC_3441",
        "财务末审前，付款申请已冻结供应商账户 A 及其版本，批准前净已付 0.00，申请占用 1.00。仅更新 A 的开户资料使版本递增，A 仍有效，申请快照未变。独立审批人以当前末审任务版本办理，申请仍为 in_approval，快照仍指原 A 与原版本，审批任务仍开放；出纳任务、付款、核销、回单关联均未新增，占用仍为 1.00。",
    ),
    ("TC_850", "success=true，data.items 只含该供应商可见申请，返回 total"),
    ("TC_852", "success=true，data 为候选数组，候选的可申请余额大于零"),
    ("TC_853", "success=true，data 返回申请及核准金额、当前行和付款进度"),
    ("TC_854", "success=true，以有可见历史提交版本的申请执行，data 返回该版本的冻结内容"),
    ("TC_856", "success=true，data 返回该工作项绑定的付款申请而且 ID 与任务业务对象一致"),
    ("TC_857", "success=true，data.items 只含该供应商可申请候选并满足分页条件"),
    ("TC_859", "success=true，data 为 ID 数组，与同筛选候选分页的全集一致"),
    (
        "TC_860",
        "success=true，data 为同一事务创建后立即送审的申请数组。每行 status=in_approval，额度已占用，审批任务与申请一一关联",
    ),
    (
        "TC_862",
        "success=true，以具有可申请额度的应付候选及有效收款账户执行，data.status=draft，返回所填申请金额",
    ),
    (
        "TC_864",
        "success=true，以有编辑资格的草稿和当前版本执行，data 返回更新后的申请原因及版本。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_866",
        "success=true，以当前草稿及可申请余额执行，data.status=in_approval，生成审批记录。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_868",
        "success=true，以可撤回的申请人和当前版本执行，data.status=withdrawn。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_883",
        "先将可提交草稿更新到版本 2，使用未用过的幂等键。success=false，code=CONFLICT，原申请仍为草稿",
    ),
    (
        "TC_2697",
        "保持原申请人的业务权限。首次同批成功后保持顺序、表单和幂等键不变重试，返回相同申请 ID 及顺序，审批任务及预占每份各一组",
    ),
    (
        "TC_2698",
        "先使用相同操作号批量创建原申请。保持申请来源、金额、账户和顺序，只修改说明。success=false，code=CONFLICT，已有申请及占用保持原值",
    ),
    (
        "TC_2701",
        "同一采购员在第一次提交后保持原版本参数、幂等键和权限重试。返回原申请 ID，审批实例只创建一次，应付占用合计与首次提交相同",
    ),
    (
        "TC_2702",
        "使用已保存但从未提交、尚无审批绑定的草稿，当前版本与请求版本相同。success=false，code=CONFLICT，原草稿保持，未产生审批和额度占用",
    ),
    (
        "TC_2703",
        "当前版本等于请求版本，使用有关闭操作资格的账号。success=false，code=BUSINESS_RULE_BLOCKED，提示仅允许关闭有效付款授权，原草稿状态保持",
    ),
];
