//! Request validation for fulfillment, return and inventory commands.

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::{HttpResponse, TestSession};
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, CaseHandler, RegisteredCase, bind_template, expect_field};

use super::file_asset::PNG;

const FINANCIAL_DOCUMENTS: &[(&str, &str)] = &[
    ("sales-return-cases", "sales_return_case"),
    ("purchase-return-orders", "purchase_return_order"),
    ("customer-refunds", "customer_refund"),
    ("supplier-refunds", "supplier_refund"),
    ("receipt-reversals", "receipt_reversal"),
    ("payment-reversals", "payment_reversal"),
];

pub fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(module, id, expected_contract, check)| RegisteredCase {
            module,
            id,
            expected_contract,
            handler: CaseHandler::Scenario(match check {
                Check::Query => query_rejection,
                Check::ReturnWire => return_wire_rejection,
                Check::RetiredDirectReturn => retired_direct_return,
                Check::FulfillmentWire(_) => fulfillment_wire_rejection,
                Check::Multipart(_, _) => multipart_rejection,
                Check::Inventory(_, _) => inventory_rejection,
            }),
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Check {
    Query,
    ReturnWire,
    RetiredDirectReturn,
    FulfillmentWire(&'static str),
    Multipart(&'static str, &'static str),
    Inventory(&'static str, &'static str),
}

fn variant(case: &Case) -> Result<Check> {
    CONTRACTS
        .iter()
        .find(|entry| entry.1 == case.id)
        .map(|entry| entry.3)
        .ok_or_else(|| format!("missing input contract for {}", case.id).into())
}

fn query_rejection(case: &Case, session: &TestSession) -> Result<()> {
    let token = session.login_admin()?;
    let body = exercise(case, session, &token, &[])?;
    failure(&body, "QUERY_INVALID")?;
    if case.expected_result.contains("提示 page") {
        check_message(&body, "查询条件格式")?;
    }
    Ok(())
}

fn return_wire_rejection(case: &Case, session: &TestSession) -> Result<()> {
    let token = session.login_admin()?;
    let collection = case.url.split('/').nth(2).ok_or("return case omitted its route")?;
    let (listed_collection, resource) = FINANCIAL_DOCUMENTS
        .iter()
        .find(|(route, _)| *route == collection)
        .copied()
        .unwrap_or(("purchase-return-orders", "purchase_direct_return_task"));
    let audit_url = format!("/admin/audit-logs?resource_type={resource}&success=true&page_size=100");
    let list_url = match listed_collection {
        "supplier-refunds" | "receipt-reversals" | "payment-reversals" => None,
        _ => Some(format!("/admin/{listed_collection}?page=1&page_size=100")),
    };
    let (before, list_before) = ledger(session, &token, &audit_url, list_url.as_deref())?;
    let body = exercise(case, session, &token, &[])?;
    failure(&body, "REQUEST_FIELD_INVALID")?;
    let (after, list_after) = ledger(session, &token, &audit_url, list_url.as_deref())?;
    if before != after || list_before != list_after {
        return Err(format!("{} changed the document ledger or successful audit entries", case.id).into());
    }
    Ok(())
}

fn retired_direct_return(case: &Case, session: &TestSession) -> Result<()> {
    let token = session.login_admin()?;
    let url = "/admin/purchase-return-orders?page=1&page_size=100";
    let before = page_records(&data(session, &token, url)?)?;
    let body = exercise(case, session, &token, &[])?;
    failure(&body, "BUSINESS_RULE_BLOCKED")?;
    check_message(&body, "销售退货")?;
    if page_records(&data(session, &token, url)?)? != before {
        return Err("retired direct-return command changed the purchase return ledger".into());
    }
    Ok(())
}

fn fulfillment_wire_rejection(case: &Case, session: &TestSession) -> Result<()> {
    let Check::FulfillmentWire(field) = variant(case)? else { unreachable!() };
    let token = session.login_admin()?;
    let body = if case.id == "TC_586" {
        let mut payload: Value = serde_json::from_str(&render(&case.payload, &[])?)?;
        payload["expected_sales_order_version"] = json!(1);
        session.request(&case.method, &case.url, Some(&token), Some(&payload), case.expected_status)?
    } else {
        exercise(case, session, &token, &[])?
    };
    failure(&body, "REQUEST_FIELD_INVALID")?;
    field_error(&body, field)
}

fn multipart_rejection(case: &Case, session: &TestSession) -> Result<()> {
    let Check::Multipart(code, message) = variant(case)? else { unreachable!() };
    let token = session.login_admin()?;
    let path = render(&case.url, &[])?;
    let mut command = serde_json::from_str::<Value>(&render(&case.payload, &[])?)?;
    if matches!(case.id.as_str(), "TC_566" | "TC_574") {
        command["multipart"][0]["value"]["version"] = json!(1);
    }
    let parts = command["multipart"].as_array().ok_or("expected multipart fixtures in the CSV")?;
    let response = send_multipart(session, &case.method, &path, &token, parts)?;
    response.expect_status(&case.method, &path, case.expected_status)?;
    let body = response.json()?;
    expect_field(&body, "status", &json!(case.expected_status))?;
    failure(&body, code)?;
    check_message(&body, message)
}

fn inventory_rejection(case: &Case, session: &TestSession) -> Result<()> {
    let Check::Inventory(code, message_or_field) = variant(case)? else { unreachable!() };
    let token = session.login_admin()?;
    let adjustments = "/admin/stock-adjustments?page=1&page_size=100";
    let takes_command = case.method != "GET";
    let before = takes_command.then(|| data(session, &token, adjustments)).transpose()?;
    let body = exercise(case, session, &token, &[])?;
    failure(&body, code)?;
    if let Some(field) = message_or_field.strip_prefix("field:") {
        field_error(&body, field)?;
    } else if !message_or_field.is_empty() {
        check_message(&body, message_or_field)?;
    }
    if let Some(before) = before {
        let after = data(session, &token, adjustments)?;
        if after["items"] != before["items"] || after["total"] != before["total"] {
            return Err("rejected command changed the stock adjustment ledger".into());
        }
    }
    Ok(())
}

fn ledger(
    session: &TestSession,
    token: &str,
    audit_url: &str,
    list_url: Option<&str>,
) -> Result<(Value, Option<Value>)> {
    let audit = page_records(&data(session, token, audit_url)?)?;
    let list = list_url.map(|path| page_records(&data(session, token, path)?)).transpose()?;
    Ok((audit, list))
}

fn page_records(page: &Value) -> Result<Value> {
    let items = page["items"].as_array().ok_or("ledger page did not return items")?;
    let total = page["total"].as_u64().ok_or("ledger page did not return a count")?;
    Ok(json!({"items": items,"total":total}))
}

pub(super) fn data(session: &TestSession, token: &str, path: &str) -> Result<Value> {
    let response = session.request("GET", path, Some(token), None, 200)?;
    expect_field(&response, "success", &json!(true))?;
    Ok(response["data"].clone())
}

pub(super) fn exercise(
    case: &Case,
    session: &TestSession,
    token: &str,
    fields: &[(&str, &str)],
) -> Result<Value> {
    let path = render(&case.url, fields)?;
    let payload = if case.payload.is_empty() {
        None
    } else {
        Some(serde_json::from_str::<Value>(&render(&case.payload, fields)?)?)
    };
    session.request(&case.method, &path, Some(token), payload.as_ref(), case.expected_status)
}

/// In parser-only requests every unused identifier remains syntactically valid.
/// Scenarios exercising business rules supply their persisted identifiers explicitly.
pub(super) fn render(template: &str, fields: &[(&str, &str)]) -> Result<String> {
    let mut values = fields.to_vec();
    for placeholder in template.split("${").skip(1) {
        let (name, _) = placeholder.split_once('}').ok_or("invalid CSV variable")?;
        if values.iter().any(|(key, _)| *key == name) {
            continue;
        }
        let value = match name {
            "fulfillment_evidence" => "fixture.png",
            "adjustment_no" => "IT-REJECTED-ADJUSTMENT",
            "idempotency_key" | "request_key" => "it-invalid-request",
            name if name.ends_with("_version") => "1",
            name if name.ends_with("_id") => ABSENT_FIXTURE_ID,
            _ => return Err(format!("missing a fixture variable {name}").into()),
        };
        values.push((name, value));
    }
    bind_template(template, &values)
}

pub(super) fn failure(body: &Value, code: &str) -> Result<()> {
    expect_field(body, "success", &json!(false))?;
    expect_field(body, "code", &json!(code))
}

pub(super) fn check_message(body: &Value, fragment: &str) -> Result<()> {
    if !body["errorMessage"].as_str().is_some_and(|message| message.contains(fragment)) {
        return Err(
            format!("expected error message containing {fragment:?}, got {}", body["errorMessage"]).into()
        );
    }
    Ok(())
}

fn field_error(body: &Value, field: &str) -> Result<()> {
    if !body["fieldErrors"][field].as_str().is_some_and(|value| !value.is_empty()) {
        return Err(format!("expected fieldErrors.{field}, got {}", body["fieldErrors"]).into());
    }
    Ok(())
}

pub(super) fn send_multipart(
    session: &TestSession,
    method: &str,
    path: &str,
    token: &str,
    parts: &[Value],
) -> Result<HttpResponse> {
    const BOUNDARY: &str = "erp-it-fulfillment-evidence";
    let mut bytes = Vec::new();
    for part in parts {
        let name = part["name"].as_str().ok_or("missing multipart part name")?;
        if let Some(filename) = part["filename"].as_str() {
            let mime_type = part["content_type"].as_str().ok_or("missing multipart file type")?;
            let fixture = match mime_type {
                "image/png" => PNG,
                "application/pdf" => super::file_asset::PDF,
                _ => return Err(format!("no fixture for {mime_type}").into()),
            };
            bytes.extend_from_slice(format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {mime_type}\r\n\r\n"
            ).as_bytes());
            bytes.extend_from_slice(fixture);
        } else {
            bytes.extend_from_slice(format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\nContent-Type: application/json\r\n\r\n"
            ).as_bytes());
            serde_json::to_writer(&mut bytes, &part["value"])?;
        }
        bytes.extend_from_slice(b"\r\n");
    }
    bytes.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    let content_type = format!("multipart/form-data; boundary={BOUNDARY}");
    let auth = format!("Bearer {token}");
    session.send(method, path, &[("authorization", &auth), ("content-type", &content_type)], Some(&bytes))
}

const CONTRACTS: &[(&str, &str, &str, Check)] = &[
    ("returns", "TC_951", "success=false，code=QUERY_INVALID", Check::Query),
    (
        "returns",
        "TC_953",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_955",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_958",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_960",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_962",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_964",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_966",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_968",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_970",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_972",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_974",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_976",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_978",
        "code=BUSINESS_RULE_BLOCKED，errorMessage 提示从销售退货或售后单发起，没有新退货单",
        Check::RetiredDirectReturn,
    ),
    (
        "returns",
        "TC_980",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    ("returns", "TC_982", "success=false，code=QUERY_INVALID", Check::Query),
    (
        "returns",
        "TC_984",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_987",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_989",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_991",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_993",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_995",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    ("returns", "TC_997", "success=false，code=QUERY_INVALID", Check::Query),
    (
        "returns",
        "TC_999",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1001",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1004",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1006",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1008",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1010",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1013",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1015",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1017",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1019",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1022",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1024",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1026",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1028",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1031",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1033",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1035",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1037",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1039",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1041",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1043",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "returns",
        "TC_1045",
        "success=false，code=REQUEST_FIELD_INVALID，请求缺少必填字段或整体类型错误，无业务写入",
        Check::ReturnWire,
    ),
    (
        "fulfillment",
        "TC_541",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        Check::FulfillmentWire("expected_version"),
    ),
    ("fulfillment", "TC_543", "success=false，code=QUERY_INVALID，提示 page 格式错误", Check::Query),
    (
        "fulfillment",
        "TC_545",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 receipt_no",
        Check::FulfillmentWire("receipt_no"),
    ),
    (
        "fulfillment",
        "TC_548",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        Check::FulfillmentWire("version"),
    ),
    (
        "fulfillment",
        "TC_550",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        Check::FulfillmentWire("version"),
    ),
    ("fulfillment", "TC_552", "success=false，code=QUERY_INVALID，提示 page 格式错误", Check::Query),
    (
        "fulfillment",
        "TC_554",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 delivery_no",
        Check::FulfillmentWire("delivery_no"),
    ),
    (
        "fulfillment",
        "TC_557",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        Check::FulfillmentWire("version"),
    ),
    (
        "fulfillment",
        "TC_559",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version",
        Check::FulfillmentWire("version"),
    ),
    (
        "fulfillment",
        "TC_563",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 fulfillment_no",
        Check::FulfillmentWire("fulfillment_no"),
    ),
    (
        "fulfillment",
        "TC_566",
        "使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示现场图片凭证与确认命令不匹配",
        Check::Multipart("INVALID_REQUEST", "现场图片"),
    ),
    (
        "fulfillment",
        "TC_567",
        "使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段",
        Check::Multipart("INVALID_REQUEST", "缺少操作信息"),
    ),
    (
        "fulfillment",
        "TC_571",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 fulfillment_no",
        Check::FulfillmentWire("fulfillment_no"),
    ),
    (
        "fulfillment",
        "TC_574",
        "使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示现场图片凭证与确认命令不匹配",
        Check::Multipart("INVALID_REQUEST", "现场图片"),
    ),
    (
        "fulfillment",
        "TC_575",
        "使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段",
        Check::Multipart("INVALID_REQUEST", "缺少操作信息"),
    ),
    ("fulfillment", "TC_577", "success=false，code=QUERY_INVALID，提示 page 格式错误", Check::Query),
    (
        "fulfillment",
        "TC_579",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 sales_order_id",
        Check::FulfillmentWire("sales_order_id"),
    ),
    ("fulfillment", "TC_582", "success=false，code=QUERY_INVALID，提示 page 格式错误", Check::Query),
    (
        "fulfillment",
        "TC_586",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 sales_order_id",
        Check::FulfillmentWire("sales_order_id"),
    ),
    (
        "fulfillment",
        "TC_590",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 lines",
        Check::FulfillmentWire("lines"),
    ),
    (
        "fulfillment",
        "TC_592",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 expected_version",
        Check::FulfillmentWire("expected_version"),
    ),
    (
        "fulfillment",
        "TC_2254",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 指向 lines[0].allocations[0].quantity",
        Check::FulfillmentWire("lines[0].allocations[0].quantity"),
    ),
    (
        "inventory",
        "TC_629",
        "code=INVALID_REQUEST，提示时间区间不合法",
        Check::Inventory("INVALID_REQUEST", "时间区间"),
    ),
    (
        "inventory",
        "TC_635",
        "code=INVALID_REQUEST，fieldErrors.lines 有明细行数提示，无单据落库",
        Check::Inventory("INVALID_REQUEST", "field:lines"),
    ),
    (
        "inventory",
        "TC_636",
        "code=REQUEST_FIELD_INVALID，fieldErrors.expected_balance_version 非空",
        Check::Inventory("REQUEST_FIELD_INVALID", "field:expected_balance_version"),
    ),
    (
        "inventory",
        "TC_642",
        "code=INVALID_REQUEST，提示刷新页面",
        Check::Inventory("INVALID_REQUEST", "刷新"),
    ),
    (
        "inventory",
        "TC_645",
        "code=INVALID_REQUEST，提示刷新页面，未启动审批",
        Check::Inventory("INVALID_REQUEST", "刷新"),
    ),
    ("inventory", "TC_648", "code=QUERY_INVALID", Check::Query),
    (
        "inventory",
        "TC_651",
        "code=CONFLICT，提示过账只能由最终审批通过触发，未记账",
        Check::Inventory("CONFLICT", "审批"),
    ),
    (
        "inventory",
        "TC_2370",
        "code=INVALID_REQUEST，提示改用经办人实际账号标识",
        Check::Inventory("INVALID_REQUEST", "账号"),
    ),
    (
        "inventory",
        "TC_2371",
        "code=INVALID_REQUEST，提示排序字段无效",
        Check::Inventory("INVALID_REQUEST", "排序"),
    ),
];
