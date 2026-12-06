use serde_json::{Value, json};

use crate::cases::commerce::fixtures::SalesFixture;
use crate::cases::supplier::purchase_offering;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::purchase_fixtures::{PendingPurchase, purchase_approver};
use super::{
    array, builtin_company, data, doc_request, expected_error, nonempty, scenario, with_finance_write_fault,
};

const SOURCING: &str = "/admin/purchase-orders/from-sourcing";
const SALES_NUMBER: &str = "ERP-IT-PHYSICAL-PURCHASE-SALE";
const OPERATION: &str = "erp-it-physical-purchase-create";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, contract)| scenario("purchase_order", id, contract, physical_purchase))
        .collect()
}

pub(in crate::cases) struct PhysicalSourcing<'a> {
    session: &'a TestSession,
    admin: &'a str,
    pub sales_id: String,
    pub supplier_id: String,
    pub warehouse_id: String,
    pub task: Value,
    pub basis: Value,
    pub sale_line_id: String,
    expected_delivery_date: String,
}

impl<'a> PhysicalSourcing<'a> {
    pub fn for_sale(sales: &'a SalesFixture<'a>, sale: &Value) -> Result<Self> {
        Self::with_freight_terms(sales, sale, false)
    }

    fn with_freight_terms(sales: &'a SalesFixture<'a>, sale: &Value, freight_extra: bool) -> Result<Self> {
        let session = sales.base.session;
        let admin = sales.base.token.as_str();
        let sales_id = nonempty(sale, "id")?;
        let sku_id = nonempty(&sales.sku, "id")?;
        let supplier = purchase_offering(session, admin, &sales.base.account, &sku_id, "106.00", "0.06")?;
        let supplier_id = nonempty(&supplier, "supplier_id")?;
        if freight_extra {
            let template = data(
                session,
                admin,
                "POST",
                &format!("/admin/suppliers/{supplier_id}/delivery-templates"),
                Some(&json!({
                    "name":"集成测试集采运费另计","is_default":true,"dropship":{"default_term":"FREIGHT_INCLUDED"},
                    "bulk":{"default_term":"FREIGHT_EXTRA"},
                })),
            )?;
            let applied = data(
                session,
                admin,
                "POST",
                "/admin/supplier-offerings/delivery-template",
                Some(&json!({
                    "offering_ids":[supplier["offering"]["offering_id"]],"template_id":template["id"],
                })),
            )?;
            expect_field(&applied, "updated_count", &json!(1))?;
        }
        let warehouse = data(
            session,
            admin,
            "POST",
            "/admin/warehouses",
            Some(&json!({
                "warehouse_code":"ERP-IT-PURCHASE", "name":"采购集成入库仓", "region_code":"440106",
                "address":"采购测试仓库街道1号", "contact":"测试经办人", "effective_from":"2026-01-01",
                "change_reason":"采购集成测试仓库夹具","inbound_handler_user_id":sales.base.account,
                "outbound_handler_user_id":sales.base.account,
            })),
        )?;
        let warehouse_id = nonempty(&warehouse, "id")?;
        sales.base.drain_resource_grants()?;
        let queue = data(
            session,
            admin,
            "GET",
            &format!(
                "/admin/work-items?scope=mine&work_item_type=PROCUREMENT_ORDER_CREATION&sales_order_ids={sales_id}&page_size=20"
            ),
            None,
        )?;
        let tasks = array(&queue["items"], "sales procurement tasks")?;
        let task = tasks
            .iter()
            .find(|task| task["business_object_id"] == sales_id)
            .ok_or_else(|| format!("missing open procurement assignment task for {sales_id}: {queue}"))?
            .clone();
        let task_id = nonempty(&task, "id")?;
        let bases = data(
            session,
            admin,
            "GET",
            &format!("/admin/purchase-creation-bases?sales_order_id={sales_id}&work_item_id={task_id}"),
            None,
        )?;
        let basis = array(&bases, "available purchase creation bases")?
            .iter()
            .find(|basis| {
                basis["supplier_id"] == supplier_id
                    && basis["price_basis"] == "BULK"
                    && basis["fulfillment_responsibility"] == "WAREHOUSE"
            })
            .ok_or_else(|| format!("missing bulk warehouse basis for {supplier_id}: {bases}"))?
            .clone();
        let [line] = array(&basis["lines"], "purchase creation basis lines")? else {
            return Err(format!("expected one eligible source line: {basis}").into());
        };
        let sale_line_id = nonempty(line, "sales_order_line_id")?;
        let expected_delivery_date = nonempty(line, "expected_delivery_date")?;
        Ok(Self {
            session,
            admin,
            sales_id,
            supplier_id,
            warehouse_id,
            task,
            basis,
            sale_line_id,
            expected_delivery_date,
        })
    }

    pub fn source(&self, key: &str) -> Result<Value> {
        self.source_with_quantity(key, 1)
    }

    fn source_with_quantity(&self, key: &str, quantity: u64) -> Result<Value> {
        data(
            self.session,
            self.admin,
            "POST",
            SOURCING,
            Some(&json!({
                "work_item_id": nonempty(&self.task, "id")?, "sales_order_id":self.sales_id, "idempotency_key":key,
                "lines":[{"sales_order_line_id":self.sale_line_id,"source_type":"PURCHASE",
                    "target_warehouse_id":self.warehouse_id,"basis_id":nonempty(&self.basis,"basis_id")?,
                "quantity":quantity.to_string(), "expected_delivery_date":self.expected_delivery_date}]
            })),
        )
    }

    pub fn pending(&self, key: &str) -> Result<PendingPurchase<'a>> {
        self.pending_with_quantity(key, 1)
    }

    pub fn pending_with_quantity(&self, key: &str, quantity: u64) -> Result<PendingPurchase<'a>> {
        let approver = purchase_approver(self.session, self.admin)?;
        let response = self.source_with_quantity(key, quantity)?;
        let [order] = array(&response["orders"], "physical purchase results")? else {
            return Err(format!("expected a unique purchase from the chosen source: {response}").into());
        };
        expect_field(&response, "stock_reservations", &json!([]))?;
        PendingPurchase::from_order(
            self.session,
            self.admin,
            approver,
            nonempty(order, "purchase_order_id")?,
            self.supplier_id.clone(),
        )
    }
}

fn physical_purchase(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)
        .map_err(|error| format!("CSV_BLOCKED could not prepare the sales fixture: {error}"))?;
    let quantity = match case.id.as_str() {
        "TC_3452" | "TC_3453" => 5,
        "TC_2654" | "TC_2655" => 2,
        _ => 1,
    };
    let sale = sales
        .create_effective(SALES_NUMBER, quantity)
        .map_err(|error| format!("CSV_BLOCKED could not approve the sales fixture: {error}"))?;
    let fixture = PhysicalSourcing::with_freight_terms(&sales, &sale, case.id == "TC_835")
        .map_err(|error| format!("CSV_BLOCKED could not prepare physical purchase sourcing: {error}"))?;
    if case.id == "TC_835" {
        return waive_freight(case, &fixture);
    }
    if matches!(case.id.as_str(), "TC_3452" | "TC_3453") {
        return mixed_sourcing(case, &sales, &fixture);
    }
    if case.id == "TC_2655" {
        return split_purchase(case, &sales, &fixture);
    }
    let admin = fixture.admin;
    let task = nonempty(&fixture.task, "id")?;
    let basis = nonempty(&fixture.basis, "basis_id")?;
    let term = nonempty(&fixture.basis, "payment_term_code")?;
    let vars = [
        ("sourcing_work_item_id", task.as_str()),
        ("sales_order_id", fixture.sales_id.as_str()),
        ("basis_id", basis.as_str()),
        ("payment_term_code", term.as_str()),
        ("sales_order_line_id", fixture.sale_line_id.as_str()),
        ("warehouse_id", fixture.warehouse_id.as_str()),
        ("idempotency_key", OPERATION),
    ];
    if case.id == "TC_814" {
        let response = doc_request(session, case, admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        let matches = array(&response["data"], "purchase bases for open task")?;
        let expected = matches
            .iter()
            .find(|row| row["basis_id"] == basis)
            .ok_or_else(|| format!("eligible purchase choice is absent: {matches:?}"))?;
        expect_field(expected, "sales_order_id", &json!(fixture.sales_id))?;
        expect_field(expected, "work_item_id", &json!(task))?;
        return expect_field(&expected["lines"][0], "sales_order_line_id", &json!(fixture.sale_line_id));
    }

    if case.id == "TC_803" {
        let purchase = fixture.pending(OPERATION)?;
        let result = doc_request(session, case, admin, &[("purchase_order_id", &purchase.purchase_id)])?;
        expect_field(&result, "success", &json!(true))?;
        let view = &result["data"];
        expect_field(&view["lines"][0], "sales_order_line_id", &json!(fixture.sale_line_id))?;
        expect_field(&view["lines"][0], "requires_addresses", &json!(false))?;
        expect_field(&view["lines"][0], "addresses", &json!([]))?;
        return Ok(());
    }

    let approver = purchase_approver(session, admin)?;
    let path =
        if matches!(case.id.as_str(), "TC_798" | "TC_2656") { SOURCING } else { "/admin/purchase-orders" };
    let mut initial = Value::Null;
    if matches!(case.id.as_str(), "TC_2653" | "TC_2654" | "TC_2656") {
        initial = if path == SOURCING {
            fixture.source(OPERATION)?
        } else {
            data(
                session,
                admin,
                "POST",
                path,
                Some(&json!({
                    "work_item_id":task,"basis_id":basis,"purchase_type":"PHYSICAL","payment_term_code":term,
                "lines":[{"sales_order_line_id":fixture.sale_line_id,"quantity":"1","expected_delivery_date":fixture.expected_delivery_date}],
                    "target_warehouse_id":fixture.warehouse_id,"idempotency_key":OPERATION,
                })),
            )?
        };
    }
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    for line in payload["lines"].as_array_mut().ok_or("purchase case requires lines")? {
        line["expected_delivery_date"] = json!(fixture.expected_delivery_date);
    }
    let response = session.request(&case.method, path, Some(admin), Some(&payload), case.expected_status)?;
    let result = if case.id == "TC_2654" {
        expected_error(&response, "CONFLICT")?;
        &initial
    } else {
        expect_field(&response, "success", &json!(true))?;
        &response["data"]
    };
    let actual_order = if path == SOURCING {
        let [order] = array(&result["orders"], "purchase orders created by sourcing")? else {
            return Err(format!("expected exactly one order from sourcing: {result}").into());
        };
        expect_field(result, "stock_reservations", &json!([]))?;
        order
    } else {
        result
    };
    let id = nonempty(actual_order, "purchase_order_id")?;
    nonempty(actual_order, "purchase_no")?;
    if !initial.is_null() && case.id != "TC_2654" {
        let original = if path == SOURCING { &initial["orders"][0] } else { &initial };
        expect_field(actual_order, "purchase_order_id", &original["purchase_order_id"])?;
        if case.id == "TC_2656" {
            expect_field(result, "replayed", &json!(true))?;
        }
    }
    let pending = PendingPurchase::from_order(session, admin, approver, id, fixture.supplier_id.clone())?;
    let purchase = pending.recent_order()?;
    let [line] = array(&purchase["lines"], "submitted physical purchase lines")? else {
        return Err(format!("expected one line in physical purchase: {purchase}").into());
    };
    expect_field(line, "sales_order_line_id", &json!(fixture.sale_line_id))?;
    expect_field(line, "quantity", &json!("1"))?;
    let page = data(
        session,
        admin,
        "GET",
        &format!("/admin/purchase-orders?sales_order_id={}", fixture.sales_id),
        None,
    )?;
    expect_field(&page, "total", &json!(1))
}

fn split_purchase(case: &Case, sales: &SalesFixture<'_>, fixture: &PhysicalSourcing<'_>) -> Result<()> {
    let (session, admin) = (fixture.session, fixture.admin);
    let payer = builtin_company(session, admin)?;
    let supplier = data(
        session,
        admin,
        "POST",
        "/admin/supplier-profiles",
        Some(&json!({
            "idempotency_key":"erp-it-second-bulk-supplier","party_no":"IT-SECOND-BULK-PARTY",
            "supplier_no":"IT-SECOND-BULK-SUPPLIER","legal_name":"第二集采供应商","settlement_mode":"monthly",
            "reconciliation_cycle":"monthly","payment_term_snapshot":"PERIOD_MONTH_15","invoice_type":"vat_special",
            "invoice_tax_rate":"0.06","signing_entity_party_id":payer,"payment_entity_party_id":payer,
            "maintainer_user_id":sales.base.account,"capability_codes":["physical"],
            "capability_owners":[{"capability_code":"physical","owner_user_id":sales.base.account}],
            "qualifications":[],"effective_from":"2026-01-01","change_reason":"集成双供应商夹具",
        })),
    )?;
    let second = nonempty(&supplier, "supplier_id")?;
    data(
        session,
        admin,
        "POST",
        "/admin/supplier-offerings",
        Some(&json!({
            "sku_id":sales.sku["id"],"supplier_id":second,"supplier_sku_code":"IT-SECOND-BULK","source_type":"MANUAL",
            "terms":{"dropship_supply_price_gross":"107.00","bulk_supply_price_gross":"107.00","input_tax_rate":"0.06",
                "bulk_minimum_order_quantity":"1","valid_from":"2026-01-01"},
            "availability_status":"AVAILABLE","available_quantity":"1","change_reason":"集成双来源夹具",
            "idempotency_key":"erp-it-second-bulk-offering",
        })),
    )?;
    let work = nonempty(&fixture.task, "id")?;
    let bases = data(
        session,
        admin,
        "GET",
        &format!("/admin/purchase-creation-bases?sales_order_id={}&work_item_id={work}", fixture.sales_id),
        None,
    )?;
    let second_basis = array(&bases, "choices from both active suppliers")?
        .iter()
        .find(|row| {
            row["supplier_id"] == second
                && row["fulfillment_responsibility"] == "WAREHOUSE"
                && row["price_basis"] == "BULK"
        })
        .ok_or_else(|| {
            format!("CSV_BLOCKED second independently supplied warehouse basis missing: {bases}")
        })?;
    let basis = nonempty(&fixture.basis, "basis_id")?;
    let other = nonempty(second_basis, "basis_id")?;
    let vars = [
        ("sourcing_work_item_id", work.as_str()),
        ("sales_order_id", fixture.sales_id.as_str()),
        ("sales_order_line_id", fixture.sale_line_id.as_str()),
        ("basis_id", basis.as_str()),
        ("second_basis_id", other.as_str()),
        ("warehouse_id", fixture.warehouse_id.as_str()),
        ("idempotency_key", OPERATION),
    ];
    let approver = purchase_approver(session, admin)?;
    let mut body: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    for command in body["lines"].as_array_mut().ok_or("split sourcing case needs lines")? {
        command["expected_delivery_date"] = json!(fixture.expected_delivery_date);
    }
    let response =
        session.request(&case.method, &case.url, Some(admin), Some(&body), case.expected_status)?;
    expect_field(&response, "success", &json!(true))?;
    let result = &response["data"];
    expect_field(result, "stock_reservations", &json!([]))?;
    expect_field(result, "work_item_status", &json!("COMPLETED"))?;
    let orders = array(&result["orders"], "split sourcing response")?;
    if orders.len() != 2 {
        return Err(format!("expected two separately approved purchases: {result}").into());
    }
    let mut seen = Vec::new();
    for placed in orders {
        let id = nonempty(placed, "purchase_order_id")?;
        let detail = data(session, admin, "GET", &format!("/admin/purchase-orders/{id}"), None)?;
        let supplier = nonempty(&detail, "supplier_id")?;
        let seeded = PendingPurchase::from_order(session, admin, approver.clone(), id, supplier.clone())?;
        expect_field(&seeded.task, "status", &json!("OPEN"))?;
        expect_field(&detail["lines"][0], "sales_order_line_id", &json!(fixture.sale_line_id))?;
        expect_field(&detail["lines"][0], "quantity", &json!("1"))?;
        expect_field(
            &detail["totals"],
            "gross",
            &json!(if supplier == second { "107.00" } else { "106.00" }),
        )?;
        seen.push(supplier);
    }
    if !seen.contains(&second) || !seen.contains(&fixture.supplier_id) {
        return Err(format!("expected one purchase for each source supplier, got {seen:?}").into());
    }
    let line = &sales.order(&fixture.sales_id)?["purchase_coverage"]["lines"][0];
    expect_field(line, "sales_order_line_id", &json!(fixture.sale_line_id))?;
    expect_field(line, "covered_quantity", &json!("2"))?;
    expect_field(line, "remaining_quantity", &json!("0"))
}

fn mixed_sourcing(case: &Case, sales: &SalesFixture<'_>, fixture: &PhysicalSourcing<'_>) -> Result<()> {
    let (session, admin) = (fixture.session, fixture.admin);
    let stock = session.seed_stock(&fixture.warehouse_id, &nonempty(&sales.sku, "id")?, "3")?;
    let stock_path = format!("/admin/stock-balances/{}", stock.balance_id);
    let original = data(session, admin, "GET", &stock_path, None)?;
    expect_field(&original["balance"], "available_quantity", &json!("3"))?;
    expect_field(&original["balance"], "reserved_quantity", &json!("0"))?;
    expect_field(&sales.order(&fixture.sales_id)?["purchase_coverage"], "remaining_quantity", &json!("5"))?;
    let deliveries = format!("/admin/deliveries?sales_order_id={}&page=1&page_size=10", fixture.sales_id);
    expect_field(&data(session, admin, "GET", &deliveries, None)?, "total", &json!(0))?;
    let work = nonempty(&fixture.task, "id")?;
    let bases = data(
        session,
        admin,
        "GET",
        &format!("/admin/purchase-creation-bases?sales_order_id={}&work_item_id={work}", fixture.sales_id),
        None,
    )?;
    let stock_basis = array(&bases, "mixed-sourcing eligible bases")?
        .iter()
        .find(|basis| {
            basis["source_type"] == "EXISTING_STOCK" && basis["stock_balance_id"] == stock.balance_id
        })
        .ok_or_else(|| format!("CSV_BLOCKED intended three-unit stock basis was not offered: {bases}"))?;
    let purchase_basis = array(&bases, "mixed-sourcing eligible bases")?
        .iter()
        .find(|basis| basis["basis_id"] == fixture.basis["basis_id"])
        .ok_or_else(|| format!("CSV_BLOCKED original bulk basis changed after loading stock: {bases}"))?;
    let approver = purchase_approver(session, admin)?;
    let vars = [
        ("sourcing_work_item_id", work.as_str()),
        ("sales_order_id", fixture.sales_id.as_str()),
        ("sales_order_line_id", fixture.sale_line_id.as_str()),
        ("stock_basis_id", stock_basis["basis_id"].as_str().ok_or("stock basis lacks ID")?),
        ("purchase_basis_id", purchase_basis["basis_id"].as_str().ok_or("purchase basis lacks ID")?),
        ("expected_delivery_date", fixture.expected_delivery_date.as_str()),
        ("warehouse_id", fixture.warehouse_id.as_str()),
        ("idempotency_key", OPERATION),
    ];
    let command: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    if case.id == "TC_3453" {
        let sku = nonempty(&sales.sku, "id")?;
        let stock_records = [
            format!("/admin/stock-reservations?sku_id={sku}"),
            format!("/admin/stock-movements?sku_id={sku}"),
            deliveries.clone(),
            format!("/admin/purchase-orders?sales_order_id={}", fixture.sales_id),
            "/admin/approval-instances?view=started&document_type=purchase_order&limit=20".to_owned(),
        ];
        let before: Vec<_> = stock_records
            .iter()
            .map(|path| data(session, admin, "GET", path, None))
            .collect::<Result<_>>()?;
        let rejected = with_finance_write_fault(session, "purchase_orders", || {
            session.request(&case.method, SOURCING, Some(admin), Some(&command), case.expected_status)
        })?;
        expected_error(&rejected, "INTERNAL_ERROR")?;
        let balance = data(session, admin, "GET", &stock_path, None)?;
        expect_field(&balance, "balance", &original["balance"])?;
        for (path, previous) in stock_records.iter().zip(&before) {
            let current = data(session, admin, "GET", path, None)?;
            expect_field(&current, "total", &previous["total"])?;
            expect_field(&current, "items", &previous["items"])?;
        }
        let task = data(session, admin, "GET", &format!("/admin/work-items/{work}"), None)?;
        expect_field(&task, "status", &json!("OPEN"))?;
        expect_field(
            &sales.order(&fixture.sales_id)?["purchase_coverage"],
            "remaining_quantity",
            &json!("5"),
        )?;
    }
    let response = session.request(&case.method, SOURCING, Some(admin), Some(&command), 200)?;
    expect_field(&response, "success", &json!(true))?;
    let result = &response["data"];
    expect_field(result, "work_item_status", &json!("COMPLETED"))?;
    let [reservation] = array(&result["stock_reservations"], "mixed supply stock reservation")? else {
        return Err(format!("expected one reservation: {result}").into());
    };
    expect_field(reservation, "quantity", &json!("3"))?;
    expect_field(reservation, "sales_order_line_id", &json!(fixture.sale_line_id))?;
    let reserve = nonempty(reservation, "stock_reservation_id")?;
    let [order] = array(&result["orders"], "mixed supply purchase order")? else {
        return Err(format!("expected one purchase order: {result}").into());
    };
    let purchase = PendingPurchase::from_order(
        session,
        admin,
        approver,
        nonempty(order, "purchase_order_id")?,
        fixture.supplier_id.clone(),
    )?;
    let after = purchase.recent_order()?;
    expect_field(&after["lines"][0], "quantity", &json!("2"))?;
    expect_field(&after["lines"][0], "sales_order_line_id", &json!(fixture.sale_line_id))?;
    expect_field(&purchase.task, "status", &json!("OPEN"))?;
    let sale = sales.order(&fixture.sales_id)?;
    expect_field(&sale["purchase_coverage"], "covered_quantity", &json!("5"))?;
    expect_field(&sale["purchase_coverage"], "remaining_quantity", &json!("0"))?;
    let line = &sale["purchase_coverage"]["lines"][0];
    expect_field(line, "sales_order_line_id", &json!(fixture.sale_line_id))?;
    expect_field(line, "covered_quantity", &json!("5"))?;
    expect_field(line, "remaining_quantity", &json!("0"))?;
    let tasks = data(session, admin, "GET", &format!("/admin/work-items/{work}"), None)?;
    expect_field(&tasks, "status", &json!("COMPLETED"))?;
    let draft_list = data(session, admin, "GET", &deliveries, None)?;
    let [draft] = array(&draft_list["items"], "mixed supply warehouse draft")? else {
        return Err(format!("expected one warehouse draft only: {draft_list}").into());
    };
    expect_field(draft, "status", &json!("DRAFT"))?;
    let draft_id = nonempty(draft, "id")?;
    let draft_path = format!("/admin/deliveries/{draft_id}");
    let draft_detail = data(session, admin, "GET", &draft_path, None)?;
    expect_field(&draft_detail["lines"][0], "quantity", &json!("3"))?;
    expect_field(&draft_detail["lines"][0], "stock_reservation_id", &json!(reserve))?;
    let balance = data(session, admin, "GET", &stock_path, None)?;
    expect_field(&balance["balance"], "available_quantity", &json!("0"))?;
    expect_field(&balance["balance"], "reserved_quantity", &json!("3"))?;
    let replay = session.request(&case.method, SOURCING, Some(admin), Some(&command), 200)?;
    expect_field(&replay, "success", &json!(true))?;
    let replay = &replay["data"];
    expect_field(replay, "reference", &result["reference"])?;
    expect_field(replay, "replayed", &json!(true))?;
    expect_field(replay, "stock_reservations", &result["stock_reservations"])?;
    let [replayed_order] = array(&replay["orders"], "replayed mixed supply purchase orders")? else {
        return Err(format!("expected one replayed purchase: {replay}").into());
    };
    expect_field(replayed_order, "purchase_order_id", &json!(purchase.purchase_id))?;
    expect_field(replayed_order, "replayed", &json!(true))?;
    expect_field(&data(session, admin, "GET", &stock_path, None)?, "balance", &balance["balance"])?;
    expect_field(&data(session, admin, "GET", &deliveries, None)?, "items", &draft_list["items"])?;
    let purchases = data(
        session,
        admin,
        "GET",
        &format!("/admin/purchase-orders?sales_order_id={}", fixture.sales_id),
        None,
    )?;
    expect_field(&purchases, "total", &json!(1))?;
    expect_field(&purchase.recent_task()?, "id", &purchase.task["id"])
}

fn waive_freight(case: &Case, fixture: &PhysicalSourcing<'_>) -> Result<()> {
    let purchase = fixture.pending("it-purchase-freight-waiver")?;
    purchase.approve(&purchase.decision("it-approve-purchase-freight-waiver")?)?;
    let initial = purchase.recent_order()?;
    let line = &initial["delivery"]["lines"][0];
    expect_field(line, "sales_order_line_id", &json!(fixture.sale_line_id))?;
    expect_field(line, "freight_extra", &json!(true))?;
    expect_field(line, "freight_pending", &json!(true))?;
    let response = doc_request(
        fixture.session,
        case,
        fixture.admin,
        &[("purchase_order_id", &purchase.purchase_id), ("sales_order_line_id", &fixture.sale_line_id)],
    )?;
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response["data"], "purchase_order_id", &json!(purchase.purchase_id))?;
    expect_field(&response["data"], "sales_order_line_id", &json!(fixture.sale_line_id))?;
    let after = purchase.recent_order()?;
    let updated = &after["delivery"]["lines"][0];
    expect_field(updated, "freight_pending", &json!(false))?;
    expect_field(&updated["waiver"], "reason", &json!("合同约定免运费"))?;
    expect_field(&updated["waiver"], "sales_order_line_id", &json!(fixture.sale_line_id))?;
    expect_field(&purchase.recent_order()?, "delivery", &after["delivery"])
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_835", "success=true，以符合豁免条件的采购销售关联行执行，data 返回豁免结果，重复查询可见记录"),
    (
        "TC_2655",
        "以同一销售行至少 2 的剩余量、不同供应商的两个各可分配 1 的有效依据执行。返回两张已送审的采购单，各准确关联原依据，销售行剩余可分配量减少 2",
    ),
    (
        "TC_3452",
        "开放任务仅有一条待供 5 件的实物行，库存可用 3、预占 0，仓发草稿为空。另有可供 2 件的有效集采入仓依据、可配送目标仓、合规交期和已发布人工采购审批。success=true，data.stock_reservations 恰一条 3 件，orders 恰含一张采购单。回查库存可用 0、预占 3，仓发草稿 3 件，采购仅 2 件且只进入一次审批，销售行覆盖 5、缺口 0，供给任务完成。原样重试返回相同两项身份，无额外预占、仓发草稿或采购单。",
    ),
    (
        "TC_3453",
        "复用 TC_3452 的初始业务数据。在集成夹具中让库存预占与仓发草稿写入后、采购单写入提交前发生确定性的非暂时性数据库错误。success=false、code=INTERNAL_ERROR。独立重读，可用 3、预占 0，无新增预占流水、仓发草稿、采购单或采购审批；任务仍开放，该销售行缺口仍为 5。解除故障后用同一键和载荷重试，恰好得到 TC_3452 的 3 件预占和 2 件采购。",
    ),
    (
        "TC_796",
        "success=true，使用开放供给分配任务及至少 1 件可采购额度的依据。data 返回采购单 ID 和采购单号，回查采购单已进入审批，数量为 1",
    ),
    ("TC_798", "success=true，以开放供给分配任务及可分配销售行执行，返回对应来源的采购结果，分配数量为 1"),
    ("TC_803", "success=true，data 返回该采购单可选交付范围，候选关联其销售行"),
    ("TC_814", "success=true，data 为与销售单和任务相符的创建依据数组"),
    (
        "TC_2653",
        "以同一账号、依据、行和幂等键建单成功后立即重试。data.purchase_order_id 与首次一致，供给额度仅占用一次，各保留一份采购单和审批实例",
    ),
    (
        "TC_2654",
        "先使用相同幂等键以数量 1 建单成功。本次执行返回 code=CONFLICT，只有第一次的采购单和审批实例，采购数量保持 1",
    ),
    (
        "TC_2656",
        "为该采购员准备仅需 1 件的开放实物销售行，使用有效的集采入仓依据和可配送目标仓。首次提交后原样重放，success=true、data.replayed=true，orders 仅含首次的采购单 ID，stock_reservations 为空。独立回查只有一张数量 1 的已送审采购单及一笔审批，未建立现有库存预占。",
    ),
];
