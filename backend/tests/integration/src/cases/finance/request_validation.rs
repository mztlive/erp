use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, RegisteredCase, bind_template, expect_field};

use super::{data, doc_request, expected_error, nonempty, scenario};

const INVALID_JSON_CONTRACT: &str =
    "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入";
const MISSING_MULTIPART_COMMAND: &str =
    "success=false，code=INVALID_REQUEST，errorMessage 提示缺少操作信息，无业务写入";
const PROBE_VARS: &[(&str, &str)] = &[
    ("purchase_order_id", ABSENT_FIXTURE_ID),
    ("purchase_change_id", ABSENT_FIXTURE_ID),
    ("sales_order_id", ABSENT_FIXTURE_ID),
    ("purchase_payment_request_id", ABSENT_FIXTURE_ID),
    ("payment_request_work_item_id", ABSENT_FIXTURE_ID),
    ("payable_account_id", ABSENT_FIXTURE_ID),
    ("expense_line_id", ABSENT_FIXTURE_ID),
    ("customer_receipt_id", ABSENT_FIXTURE_ID),
    ("invoice_id", ABSENT_FIXTURE_ID),
    ("invoice_request_id", ABSENT_FIXTURE_ID),
    ("file_asset_id", ABSENT_FIXTURE_ID),
    ("sales_order_no", "ERP-IT-ORDER"),
    ("supplier_id", ABSENT_FIXTURE_ID),
    ("sourcing_work_item_id", ABSENT_FIXTURE_ID),
    ("receivable_entry_id", ABSENT_FIXTURE_ID),
    ("bank_account_id", ABSENT_FIXTURE_ID),
    ("idempotency_key", "erp-it-finance-boundary"),
];
type ValidationGroup = (&'static str, &'static [&'static str], &'static [&'static str]);
const GROUPS: &[ValidationGroup] = &[
    (
        "purchase_order",
        &[
            "TC_797", "TC_799", "TC_805", "TC_807", "TC_809", "TC_811", "TC_813", "TC_816", "TC_821",
            "TC_823", "TC_828", "TC_832", "TC_836", "TC_838", "TC_844",
        ],
        &["/admin/purchase-orders", "/admin/purchase-change-orders"],
    ),
    (
        "purchase_payment_request",
        &["TC_861", "TC_863", "TC_865", "TC_867", "TC_869", "TC_871", "TC_874", "TC_876", "TC_880"],
        &["/admin/purchase-payment-requests"],
    ),
    (
        "payable",
        &["TC_733", "TC_736", "TC_745"],
        &["/admin/payable-accounts", "/admin/purchase-invoice-allocations"],
    ),
    (
        "receivable",
        &[
            "TC_892", "TC_897", "TC_900", "TC_902", "TC_904", "TC_906", "TC_908", "TC_912", "TC_917",
            "TC_920", "TC_922", "TC_924", "TC_934", "TC_940", "TC_942", "TC_944",
        ],
        &[
            "/admin/receivable-accounts",
            "/admin/customer-receipts",
            "/admin/sales-invoice-requests",
            "/admin/invoices",
        ],
    ),
];

pub(super) fn cases() -> Vec<RegisteredCase> {
    let mut cases = GROUPS
        .iter()
        .flat_map(|&(module, ids, _)| {
            ids.iter().map(move |&id| scenario(module, id, INVALID_JSON_CONTRACT, reject_empty_json))
        })
        .collect::<Vec<_>>();
    cases.push(scenario(
        "purchase_order",
        "TC_825",
        "Axum JSON 字段解码拒绝，返回文本错误，无采购变更写入",
        reject_invalid_draft,
    ));
    cases.extend(["TC_886", "TC_887"].into_iter().map(|id| {
        scenario(
            "purchase_payment_request",
            id,
            "success=false，code=INVALID_REQUEST，提示任务材料与历史提交材料须分别读取",
            reject_ambiguous_material_source,
        )
    }));
    for (module, ids) in [
        ("purchase_order", &["TC_834"][..]),
        ("purchase_payment_request", &["TC_878"][..]),
        ("payable", &["TC_747"][..]),
        ("receivable", &["TC_926", "TC_928", "TC_930", "TC_932", "TC_937"][..]),
    ] {
        cases.extend(
            ids.iter().map(|&id| scenario(module, id, MISSING_MULTIPART_COMMAND, reject_missing_command)),
        );
    }
    for (module, ids) in [
        ("purchase_order", &["TC_795", "TC_818", "TC_840"][..]),
        ("purchase_payment_request", &["TC_851", "TC_858"][..]),
        ("payable", &["TC_731", "TC_738", "TC_743"][..]),
        ("receivable", &["TC_890", "TC_895", "TC_910", "TC_915"][..]),
    ] {
        cases.extend(
            ids.iter()
                .map(|&id| scenario(module, id, "success=false，code=QUERY_INVALID", reject_invalid_query)),
        );
    }
    cases.extend(
        EXTRA_CONTRACTS.iter().map(|&(module, id, contract)| scenario(module, id, contract, verify_boundary)),
    );
    cases
}

fn verify_boundary(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    if matches!(case.id.as_str(), "TC_855" | "TC_946") {
        let path = bind_template(&case.url, PROBE_VARS)?;
        let authorization = format!("Bearer {admin}");
        let response = session.send(&case.method, &path, &[("authorization", &authorization)], None)?;
        response.expect_status(&case.method, &path, case.expected_status)?;
        let content_type =
            response.headers.get("content-type").and_then(|value| value.to_str().ok()).unwrap_or_default();
        if !content_type.starts_with("text/plain") || response.body.is_empty() {
            return Err(
                format!("expected a framework path extraction rejection, got {content_type:?}").into()
            );
        }
        return Ok(());
    }
    if case.id == "TC_2707" {
        let response = doc_request(session, case, &admin, PROBE_VARS)?;
        expect_field(&response, "success", &json!(true))?;
        let page = &response["data"];
        expect_field(page, "page", &json!(1))?;
        expect_field(page, "page_size", &json!(100))?;
        if page["items"].as_array().is_none_or(|items| items.len() > 100) {
            return Err(format!("page returned more than 100 items or no item array: {page}").into());
        }
        return Ok(());
    }

    let reads = reads_for(case)?;
    let before = list_snapshot(session, &admin, reads)?;
    let response = doc_request(session, case, &admin, PROBE_VARS)?;
    let field = match case.id.as_str() {
        "TC_845" => Some(("expected_lock_version", "版本")),
        "TC_846" => Some(("lines", "200")),
        "TC_847" => Some(("lines", "明细")),
        _ => None,
    };
    if let Some((field, hint)) = field {
        expected_error(&response, "INVALID_REQUEST")?;
        if !nonempty(&response["fieldErrors"], field)?.contains(hint) {
            return Err(
                format!("the {field} error did not explain the violated constraint: {response}").into()
            );
        }
    } else {
        expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
        let message = nonempty(&response, "errorMessage")?;
        let explains_error = if case.id == "TC_2700" {
            message.contains("正数") || message.contains("大于零")
        } else {
            message.contains("重复")
        };
        if !explains_error {
            return Err(
                format!("the payment request error did not explain the rejected input: {response}").into()
            );
        }
        let tasks = data(
            session,
            &admin,
            "GET",
            "/admin/work-items?scope=mine&work_item_type=DOCUMENT_APPROVAL",
            None,
        )?;
        expect_field(&tasks, "items", &json!([]))?;
    }
    let after = list_snapshot(session, &admin, reads)?;
    require_same_snapshot(&before, &after)
}

fn reject_empty_json(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let reads = reads_for(case)?;
    let before = list_snapshot(session, &admin, reads)?;
    let response = doc_request(session, case, &admin, PROBE_VARS)?;
    expected_error(&response, "REQUEST_FIELD_INVALID")?;
    if !response["fieldErrors"].as_object().is_some_and(|errors| !errors.is_empty()) {
        return Err(format!("field validation errors were absent: {response}").into());
    }
    let after = list_snapshot(session, &admin, reads)?;
    require_same_snapshot(&before, &after)
}

fn reject_invalid_draft(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let reads = &["/admin/purchase-change-orders"];
    let before = list_snapshot(session, &admin, reads)?;
    let authorization = format!("Bearer {admin}");
    let path = bind_template(&case.url, PROBE_VARS)?;
    let response = session.send(
        &case.method,
        &path,
        &[("authorization", &authorization), ("content-type", "application/json")],
        Some(case.payload.as_bytes()),
    )?;
    response.expect_status(&case.method, &path, case.expected_status)?;
    let content_type =
        response.headers.get("content-type").and_then(|value| value.to_str().ok()).unwrap_or_default();
    if !content_type.starts_with("text/plain") || response.body.is_empty() {
        return Err(format!("expected a non-empty Axum text rejection, got {content_type:?}").into());
    }
    let after = list_snapshot(session, &admin, reads)?;
    require_same_snapshot(&before, &after)
}

fn reject_ambiguous_material_source(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let response = doc_request(session, case, &admin, PROBE_VARS)?;
    expected_error(&response, "INVALID_REQUEST")?;
    expect_field(&response, "data", &Value::Null)?;
    let message = nonempty(&response, "errorMessage")?;
    if !message.contains("任务材料与历史提交材料须分别读取") {
        return Err(format!("response did not explain conflicting sources: {message}").into());
    }
    Ok(())
}

fn reject_missing_command(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let reads = reads_for(case)?;
    let before = list_snapshot(session, &admin, reads)?;
    let path = bind_template(&case.url, PROBE_VARS)?;
    let specification: Value = serde_json::from_str(&case.payload)?;
    let part = &specification["multipart"][0];
    let name = nonempty(part, "name")?;
    let value = nonempty(part, "value")?;
    let boundary = "erp-it-finance-missing-command";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n--{boundary}--\r\n"
    );
    let authorization = format!("Bearer {admin}");
    let content_type = format!("multipart/form-data; boundary={boundary}");
    let response = session.send(
        &case.method,
        &path,
        &[("authorization", &authorization), ("content-type", &content_type)],
        Some(body.as_bytes()),
    )?;
    response.expect_status(&case.method, &path, case.expected_status)?;
    let response = response.json()?;
    expected_error(&response, "INVALID_REQUEST")?;
    let message = nonempty(&response, "errorMessage")?;
    if !message.contains("缺少操作信息") {
        return Err(format!("response did not report the missing multipart command: {message}").into());
    }
    let after = list_snapshot(session, &admin, reads)?;
    require_same_snapshot(&before, &after)
}

fn reject_invalid_query(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let response = doc_request(session, case, &admin, PROBE_VARS)?;
    expected_error(&response, "QUERY_INVALID")
}

fn reads_for(case: &Case) -> Result<&'static [&'static str]> {
    GROUPS
        .iter()
        .find(|&&(module, _, _)| module == case.module)
        .map(|&(_, _, reads)| reads)
        .ok_or_else(|| "missing validation read-back configuration".into())
}

fn list_snapshot(session: &TestSession, admin: &str, reads: &[&str]) -> Result<Vec<Value>> {
    reads
        .iter()
        .map(|path| {
            let page = data(session, admin, "GET", path, None)?;
            let items =
                page["items"].as_array().ok_or_else(|| format!("missing list items in {path}: {page}"))?;
            Ok(json!([path, page["total"], items]))
        })
        .collect()
}

fn require_same_snapshot(before: &[Value], after: &[Value]) -> Result<()> {
    if before != after {
        return Err(format!("invalid request changed business records from {before:?} to {after:?}").into());
    }
    Ok(())
}

const EXTRA_CONTRACTS: &[(&str, &str, &str)] = &[
    (
        "purchase_order",
        "TC_845",
        "success=false，code=INVALID_REQUEST，fieldErrors.expected_lock_version 提示版本无效",
    ),
    (
        "purchase_order",
        "TC_846",
        "success=false，code=INVALID_REQUEST，fieldErrors.lines 提示分配明细须在 1–200 行之间",
    ),
    (
        "purchase_order",
        "TC_847",
        "success=false，code=INVALID_REQUEST，fieldErrors.lines 提示必须提供目标明细",
    ),
    ("purchase_payment_request", "TC_855", "框架路径提取失败，响应不包含申请数据"),
    (
        "purchase_payment_request",
        "TC_2696",
        "success=false，code=BUSINESS_RULE_BLOCKED，提示同一应付子账不能在同一批次中重复申请。无申请、占用及审批任务",
    ),
    (
        "purchase_payment_request",
        "TC_2699",
        "success=false，code=BUSINESS_RULE_BLOCKED，提示同一申请不得重复选择采购单，无申请草稿",
    ),
    (
        "purchase_payment_request",
        "TC_2700",
        "success=false，code=BUSINESS_RULE_BLOCKED，提示申请行金额必须为正数，无申请草稿",
    ),
    ("purchase_payment_request", "TC_2707", "success=true，page=1，page_size=100，items 的数量不超过 100"),
    ("receivable", "TC_946", "框架路径参数提取失败，响应不包含应收来源"),
];
