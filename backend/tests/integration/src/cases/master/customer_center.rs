use serde_json::{Value, json};

use super::catalog_assets::Multipart;
use super::{Admin, one, text};
use crate::cases::commerce::{
    contracts::archive_for_customer,
    fixtures::{PDF, SalesFixture},
};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::expect_field;

const PROFILES: &str = "/admin/customer-profiles";
const CONTROL_NAME: &str = "客户中心集成对照客户";
const CONTRACTS: &str = "/admin/contracts";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let mut sales = SalesFixture::new(session)?;
    let admin = Admin { session, token: sales.base.token.clone() };
    let target = sales.base.customer_id.clone();
    let control = admin.send(
        "POST",
        PROFILES,
        &json!({
            "idempotency_key": "it-center-control-customer", "legal_name": CONTROL_NAME,
            "effective_from": "2026-01-01", "change_reason": "预置其他客户的对照交易"
        }),
    )?;
    let control = text(&control, "customer_id")?;
    match case.id.as_str() {
        "TC_409" => related(case, &admin, &mut sales, &target, control),
        "TC_410" => receivable(case, &admin, &mut sales, &target, control),
        _ => Err(format!("unmapped customer center case {}", case.id).into()),
    }
}

fn related(
    case: &Case,
    admin: &Admin<'_>,
    sales: &mut SalesFixture<'_>,
    target: &str,
    control: &str,
) -> Result<()> {
    let own_contract = archive_for_customer(&sales.base)?;
    expect_field(&own_contract, "customer_id", &json!(target))?;
    let own_order = sales.create_effective("IT-CENTER-RELATED-TARGET", 2)?;
    sales.base.customer_id = control.to_owned();
    let other_contract = archive_control_contract(admin, control)?;
    let other_order = sales.create_effective("IT-CENTER-RELATED-CONTROL", 9)?;
    let response = admin.case(case, &[("customer_id", target)], &[])?;
    related_rows(&response["data"], &own_contract, &own_order)?;
    let other = admin.get(&format!("{PROFILES}/{control}/related-summary"))?;
    related_rows(&other, &other_contract, &other_order)
}

fn related_rows(summary: &Value, contract: &Value, order: &Value) -> Result<()> {
    expect_field(summary, "active_contract_count", &json!(1))?;
    expect_field(summary, "in_progress_sales_order_count", &json!(1))?;
    let Some([match_contract]) = summary["contracts"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected exactly one related contract in {summary}").into());
    };
    let Some([match_order]) = summary["sales_orders"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected exactly one related sales order in {summary}").into());
    };
    for field in ["id", "contract_no", "status"] {
        expect_field(match_contract, field, &contract[field])?;
    }
    for field in ["id", "order_no", "commercial_status", "close_status"] {
        expect_field(match_order, field, &order[field])?;
    }
    Ok(())
}

fn archive_control_contract(admin: &Admin<'_>, customer: &str) -> Result<Value> {
    let mut upload = Multipart::default();
    upload.file("file", "customer-center-control.pdf", "application/pdf", PDF);
    upload.text("command", &json!({"request_key": "it-center-control-contract"}).to_string());
    let path = "/admin/contracts/upload";
    let response = upload.send(admin, "POST", path)?;
    response.expect_status("POST", path, 200)?;
    let upload = response.json()?;
    let id = text(&upload["data"], "id")?;
    let fields = json!({
        "contract_no": "IT-CENTER-CONTROL-CONTRACT", "payment_terms": "货到 30 天",
        "customer_name": CONTROL_NAME, "company_name": "集成测试商务结算公司",
        "settlement_name": "集成测试商务结算公司", "invoice_type": "增值税专用发票",
        "tax_point": "13%", "signed_at": "2026-01-01", "valid_from": "2026-01-01", "valid_to": "长期"
    });
    admin.session.seed_contract_recognition(id, &fields)?;
    let imports = format!("/admin/contract-imports/{id}");
    let review = admin.get(&imports)?;
    expect_field(&review, "status", &json!("review"))?;
    let confirmed = admin.send(
        "POST",
        &format!("{imports}/confirm"),
        &json!({"version": review["version"], "fields": fields}),
    )?;
    expect_field(&confirmed, "status", &json!("succeeded"))?;
    let contract = admin.get(&format!("{CONTRACTS}/{}", text(&confirmed["result"], "id")?))?;
    expect_field(&contract, "customer_id", &json!(customer))?;
    Ok(contract)
}

fn receivable(
    case: &Case,
    admin: &Admin<'_>,
    sales: &mut SalesFixture<'_>,
    target: &str,
    control: &str,
) -> Result<()> {
    let first = sales.create_effective("IT-CENTER-RECEIVABLE-FIRST", 2)?;
    let second = sales.create_effective("IT-CENTER-RECEIVABLE-SECOND", 3)?;
    sales.base.customer_id = control.to_owned();
    let other = sales.create_effective("IT-CENTER-RECEIVABLE-OTHER", 9)?;
    check_receivable_fact(admin, &first, target, "40.00")?;
    check_receivable_fact(admin, &second, target, "60.00")?;
    check_receivable_fact(admin, &other, control, "180.00")?;
    let response = admin.case(case, &[("customer_id", target)], &[])?;
    receivable_amounts(&response["data"], "100.00")?;
    let other_summary = admin.get(&format!("{PROFILES}/{control}/receivable-summary"))?;
    receivable_amounts(&other_summary, "180.00")
}

fn check_receivable_fact(admin: &Admin<'_>, order: &Value, customer: &str, amount: &str) -> Result<()> {
    let sales_id = text(order, "id")?;
    let listing = admin.get(&format!("/admin/receivable-accounts?sales_order_id={sales_id}"))?;
    let item = one(&listing, 20)?;
    let account = admin.get(&format!("/admin/receivable-accounts/{}", text(item, "id")?))?;
    expect_field(&account, "customer_id", &json!(customer))?;
    expect_field(&account, "sales_order_id", &json!(sales_id))?;
    expect_field(&account, "open_total", &json!(amount))?;
    expect_field(&account, "open_invoiceable_total", &json!(amount))
}

fn receivable_amounts(summary: &Value, amount: &str) -> Result<()> {
    expect_field(summary, "receivable_balance", &json!(amount))?;
    expect_field(summary, "open_invoiceable_total", &json!(amount))?;
    if !matches!(summary["overdue_amount"].as_str(), Some("0" | "0.00")) {
        return Err(
            format!("expected the future-due receivables to have zero overdue amount: {summary}").into()
        );
    }
    expect_field(summary, "earliest_overdue_date", &Value::Null)
}
