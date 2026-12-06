use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::{Admin, expect_field, one, products, text};
use crate::cases::commerce::fixtures::{SALES_PATH, SalesFixture};
use crate::cases::file_asset;
use crate::cases::fulfillment::WarehouseShipment;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;

pub(in crate::cases) const NOVEMBER: &str = "from=2026-11-01&to=2026-11-30";
const PHYSICAL_NUMBER: &str = "IT-MIXED-QUALITY-PHYSICAL";
const VOUCHER_NUMBER: &str = "IT-MIXED-QUALITY-VOUCHER";
const OTHER_NUMBER: &str = "IT-MIXED-QUALITY-OTHER";
const OUTSIDE_NUMBER: &str = "IT-MIXED-QUALITY-OUTSIDE";
const REPORT: &str = "/admin/customer-quality/current";
const HISTORICAL_VOUCHER: &str = "read_mixed_voucher_history";

pub(in crate::cases) struct MixedQuality {
    pub token: String,
    pub customer_id: String,
    pub physical_order_id: String,
    pub voucher_receivable_id: String,
}

impl MixedQuality {
    pub fn create(session: &TestSession) -> Result<Self> {
        let sales = SalesFixture::new(session)?;
        let mut draft = sales.editable_draft(1);
        draft["no_contract_terms"]["tax_point"] = json!("0");
        for field in ["sales_tax_rate", "input_tax_rate", "tax_rate"] {
            draft["lines"][0][field] = json!("0");
        }
        draft["lines"][0]["goods"]["unit_price_gross"] = json!("100.00");
        draft["lines"][0]["goods"]["procurement_supply_price_gross"] = json!("70.00");
        let mut warehouse = WarehouseShipment::with_sale_draft(sales, PHYSICAL_NUMBER, &draft, "1")?;
        let token = warehouse.sales.base.token.clone();
        let admin = Admin { session, token: token.clone() };
        complete_physical_sale(&warehouse, &admin)?;
        let customer_id = warehouse.sales.base.customer_id.clone();
        let physical_order_id = warehouse.sale_id.clone();

        let voucher = create_voucher_sale(&warehouse.sales, &admin)?;
        let voucher_id = text(&voucher, "id")?;
        expect_field(&voucher, "customer_id", &json!(customer_id))?;
        let receivables = admin.get(&format!("/admin/receivable-accounts?sales_order_id={voucher_id}"))?;
        let account = one(&receivables, 20)?;
        let voucher_receivable_id = text(account, "id")?.to_owned();
        expect_field(account, "gross_total", &json!("200.00"))?;
        expect_field(account, "customer_id", &json!(customer_id))?;

        let mut outside_draft = draft.clone();
        outside_draft["lines"][0]["goods"]["unit_price_gross"] = json!("40.00");
        let outside = warehouse.sales.create_effective_with_draft(OUTSIDE_NUMBER, &outside_draft)?;
        expect_field(&outside, "customer_id", &json!(customer_id))?;
        let control = admin.send(
            "POST",
            "/admin/customer-profiles",
            &json!({
                "idempotency_key": "it-mixed-quality-other-customer", "legal_name": "经营规模对照客户",
                "effective_from": "2026-01-01", "change_reason": "经营质量查询对照"
            }),
        )?;
        warehouse.sales.base.customer_id = text(&control, "customer_id")?.to_owned();
        let other = warehouse.sales.create_effective_with_draft(OTHER_NUMBER, &outside_draft)?;
        expect_field(&other, "customer_id", &control["customer_id"])?;

        for id in [&physical_order_id, voucher_id, text(&other, "id")?] {
            session.change_master_history_fixture("backdate_mixed_quality_sale", id)?;
        }
        session.change_master_history_fixture("set_mixed_voucher_opening_pending", &voucher_receivable_id)?;
        let fixture = Self { token, customer_id, physical_order_id, voucher_receivable_id };
        fixture.verify_physical_cost(&admin)?;
        Ok(fixture)
    }

    fn verify_physical_cost(&self, admin: &Admin<'_>) -> Result<()> {
        let report = admin.get(&format!(
            "/admin/actual-profit-loss?{NOVEMBER}&period_basis=sales_order_effective_date&customer_id={}&coverage=all&dimension=sales_order&page=1&page_size=20",
            self.customer_id,
        ))?;
        let row = super::quality::single_row(&report)?;
        expect_field(row, "objectId", &json!(self.physical_order_id))?;
        expect_field(row, "netSalesRevenue", &json!("100.00"))?;
        expect_field(row, "actualProcurementCostNet", &json!("70.00"))?;
        expect_field(row, "actualFulfillmentCostNet", &json!("0.00"))?;
        expect_field(row, "actualProfitLossNet", &json!("30.00"))
    }
}

fn complete_physical_sale(warehouse: &WarehouseShipment<'_>, admin: &Admin<'_>) -> Result<()> {
    warehouse.allocate("1")?;
    let deliveries = warehouse.deliveries()?;
    let delivery = text(one(&deliveries, 10)?, "id")?;
    warehouse.prepare_packing_quantity(delivery, "1")?;
    warehouse.post(delivery)?;

    let order = warehouse.sales.order(&warehouse.sale_id)?;
    let eligible =
        admin.get(&format!("/admin/customer-acceptances/eligible?sales_order_id={}", warehouse.sale_id))?;
    let Some([line]) = eligible["sales_lines"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected one line available for acceptance, got {eligible}").into());
    };
    let Some([fact]) = line["fulfillment_facts"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected one posted fulfillment fact, got {line}").into());
    };
    let evidence = file_asset::seed_upload(
        admin.session,
        &admin.token,
        "mixed-quality-physical-acceptance.pdf",
        "application/pdf",
        true,
    )?;
    let accepted = admin.send(
        "POST",
        "/admin/customer-acceptances/commit",
        &json!({
            "sales_order_id": warehouse.sale_id, "expected_sales_order_version": order["version"],
            "accepted_at": SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
            "evidence_attachment_id": evidence["id"], "idempotency_key": "it-quality-accept-physical",
            "lines": [{"sales_order_line_id": warehouse.line_id, "accepted_quantity": "1",
                "allocations": [{"fulfillment_line_id": fact["fulfillment_line_id"],
                    "fulfillment_fact_type": "DELIVERY", "allocated_quantity": "1"}]}],
        }),
    )?;
    expect_field(&accepted["acceptance"], "status", &json!("POSTED"))?;
    expect_field(&warehouse.sales.order(&warehouse.sale_id)?, "fulfillment_progress", &json!("COMPLETED"))
}

fn create_voucher_sale(sales: &SalesFixture<'_>, admin: &Admin<'_>) -> Result<Value> {
    let inputs = products::Inputs::create(admin, "VOUCHER")?;
    let category = inputs.voucher(admin)?;
    let approver = sales.configure_approval()?;
    let profile = admin.session.request("GET", "/account/profile", Some(approver), None, 200)?;
    sales.base.publish_approval("voucher_sales_order", text(&profile["data"], "userid")?)?;
    let mut draft = sales.editable_draft(1);
    draft["no_contract_terms"]["tax_point"] = json!("0");
    draft["voucher_category_sku_id"] = category["sku_id"].clone();
    draft["voucher_expiry_at"] = json!(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() + 90 * 86400);
    draft["receivable_due_date"] = json!("2027-01-31");
    draft["lines"] = json!([{
        "line_no": 1, "line_type": "VOUCHER", "sales_tax_rate": "0",
        "item_name_snapshot": "经营质量集成测试卡券", "unit_snapshot": "张",
        "voucher": {"face_value": "100.00", "card_count": 2, "unit_price_gross": "100.00",
            "face_value_total": "200.00", "transaction_amount": "200.00", "gift_amount": "0.00",
            "gift_rate": "0", "card_form": "ELECTRONIC"}
    }]);
    let original = admin.send(
        "POST",
        SALES_PATH,
        &json!({
            "order_no": VOUCHER_NUMBER, "business_type": "VOUCHER", "customer_id": sales.base.customer_id,
            "idempotency_key": "it-mixed-quality-voucher-draft", "intent": "SAVE_DRAFT",
            "evidence_file_asset_ids": [sales.evidence_id], "draft": draft,
        }),
    )?;
    let id = text(&original, "id")?;
    admin.send(
        "POST",
        &format!("{SALES_PATH}/{id}/submit"),
        &json!({
            "version": original["version"], "idempotency_key": "it-mixed-quality-voucher-submit",
            "draft": draft, "customer_id": sales.base.customer_id,
        }),
    )?;
    sales.approve_submitted(id)
}

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = MixedQuality::create(session)?;
    let admin = Admin { session, token: fixture.token };
    let before = session.read_master_history_fixture(HISTORICAL_VOUCHER, &fixture.voucher_receivable_id)?;
    expect_field(&before, "review_status", &json!("opening_pending"))?;
    let customer = fixture.customer_id.as_str();
    let vars = [("mixed_customer_id", customer)];
    if case.id == "TC_3481" {
        let response = admin.case(case, &vars, &[])?;
        verify_metrics(&response["data"], customer)?;
    } else {
        let path = format!("{REPORT}?{NOVEMBER}&customer_id={customer}&page=1&page_size=20");
        let first = admin.get(&path)?;
        let row = verify_metrics(&first, customer)?;
        let scope = text(&first, "scopeVersion")?;
        let response =
            admin.case(case, &[("mixed_customer_id", customer), ("quality_scope_version", scope)], &[])?;
        let data = &response["data"];
        super::quality::verify_quality_csv(data, row, &first["totals"], scope, false)?;
        let csv = text(data, "csvContent")?;
        let mut reader =
            csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(csv.as_bytes());
        let records = reader.records().collect::<std::result::Result<Vec<_>, _>>()?;
        let customer = text(row, "customerName")?;
        let position = records
            .iter()
            .position(|record| record.get(0) == Some("客户"))
            .ok_or("mixed customer report omitted its detail header")?;
        let detail = &records[position + 1..];
        if detail.len() != 1 || detail[0].get(0) != Some(customer) {
            return Err(format!(
                "mixed report export did not contain the single selected customer: {detail:?}"
            )
            .into());
        }
    }
    let after = session.read_master_history_fixture(HISTORICAL_VOUCHER, &fixture.voucher_receivable_id)?;
    expect_field(&after, "review_status", &before["review_status"])?;
    expect_field(&after, "review_task_count", &before["review_task_count"])
}

fn verify_metrics<'a>(data: &'a Value, customer: &str) -> Result<&'a Value> {
    let row = super::quality::single_row(data)?;
    expect_field(row, "customerId", &json!(customer))?;
    for summary in [row, &data["totals"]] {
        expect_field(summary, "orderCount", &json!(2))?;
        expect_field(summary, "grossTotal", &json!("300.00"))?;
    }
    Ok(row)
}
