use serde_json::{Value, json};

use crate::cases::file_asset::seed_upload;
use crate::cases::fulfillment::WarehouseShipment;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::expect_field;

use super::fixtures::{SALES_PATH, SalesFixture, UNIT_CODE};
use super::selection_flow::{rejection, single};
use super::{array, data_request, documented_case, documented_request, text};

const REPORT: &str = "/admin/actual-profit-loss";
const PERIOD: &str = "from=2026-11-01&to=2026-11-30&period_basis=sales_order_effective_date";
const DATE: u64 = 1_795_161_600;
const VOUCHER_NUMBER: &str = "IT-PROFIT-VOUCHER";

pub(super) fn history(case: &Case, session: &TestSession) -> Result<()> {
    if case.id == "TC_2073" {
        let admin = session.login_admin()?;
        let response = documented_request(session, case, &admin, &[])?;
        return rejection(&response, "INVALID_REQUEST", "分页参数无效");
    }
    let sales = SalesFixture::new(session)?;
    let sale = sales.create_effective("IT-PROFIT-HISTORY", 1)?;
    let id = text(&sale, "id")?;
    backdate(&sales, id)?;
    let response = documented_request(session, case, &sales.base.token, &[])?;
    let data = &response["data"];
    text(data, "scopeVersion")?;
    for (field, identity) in
        [("attributionUserOptions", &sales.base.account), ("attributionOrgOptions", &sales.base.org_id)]
    {
        let options = array(data, field)?;
        let option = options.iter().find(|item| item["value"] == *identity).ok_or_else(|| {
            format!(
                "historical directory did not include the sale's attribution {identity} in {field}: {data}"
            )
        })?;
        text(option, "label")?;
    }
    expect_field(data, "emptyReason", &Value::Null)
}

pub(super) fn report(case: &Case, session: &TestSession) -> Result<()> {
    let stock = WarehouseShipment::with_price_stock_and_tax(session, "1", "100.00", "1", "0")?;
    qualify_covered(&stock)?;
    let sales = &stock.sales;
    let id = &stock.sale_id;
    let base = &sales.base;
    backdate(sales, id)?;
    if case.id == "TC_381" {
        super::costs::report_adjustments(sales, id, true)?;
    }
    if case.id == "TC_2071" {
        let another = sales.create_effective("IT-PROFIT-UNCOVERED", 1)?;
        let another_id = text(&another, "id")?;
        backdate(sales, another_id)?;
        let both =
            base.request("GET", &format!("{REPORT}?{PERIOD}&coverage=all&page=1&page_size=20"), None)?;
        expect_field(&both["rows"], "total", &json!(2))?;
        let uncovered = array(&both["rows"], "items")?
            .iter()
            .find(|row| row["objectId"] == another_id)
            .ok_or("uncovered control sale is missing before filter")?;
        expect_field(uncovered, "coverageState", &json!("UNCOVERED"))?;
    }
    if case.id == "TC_2074" {
        let query = format!("{REPORT}?{PERIOD}&page=1&page_size=20");
        let snapshot = base.request("GET", &query, None)?;
        let stale = text(&snapshot, "scopeVersion")?;
        super::costs::report_adjustments(sales, id, false)?;
        let current = base.request("GET", &query, None)?;
        expect_field(single(&current["rows"], "items")?, "actualFulfillmentCostNet", &json!("10.00"))?;
        let response = documented_request(session, case, &base.token, &[("stale_scope_version", stale)])?;
        return rejection(&response, "DATA_SCOPE_CHANGED", "刷新");
    }
    if matches!(case.id.as_str(), "TC_3479" | "TC_3480") {
        voucher_sale(&stock)?;
    }
    let report_case = if case.id == "TC_3480" { documented_case("cost", "TC_3479")? } else { case.clone() };
    let query_vars = [("mixed_customer_id", base.customer_id.as_str())];
    let listed = documented_request(session, &report_case, &base.token, &query_vars)?;
    let report = &listed["data"];
    let rows = &report["rows"];
    expect_field(rows, "total", &json!(1))?;
    let row = single(rows, "items")?;
    expect_field(row, "objectId", &json!(id))?;
    expect_field(row, "coverageState", &json!("COVERED"))?;
    let (delivery, returned, profit) =
        if case.id == "TC_381" { ("10.00", "2.00", "22.00") } else { ("0.00", "0.00", "30.00") };
    for summary in [row, &report["totals"]] {
        expect_field(summary, "netSalesRevenue", &json!("100.00"))?;
        expect_field(summary, "actualProcurementCostNet", &json!("70.00"))?;
        expect_field(summary, "actualFulfillmentCostNet", &json!(delivery))?;
        expect_field(summary, "reductionsNet", &json!(returned))?;
        expect_field(summary, "actualProfitLossNet", &json!(profit))?;
    }
    if case.id == "TC_3480" {
        let version = text(report, "scopeVersion")?;
        let exported = documented_request(
            session,
            case,
            &base.token,
            &[query_vars[0], ("profit_scope_version", version)],
        )?;
        return validate_export(&exported["data"], text(row, "identityLabel")?);
    }
    Ok(())
}

pub(in crate::cases) fn backdate(sales: &SalesFixture<'_>, id: &str) -> Result<()> {
    sales.base.session.seed_commerce_history("sale_effective_date", id, Some(DATE))?;
    expect_field(&sales.order(id)?, "effective_at", &json!(DATE))
}

pub(in crate::cases) fn qualify_covered(stock: &WarehouseShipment<'_>) -> Result<()> {
    stock.allocate("1")?;
    let delivery = stock.deliveries()?;
    let shipment = text(single(&delivery, "items")?, "id")?;
    stock.prepare_packing_quantity(shipment, "1")?;
    stock.post(shipment)?;
    let sales = &stock.sales;
    let base = &sales.base;
    let id = &stock.sale_id;
    let eligibility = stock.get(&format!("/admin/customer-acceptances/eligible?sales_order_id={id}"))?;
    let line = single(&eligibility, "sales_lines")?;
    let fact = text(single(line, "fulfillment_facts")?, "fulfillment_line_id")?;
    let evidence =
        seed_upload(base.session, &base.token, "reporting-acceptance.pdf", "application/pdf", true)?;
    let order = sales.order(id)?;
    let posted = base.request("POST", "/admin/customer-acceptances/commit", Some(&json!({
        "sales_order_id":id, "expected_sales_order_version":order["version"], "accepted_at":1796000100_u64,
        "lines":[{"sales_order_line_id":stock.line_id, "accepted_quantity":"1",
            "allocations":[{"fulfillment_line_id":fact,"fulfillment_fact_type":"DELIVERY","allocated_quantity":"1"}]}],
        "idempotency_key":"it-reporting-complete-acceptance", "evidence_attachment_id":evidence["id"],
    })))?;
    if !posted.is_object() {
        return Err(format!("customer acceptance did not return a posted result: {posted}").into());
    }
    expect_field(&sales.order(id)?, "fulfillment_progress", &json!("COMPLETED"))?;
    // Warehouse dispatch already posts 12.00 of line-level supply cost; the additional 58.00 brings the fixture to 70.00.
    let evidence = base.upload_pdf("reporting-supplier-cost.pdf")?;
    let entry = base.request("POST", "/admin/cost-entries", Some(&json!({
        "cost_type":"product", "cost_stage":"actual", "cost_scope":"non_voucher_fulfillment",
        "gross_amount":"58.00", "net_amount":"58.00", "tax_amount":"0.00", "tax_inclusion":true,
        "input_tax_rate":"0.00", "occurred_at":DATE, "source_fact_type":"E2E_FINANCIAL_EXPENSE",
        "source_document_id":"IT-PROFIT-ACTUAL-SUPPLY", "source_line_id":"1", "source_version":"1",
        "evidence_attachment_id":evidence, "allocations":[
            {"sales_order_id":id,"sales_order_line_id":stock.line_id,"allocated_gross_amount":"58.00","allocated_net_amount":"58.00"}
        ],
    })))?;
    expect_field(single(&entry, "allocations")?, "allocated_net_amount", &json!("58.00"))
}

fn voucher_sale(stock: &WarehouseShipment<'_>) -> Result<()> {
    let sales = &stock.sales;
    let base = &sales.base;
    let category = base.request(
        "POST",
        "/admin/product-categories",
        Some(&json!({
            "name":"集成卡券范围","product_kind":"VOUCHER",
        })),
    )?;
    let brand = base.request("POST", "/admin/product-brands", Some(&json!({"name":"集成卡券报表品牌"})))?;
    let unit = base.request("GET", &format!("/admin/unit-of-measures?unit_code={UNIT_CODE}"), None)?;
    let units = unit["items"].as_array().or_else(|| unit.as_array()).ok_or("missing unit directory")?;
    let unit = units.iter().find(|row| row["unit_code"] == UNIT_CODE).ok_or("missing fixture unit")?;
    let voucher = base.request(
        "POST",
        "/admin/voucher-categories",
        Some(&json!({
            "voucher_no":"IT-PROFIT-VOUCHER-SKU","name":"集成测试报表卡券","description":"混合销售测试",
            "category_id":category["id"],"brand_id":brand["id"],"sku":{"base_unit_id":unit["id"]},
        })),
    )?;
    let (approver, token) = base.provision(
        "it-voucher-report-approver",
        &["approval_instance:read", "approval_instance:decide", "sales_order:detail", "work_item:list"],
    )?;
    base.publish_approval("voucher_sales_order", &approver)?;
    let mut draft = sales.editable_draft(1);
    draft["voucher_category_sku_id"] = voucher["sku_id"].clone();
    draft["voucher_expiry_at"] = json!(1_808_000_000_u64);
    draft["receivable_due_date"] = json!("2027-01-30");
    draft["no_contract_terms"]["tax_point"] = json!("0");
    draft["lines"] = json!([{
        "line_no":1,"line_type":"VOUCHER","sales_tax_rate":"0","item_name_snapshot":"集成测试卡券",
        "voucher":{"face_value":"200.00","card_count":1,"unit_price_gross":"200.00","face_value_total":"200.00",
            "transaction_amount":"200.00","gift_amount":"0.00","card_form":"ELECTRONIC"},
    }]);
    let pending = base.request("POST", SALES_PATH, Some(&json!({
        "order_no":VOUCHER_NUMBER,"business_type":"VOUCHER","customer_id":base.customer_id,"intent":"SUBMIT",
        "idempotency_key":"it-profit-voucher-sell","evidence_file_asset_ids":[sales.evidence_id],"draft":draft,
    })))?;
    expect_field(&pending, "commercial_status", &json!("PENDING_REVIEW"))?;
    let id = text(&pending, "id")?;
    base.drain_resource_grants()?;
    let queue = data_request(
        base.session,
        "GET",
        "/admin/work-items?scope=mine&work_item_type=DOCUMENT_APPROVAL&page=1&page_size=10",
        &token,
        None,
    )?;
    let task = single(&queue, "items")?;
    let decision = data_request(
        base.session,
        "POST",
        "/admin/approval-decisions",
        &token,
        Some(&json!({
            "work_item_id":task["id"], "expected_task_version":task["task_version"], "decision":"APPROVE","idempotency_key":"it-profit-approve-voucher",
        })),
    )?;
    expect_field(&decision, "instance_status", &json!("APPROVED"))?;
    let effective = sales.order(id)?;
    expect_field(&effective, "commercial_status", &json!("EFFECTIVE"))?;
    expect_field(&effective, "business_type", &json!("VOUCHER"))?;
    expect_field(&effective["revisions"][0], "gross_amount", &json!("200.00"))?;
    backdate(sales, id)
}

fn validate_export(data: &Value, label: &str) -> Result<()> {
    expect_field(data, "rowCount", &json!(1))?;
    let content = text(data, "csvContent")?;
    let mut records =
        csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(content.as_bytes());
    let rows = records.records().collect::<std::result::Result<Vec<_>, _>>()?;
    let header =
        rows.iter().position(|row| row.get(0) == Some("对象")).ok_or("income CSV headings are absent")?;
    let [line] = &rows[header + 1..] else {
        return Err("income CSV must include exactly one detail row".into());
    };
    for (index, value) in [(0, label), (4, "100.00"), (5, "70.00"), (8, "30.00")] {
        if line.get(index) != Some(value) {
            return Err(format!("income CSV column {index} did not match the covered row: {line:?}").into());
        }
    }
    if content.contains(VOUCHER_NUMBER) {
        return Err("non-voucher report included the voucher transaction".into());
    }
    Ok(())
}
