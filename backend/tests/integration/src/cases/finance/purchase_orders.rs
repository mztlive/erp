use serde_json::{Value, json};

use crate::cases::commerce::fixtures::SalesFixture;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::financial_attachments::pdf_case;
use super::purchase_fixtures::{
    EXPENSE_KEY, EXPENSE_TERMS, PendingPurchase, create_purchase_supplier, purchase_approver,
};
use super::{array, data, doc_request, expect_money, expected_error, nonempty, scenario};

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(id, contract)| scenario("purchase_order", id, contract, purchase_order)).collect()
}

fn purchase_order(case: &Case, session: &TestSession) -> Result<()> {
    let sale = SalesFixture::new(session)
        .and_then(|fixture| fixture.create_effective("ERP-IT-PURCHASE-ORDER-SALE", 1))
        .map_err(|error| format!("CSV_BLOCKED could not prepare the effective sale: {error}"))?;
    let admin = session.login_admin()?;
    let sale_id = nonempty(&sale, "id")?;
    let sale_no = nonempty(&sale, "order_no")?;
    let scope = [("sales_order_id", sale_id.as_str()), ("sales_order_no", sale_no.as_str())];
    match case.id.as_str() {
        "TC_839" | "TC_841" => {
            let response = doc_request(session, case, &admin, &scope)?;
            expect_field(&response, "success", &json!(true))?;
            let result = &response["data"];
            if case.id == "TC_839" {
                expect_field(result, "total", &json!(1))?;
                let [row] = array(&result["items"], "expense purchase sales sources")? else {
                    return Err(
                        format!("expected one expense source matching the sale number: {result}").into()
                    );
                };
                expect_field(row, "id", &json!(sale_id))?;
                return expect_field(row, "order_no", &json!(sale_no));
            }
            expect_field(result, "id", &json!(sale_id))?;
            expect_field(result, "order_no", &json!(sale_no))?;
            let [line] = array(&result["lines"], "expense source sales lines")? else {
                return Err(format!("expected one sales line in expense source: {result}").into());
            };
            let original = &sale["lines"][0];
            return expect_field(line, "id", &original["id"]);
        },
        "TC_831" => {
            let approver = purchase_approver(session, &admin)?;
            let supplier = create_purchase_supplier(session, &admin, "new-expense")?;
            let response = doc_request(
                session,
                case,
                &admin,
                &[
                    ("sales_order_id", &sale_id),
                    ("supplier_id", &supplier),
                    ("payment_term_code", EXPENSE_TERMS),
                    ("idempotency_key", EXPENSE_KEY),
                ],
            )?;
            expect_field(&response, "success", &json!(true))?;
            let id = nonempty(&response["data"], "purchase_order_id")?;
            let order = PendingPurchase::from_order(session, &admin, approver, id, supplier)?;
            return verify_expense_line(&order.recent_order()?);
        },
        _ => {},
    }
    let order = PendingPurchase::from_expense(session, &admin, &sale_id)
        .map_err(|error| format!("CSV_BLOCKED could not prepare the pending purchase: {error}"))?;
    if case.id == "TC_812" {
        let current = order.recent_order()?;
        let mut command: Value = serde_json::from_str(&bind_template(
            &case.payload,
            &[("idempotency_key", "erp-it-purchase-withdraw")],
        )?)?;
        command["expected_lock_version"] = current["version"].clone();
        let path = bind_template(&case.url, &[("purchase_order_id", &order.purchase_id)])?;
        let response =
            session.request(&case.method, &path, Some(&admin), Some(&command), case.expected_status)?;
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response, "data", &Value::Null)?;
        let after = order.recent_order()?;
        expect_field(&after, "status", &json!("DRAFT"))?;
        let task = data(
            session,
            &admin,
            "GET",
            &format!("/admin/work-items/{}", nonempty(&order.task, "id")?),
            None,
        )?;
        return expect_field(&task, "status", &json!("CLOSED"));
    }

    order
        .approve(&order.decision("erp-it-purchase-order-approve")?)
        .map_err(|error| format!("CSV_BLOCKED could not approve the fixture purchase: {error}"))?;
    let official = order.recent_order()?;
    expect_field(&official, "status", &json!("EFFECTIVE"))?;
    nonempty(&official, "current_revision_id")?;
    if matches!(case.id.as_str(), "TC_833" | "TC_849" | "TC_2660") {
        return expense_occurrence(case, &order, &official);
    }
    let vars = [
        ("purchase_order_id", order.purchase_id.as_str()),
        ("sales_order_id", sale_id.as_str()),
        ("idempotency_key", "erp-it-expense-purchase-email"),
        ("test_mail_address", "vendor@example.test"),
    ];
    let mail_history = format!("/admin/purchase-orders/{}/emails", order.purchase_id);
    let response = match case.id.as_str() {
        "TC_2661" => {
            let mut body: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
            body["expected_version"] = official["version"].clone();
            let path = bind_template(&case.url, &vars)?;
            session.request(&case.method, &path, Some(&admin), Some(&body), case.expected_status)?
        },
        _ => doc_request(session, case, &admin, &vars)?,
    };
    if case.id == "TC_2661" {
        expected_error(&response, "INVALID_REQUEST")?;
        if !nonempty(&response, "errorMessage")?.contains("配置") {
            return Err(format!("expected an email configuration error: {response}").into());
        }
        let history = data(session, &admin, "GET", &mail_history, None)?;
        if history != json!([]) {
            return Err(format!("unconfigured email attempt wrote mail history: {history}").into());
        }
        return Ok(());
    }
    expect_field(&response, "success", &json!(true))?;
    let result = &response["data"];
    match case.id.as_str() {
        "TC_794" => {
            expect_field(result, "total", &json!(1))?;
            let [row] = array(&result["items"], "filtered purchase orders")? else {
                return Err(format!("expected one purchase from the chosen sale: {result}").into());
            };
            expect_field(row, "id", &json!(order.purchase_id))?;
            expect_field(row, "sales_order_id", &json!(sale_id))?;
            expect_field(row, "status", &official["status"])?;
            expect_field(row, "current_revision_id", &official["current_revision_id"])
        },
        "TC_800" => {
            expect_field(result, "id", &json!(order.purchase_id))?;
            expect_field(result, "status", &json!("EFFECTIVE"))?;
            expect_field(result, "current_revision_id", &official["current_revision_id"])?;
            verify_expense_line(result)
        },
        "TC_829" => expect_field(&response, "data", &json!([])),
        "TC_842" => {
            nonempty(result, "state")?;
            nonempty(result, "payment_term_label")?;
            expect_field(result, "available_amount", &json!("106.00"))?;
            expect_money(result, "reserved_amount", "0.00")?;
            expect_money(result, "paid_amount", "0.00")?;
            expect_field(result, "requests", &json!([]))
        },
        _ => Err(format!("unrecognized purchase order scenario {}", case.id).into()),
    }
}

fn verify_expense_line(order: &Value) -> Result<()> {
    let [line] = array(&order["lines"], "purchase expense lines")? else {
        return Err(format!("expected one purchase expense line: {order}").into());
    };
    expect_field(line, "gross_amount", &json!("106.00"))?;
    expect_field(line, "line_type", &json!("LOGISTICS_FEE"))?;
    expect_field(&line["expense"], "description", &json!("第三方物流费"))
}

fn expense_occurrence(case: &Case, purchase: &PendingPurchase<'_>, official: &Value) -> Result<()> {
    let [line] = array(&official["lines"], "purchase expense lines")? else {
        return Err(format!("expected one purchase expense line: {official}").into());
    };
    if !line["expense_occurrence"].is_null() {
        return Err(format!("fixture expense already occurred: {line}").into());
    }
    let line_id = nonempty(&line["expense"], "expense_line_id")?;
    let vars = [("purchase_order_id", purchase.purchase_id.as_str()), ("expense_line_id", line_id.as_str())];
    let costs = format!(
        "/admin/cost-entries?source_document_id={}&cost_stage=actual&page=1&page_size=20",
        purchase.purchase_id
    );
    let before = data(purchase.session, purchase.admin, "GET", &costs, None)?;
    let response = pdf_case(case, purchase.session, purchase.admin, &vars)?;
    if case.id == "TC_849" {
        expected_error(&response, "INVALID_REQUEST")?;
        let after_order = purchase.recent_order()?;
        if !after_order["lines"][0]["expense_occurrence"].is_null() {
            return Err(format!("command without evidence confirmed the expense: {after_order}").into());
        }
        let after = data(purchase.session, purchase.admin, "GET", &costs, None)?;
        return expect_field(&after, "total", &before["total"]);
    }
    expect_field(&response, "success", &json!(true))?;
    let first = &response["data"];
    expect_field(first, "expense_line_id", &json!(line_id))?;
    expect_field(first, "replayed", &json!(false))?;
    let cost_id = nonempty(first, "cost_entry_id")?;
    let persisted = purchase.recent_order()?;
    let occurrence = &persisted["lines"][0]["expense_occurrence"];
    expect_field(occurrence, "occurred_on", &json!("2026-11-20"))?;
    expect_money(occurrence, "gross_amount", "106.00")?;
    nonempty(occurrence, "evidence_attachment_id")?;
    let detail =
        data(purchase.session, purchase.admin, "GET", &format!("/admin/cost-entries/{cost_id}"), None)?;
    expect_field(&detail, "id", &json!(cost_id))?;
    if case.id == "TC_2660" {
        let after_first = data(purchase.session, purchase.admin, "GET", &costs, None)?;
        let replay = pdf_case(case, purchase.session, purchase.admin, &vars)?;
        expect_field(&replay, "success", &json!(true))?;
        expect_field(&replay["data"], "cost_entry_id", &json!(cost_id))?;
        expect_field(&replay["data"], "replayed", &json!(true))?;
        expect_field(&purchase.recent_order()?["lines"][0], "expense_occurrence", occurrence)?;
        let after = data(purchase.session, purchase.admin, "GET", &costs, None)?;
        expect_field(&after, "total", &after_first["total"])?;
    }
    Ok(())
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_794", "success=true，返回指定销售单的可见采购记录，状态与当前采购版本一致"),
    ("TC_800", "success=true，data 对应采购单 ID，含状态、最新版本及明细"),
    (
        "TC_812",
        "success=true，以本人可撤回的待审采购单及当前锁版本执行，data=null，回查原审批已撤回。数值版本取对应测试数据的当前值",
    ),
    ("TC_829", "success=true，data 为采购单关联的邮件记录数组"),
    (
        "TC_831",
        "success=true，以可追加费用采购的已生效销售单、收款供应商及付款条件执行。data 返回已提交审批的费用采购单 ID，可回查费用行",
    ),
    (
        "TC_833",
        "success=true，以生效且该费用行尚未确认发生的采购单执行，data 返回确认结果，回查附加费用发生状态及凭证",
    ),
    ("TC_839", "success=true，data 返回关键词命中的可见销售来源分页"),
    ("TC_841", "success=true，以可创建费用采购的销售单执行，data 返回其销售来源信息"),
    ("TC_842", "success=true，data 返回该采购单的付款安排及当前办理上下文"),
    ("TC_849", "success=false，code=INVALID_REQUEST，费用行仍待确认，没有新增成本事实"),
    (
        "TC_2660",
        "同一采购费用行第一次确认发生并成功上传凭证后，用同一凭证及发生日期重试。data.cost_entry_id 与首次一致，replayed=true，无新增实际成本事实",
    ),
    (
        "TC_2661",
        "环境未配置采购邮件服务。success=false，code=INVALID_REQUEST，提示服务尚未配置，邮件历史无新增",
    ),
];
