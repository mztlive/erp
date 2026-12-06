use serde_json::{Value, json};

use crate::cases::finance::payment_execution::Payment;
use crate::cases::finance::purchase_fixtures::{PendingPurchase, purchase_approver};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::{SalesFixture, array, only, render, text};

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, expected_contract)| RegisteredCase {
            module: "fulfillment",
            id,
            expected_contract,
            handler: CaseHandler::Scenario(run),
        })
        .collect()
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let partially_paid = case.id == "TC_3464";
    let fixture = DirectShipment::new(session, partially_paid).map_err(|error| {
        format!("CSV_BLOCKED manually fulfilled supplier direct purchase fixture: {error}")
    })?;
    let before = fixture.detail()?;
    expect_field(&before["delivery"], "status", &json!("DRAFT"))?;
    let numbers = fixture.finances()?;
    expect_field(&numbers["arrangement"], "payment_term_label", &json!("先款 100%"))?;
    money(&numbers["arrangement"], "prepayment_gap", if partially_paid { 60.0 } else { 100.0 })?;
    expect_field(&numbers["payable"], "gross_total", &json!("100.00"))?;
    money(&numbers["payable"], "settled_total", if partially_paid { 40.0 } else { 0.0 })?;
    money(&numbers["payable"], "open_total", if partially_paid { 60.0 } else { 100.0 })?;
    let count = u64::from(partially_paid);
    expect_field(&numbers["payments"], "total", &json!(count))?;
    let allocations = array(&numbers["payable"], "payment_allocations")?;
    if allocations.len() as u64 != count {
        return Err("wrong starting number of actual payment allocations".into());
    }
    let stock = fixture.stock()?;
    let before_facts = fixture.eligibility()?;
    let response = fixture.ship_using(case, &before)?;
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response["data"], "status", &json!("SHIPPED"))?;
    expect_field(&response["data"], "id", &json!(fixture.delivery))?;
    let after = fixture.detail()?;
    expect_field(&after["delivery"], "status", &json!("SHIPPED"))?;
    expect_field(&after["delivery"], "purchase_order_id", &json!(fixture.purchase))?;
    let available = fixture.eligibility()?;
    let after_sale = only(array(&available, "sales_lines")?, "shipped sales lines")?;
    let fact = only(array(after_sale, "fulfillment_facts")?, "supplier direct acceptance facts")?;
    expect_field(fact, "fulfillment_fact_type", &json!("DELIVERY"))?;
    expect_field(fact, "delivery_type", &json!("SUPPLIER_DIRECT"))?;
    expect_field(fact, "source_purchase_order_id", &json!(fixture.purchase))?;
    expect_field(fact, "net_successful_quantity", &json!("1"))?;
    if before_facts["sales_lines"].as_array().is_some_and(|rows| {
        rows.iter().any(|row| row["fulfillment_facts"].as_array().is_some_and(|facts| !facts.is_empty()))
    }) {
        return Err("a fulfillment fact already existed before shipping".into());
    }
    if fixture.stock()? != stock {
        return Err("manual supplier direct posting changed internal stock or reservations".into());
    }
    if fixture.finances()? != numbers {
        return Err("manual supplier direct posting changed payment balances or allocations".into());
    }
    Ok(())
}

pub(in crate::cases) struct DirectShipment<'a> {
    pub sales: SalesFixture<'a>,
    pub sale_id: String,
    pub delivery: String,
    pub purchase: String,
    supplier: String,
    payable: String,
}

impl<'a> DirectShipment<'a> {
    pub fn ship(&self) -> Result<()> {
        let documented = crate::cases::commerce::documented_case("fulfillment", "TC_2252")?;
        let response = self.ship_using(&documented, &self.detail()?)?;
        expect_field(&response["data"], "status", &json!("SHIPPED"))
    }

    fn ship_using(&self, case: &Case, before: &Value) -> Result<Value> {
        let base = &self.sales.base;
        let destination =
            only(array(&before["address_snapshot"], "destinations")?, "frozen delivery destinations")?;
        let line = only(array(before, "lines")?, "supplier direct delivery lines")?;
        let fields = [
            ("delivery_id", self.delivery.as_str()),
            ("record_version", "1"),
            ("packing_source_version", text(&before["address_snapshot"], "source_version")?),
            ("destination_key", text(destination, "key")?),
            ("delivery_line_id", text(line, "id")?),
            ("tracking_no", "IT-MANUAL-SUPPLIER-DIRECT"),
        ];
        let path = render(&case.url, &fields)?;
        let mut command: Value = serde_json::from_str(&render(&case.payload, &fields)?)?;
        command["version"] = before["delivery"]["version"].clone();
        base.session.request(&case.method, &path, Some(&base.token), Some(&command), case.expected_status)
    }

    pub fn new(session: &'a TestSession, partially_paid: bool) -> Result<Self> {
        let sales = SalesFixture::new(session)?;
        let base = &sales.base;
        let supplier = configure_supplier(&sales)?;
        let sale = sales.create_effective("IT-SUPPLIER-DIRECT-SALE", 1)?;
        let sale_id = text(&sale, "id")?.to_owned();
        let path = format!("/admin/sales-orders/{sale_id}/delivery-arrangements");
        let arrangement = base.request("GET", &path, None)?;
        let source_line = only(array(&arrangement, "lines")?, "sales delivery arrangement lines")?;
        base.request("PUT", &path, Some(&json!({
            "expected_version":arrangement["version"],"reason":"准备一件供应商直发",
            "reset_packages":false,"lines":[{"line_id":source_line["line_id"],"allocations":[
                {"recipient":"测试收货人","phone":"13800000000","region_code":"440305","address":"测试路1号","quantity":"1"}
            ]}],
        })))?;
        base.drain_resource_grants()?;
        let task_path = format!(
            "/admin/work-items?scope=mine&work_item_type=PROCUREMENT_ORDER_CREATION&sales_order_ids={sale_id}&page_size=20"
        );
        let tasks = base.request("GET", &task_path, None)?;
        let task = only(array(&tasks, "items")?, "open procurement creation tasks")?;
        let task_id = text(task, "id")?;
        let choices = base.request(
            "GET",
            &format!("/admin/purchase-creation-bases?sales_order_id={sale_id}&work_item_id={task_id}"),
            None,
        )?;
        let option = choices
            .as_array()
            .and_then(|choices| {
                choices.iter().find(|option| {
                    option["fulfillment_responsibility"] == "SUPPLIER_DIRECT"
                        && option["supplier_id"] == supplier
                })
            })
            .ok_or_else(|| format!("missing eligible manual supplier direct purchase option: {choices}"))?;
        let line = only(array(option, "lines")?, "supplier direct purchase basis lines")?;
        let approver = purchase_approver(session, &base.token)?;
        let order = base.request("POST", "/admin/purchase-orders/from-sourcing", Some(&json!({
            "work_item_id": task_id, "sales_order_id":sale_id, "idempotency_key":"it-source-supplier-direct",
            "lines":[{"sales_order_line_id":line["sales_order_line_id"], "source_type":"PURCHASE",
                "basis_id":option["basis_id"], "quantity":"1", "expected_delivery_date":line["expected_delivery_date"]}],
        })))?;
        let po = only(array(&order, "orders")?, "generated direct purchase orders")?;
        let purchase = text(po, "purchase_order_id")?.to_owned();
        let pending =
            PendingPurchase::from_order(session, &base.token, approver, purchase.clone(), supplier.clone())?;
        let approval = pending.approve(&pending.decision("it-approve-manual-supplier-direct")?)?;
        expect_field(&approval, "instance_status", &json!("APPROVED"))?;
        let approved = pending.verify_approved("100.00")?;
        let payable = text(&approved.payable, "id")?.to_owned();
        if partially_paid {
            let payment = Payment::approved_for_purchase(&pending, &approved, "40.00", &[])?;
            payment.post(&payment.command())?;
        }
        let deliveries =
            base.request("GET", &format!("/admin/deliveries?sales_order_id={sale_id}&page_size=20"), None)?;
        let record = only(array(&deliveries, "items")?, "manual supplier direct delivery drafts")?;
        expect_field(record, "purchase_order_id", &json!(purchase))?;
        expect_field(record, "delivery_type", &json!("SUPPLIER_DIRECT"))?;
        let delivery = text(record, "id")?.to_owned();
        Ok(Self { sales, sale_id, delivery, purchase, supplier, payable })
    }

    pub fn detail(&self) -> Result<Value> {
        self.sales.base.request("GET", &format!("/admin/deliveries/{}", self.delivery), None)
    }

    pub fn eligibility(&self) -> Result<Value> {
        self.sales.base.request(
            "GET",
            &format!("/admin/customer-acceptances/eligible?sales_order_id={}", self.sale_id),
            None,
        )
    }

    fn finances(&self) -> Result<Value> {
        let base = &self.sales.base;
        let arrangement = base.request(
            "GET",
            &format!("/admin/purchase-orders/{}/payment-arrangement", self.purchase),
            None,
        )?;
        let payable = base.request("GET", &format!("/admin/payable-accounts/{}", self.payable), None)?;
        let payments =
            base.request("GET", &format!("/admin/supplier-payments?supplier_id={}", self.supplier), None)?;
        Ok(json!({
            "arrangement":{"payment_term_label":arrangement["payment_term_label"],"prepayment_gap":arrangement["prepayment_gap"]},
            "payable":{"id":payable["id"],"status":payable["status"],"gross_total":payable["gross_total"],
                "settled_total":payable["settled_total"],"open_total":payable["open_total"],
                "over_settled_total":payable["over_settled_total"],"payment_allocations":payable["payment_allocations"]},
            "payments":{"total":payments["total"],"items":payments["items"]},
        }))
    }

    pub fn stock(&self) -> Result<Value> {
        let sku = text(&self.sales.sku, "id")?;
        let base = &self.sales.base;
        let balances = base.request("GET", &format!("/admin/stock-balances?sku_id={sku}"), None)?;
        let reservations = base.request("GET", &format!("/admin/stock-reservations?sku_id={sku}"), None)?;
        let movements = base.request("GET", &format!("/admin/stock-movements?sku_id={sku}"), None)?;
        Ok(json!({
            "balances":{"total":balances["total"],"items":balances["items"]},
            "reservations":{"total":reservations["total"],"items":reservations["items"]},
            "movements":{"total":movements["total"],"items":movements["items"]},
        }))
    }
}

fn configure_supplier(sales: &SalesFixture<'_>) -> Result<String> {
    let base = &sales.base;
    let company = base.settlement_company()?;
    let profile = base.request("POST", "/admin/supplier-profiles", Some(&json!({
        "idempotency_key":"it-supplier-direct-profile","party_no":"IT-SUPPLIER-DIRECT-PARTY",
        "supplier_no":"IT-SUPPLIER-DIRECT","legal_name":"预付款手工直发测试供应商","settlement_mode":"prepayment",
        "reconciliation_cycle":"none","payment_term_snapshot":"PREPAY_100","invoice_type":"vat_special",
        "invoice_tax_rate":"0.06","signing_entity_party_id":company,"payment_entity_party_id":company,
        "maintainer_user_id":base.account,"capability_codes":["physical"],
        "capability_owners":[{"capability_code":"physical","owner_user_id":base.account}],
        "bank_account":{"bank_name":"集成测试银行","account_number":"99900007777"},
        "qualifications":[],"effective_from":"2026-01-01","change_reason":"正式手工直发测试",
    })))?;
    let supplier = text(&profile, "supplier_id")?;
    let template = base.request("POST", &format!("/admin/suppliers/{supplier}/delivery-templates"), Some(&json!({
        "name":"手工供应商直发模板","is_default":false,
        "dropship":{"default_term":"NOT_DELIVERABLE","rules":[{"region_code":"440305","term":"FREIGHT_INCLUDED"}]},
        "bulk":{"default_term":"NOT_DELIVERABLE"},
    })))?;
    base.request("POST", "/admin/supplier-offerings", Some(&json!({
        "sku_id":sales.sku["id"],"supplier_id":supplier,"supplier_sku_code":"IT-DIRECT-PURCHASE",
        "source_type":"MANUAL","terms":{"dropship_supply_price_gross":"100.00","bulk_supply_price_gross":"100.00",
            "bulk_minimum_order_quantity":"1","input_tax_rate":"0.06","valid_from":"2026-01-01"},
        "delivery_template_id":template["id"],"availability_status":"AVAILABLE","available_quantity":"20",
        "change_reason":"手工直发测试供给","idempotency_key":"it-permitted-manual-direct-offer",
    })))?;
    base.session.tick_delivery_coverage()?;
    Ok(supplier.to_owned())
}

fn money(value: &Value, field: &str, amount: f64) -> Result<()> {
    let actual = text(value, field)?.parse::<f64>()?;
    if (actual - amount).abs() > 0.0001 {
        return Err(format!("expected {field}={amount}, got {actual}").into());
    }
    Ok(())
}

const CONTRACTS: &[(&str, &str)] = &[
    (
        "TC_2252",
        "手工供应商直发，采购应付 100.00，约定先款；来源采购已生效，单个收货地址待发 1 件。使用当前经办人、草稿数值版本及详情中当前地址快照版本、地址键和发货行 ID。此前净已付 0.00，无付款核销。success=true，data.status=SHIPPED，回查仅增加 1 件直发履约事实，自有库存及预占均不变；采购仍未付，净已付 0.00，无新付款及核销。",
    ),
    (
        "TC_3464",
        "手工供应商直发，采购应付 100.00，约定先款；来源采购已生效，单个收货地址待发 1 件。使用当前经办人、草稿数值版本及详情中当前地址快照版本、地址键和发货行 ID。该采购单约定足额预付 100.00，已实际付款并核销 40.00。success=true，data.status=SHIPPED，回查仅增加 1 件直发履约事实，自有库存及预占均不变；采购仍部分付款，原付款及核销记录的数量、金额不变，净已付 40.00、未付 60.00。",
    ),
];
