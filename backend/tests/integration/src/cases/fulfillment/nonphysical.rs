use serde_json::{Value, json};

use crate::cases::commerce::fixtures::Multipart;
use crate::cases::file_asset::{PDF, PNG, seed_upload};
use crate::cases::finance::purchase_fixtures::{PendingPurchase, purchase_approver};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::{SalesFixture, array, check_message, exercise, failure, only, render, text};

const PURCHASE: &str = "/admin/purchase-orders/from-sourcing";
const CONFIRMED_AT: u64 = 1796000000;
const NUMBER: &str = "IT-NONPHYSICAL-CONTRACT";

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

#[derive(Clone, Copy)]
struct Kind {
    route: &'static str,
    product: &'static str,
    capability: &'static str,
    responsibility: &'static str,
    variable: &'static str,
    fixture_kind: &'static str,
}

const ELECTRONIC: Kind = Kind {
    route: "/admin/electronic-deliveries",
    product: "VIRTUAL",
    capability: "virtual",
    responsibility: "ELECTRONIC",
    variable: "electronic_delivery_id",
    fixture_kind: "electronic_delivery",
};
const SERVICE: Kind = Kind {
    route: "/admin/service-fulfillments",
    product: "OFFLINE_SERVICE",
    capability: "offline_service",
    responsibility: "SERVICE",
    variable: "service_fulfillment_id",
    fixture_kind: "service_fulfillment",
};

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let kind = if case.url.starts_with(ELECTRONIC.route) { ELECTRONIC } else { SERVICE };
    let fixture = PurchaseFulfillment::new(session, kind).map_err(|error| {
        format!("CSV_BLOCKED effective nonphysical purchase and allocation fixture: {error}")
    })?;
    let token = &fixture.sales.base.token;
    let original = fixture.draft()?;
    let id = text(&original, "id")?;
    let vars = fixture.variables(id);
    if matches!(case.id.as_str(), "TC_562" | "TC_570") {
        let response = exercise(case, session, token, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        fixture.verify(&response["data"], "DRAFT")?;
        let saved = fixture.detail(text(&response["data"], "id")?)?;
        fixture.verify(&saved, "DRAFT")?;
        let (field, expected) = if kind.product == SERVICE.product {
            ("service_location", "集成测试服务地点")
        } else {
            ("recipient_snapshot", "测试收货人")
        };
        return expect_field(&response["data"], field, &json!(expected));
    }
    if matches!(case.id.as_str(), "TC_564" | "TC_572") {
        let response = exercise(case, session, token, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response["data"], "id", &json!(id))?;
        expect_field(&response["data"], "version", &original["version"])?;
        expect_field(&response["data"], "result", &original["result"])?;
        return fixture.verify(&response["data"], "DRAFT");
    }
    let repeat = matches!(case.id.as_str(), "TC_2258" | "TC_2263");
    let existing = if matches!(case.id.as_str(), "TC_2255" | "TC_2260") {
        let file = seed_upload(session, token, "it-existing-onsite.png", "image/png", true)?;
        Some(text(&file, "id")?.to_owned())
    } else {
        None
    };
    let task = fixture.operation_task(id)?;
    if repeat {
        let command = fixture.confirm_command(&original["version"], "pending-file:evidence");
        let mut form = Multipart::default();
        form.text("command", &command.to_string());
        form.file("pending-file:evidence", "it-original-confirmed.png", "image/png", PNG);
        let path = format!("{}/{id}/confirm", kind.route);
        let response = form.send(session, "POST", &path, token)?;
        response
            .expect_status("POST", &path, 200)
            .map_err(|error| format!("CSV_BLOCKED initial fulfillment confirmation prerequisite: {error}"))?;
        fixture.verify(&fixture.detail(id)?, "CONFIRMED")?;
    }
    let before = fixture.detail(id)?;
    let before_objects = session.object_count()?;
    let before_facts = fixture.eligible()?;
    let mut vars = vars.to_vec();
    if let Some(asset) = &existing {
        vars.push(("existing_onsite_image_asset_id", asset));
    }
    let payload: Value = serde_json::from_str(&render(&case.payload, &vars)?)?;
    let mut form = Multipart::default();
    for part in array(&payload, "multipart")? {
        let name = text(part, "name")?;
        if name == "command" {
            let mut command = part["value"].clone();
            command["version"] = before["version"].clone();
            form.text(name, &command.to_string());
        } else {
            let mime = text(part, "content_type")?;
            let bytes = if mime == "application/pdf" { PDF } else { PNG };
            form.file(name, text(part, "filename")?, mime, bytes);
        }
    }
    let path = render(&case.url, &vars)?;
    let response = form.send(session, &case.method, &path, token)?;
    let status = response.expect_status(&case.method, &path, case.expected_status);
    let body = response.json()?;
    if repeat || case.expected_status >= 400 {
        if fixture.detail(id)? != before
            || fixture.eligible()? != before_facts
            || session.object_count()? != before_objects
        {
            return Err(format!("a rejected confirmation changed documents, fulfillment facts, or stored objects; response: {body}").into());
        }
        status?;
        failure(&body, if repeat { "CONFLICT" } else { "INVALID_REQUEST" })?;
        if matches!(case.id.as_str(), "TC_2257" | "TC_2262") {
            check_message(&body, "JPG、PNG 或 WebP 图片")?;
        }
        return Ok(());
    }
    status?;
    expect_field(&body, "success", &json!(true))?;
    fixture.verify(&body["data"], "CONFIRMED")?;
    let saved = fixture.detail(id)?;
    fixture.verify(&saved, "CONFIRMED")?;
    if saved["version"] == before["version"] {
        return Err("confirmation did not advance the persisted record version".into());
    }
    let after_task =
        fixture.sales.base.request("GET", &format!("/admin/work-items/{}", text(&task, "id")?), None)?;
    expect_field(&after_task, "status", &json!("COMPLETED"))?;
    let evidence_id = session
        .read_fulfillment_evidence(kind.fixture_kind, id)
        .map_err(|error| format!("CSV_BLOCKED persisted fulfillment evidence readback: {error}"))?
        .ok_or("confirmed fulfillment omitted its stored evidence link")?;
    if let Some(asset) = existing {
        if evidence_id != asset || session.object_count()? != before_objects {
            return Err("confirmation failed to reuse the registered image asset".into());
        }
        expect_field(&body["data"], "evidence_attachment_id", &json!(asset))?;
    } else {
        let stored = fixture.sales.base.request("GET", &format!("/admin/file-assets/{evidence_id}"), None)?;
        expect_field(&stored, "content_type", &json!("image/png"))?;
        if session.object_count()? != before_objects + 1 {
            return Err("confirmation did not preserve exactly one uploaded evidence object".into());
        }
    }
    Ok(())
}

struct PurchaseFulfillment<'a> {
    sales: SalesFixture<'a>,
    kind: Kind,
    sale_id: String,
    line: String,
    purchase_id: String,
    allocation: String,
}

impl<'a> PurchaseFulfillment<'a> {
    fn new(session: &'a TestSession, kind: Kind) -> Result<Self> {
        let mut sales = SalesFixture::new(session)?;
        let supplier = configure_product(&mut sales, kind)?;
        let sale = sales.create_effective("IT-NONPHYSICAL-PURCHASE-SALE", 1)?;
        let sale_id = text(&sale, "id")?.to_owned();
        let base = &sales.base;
        let choices =
            base.request("GET", &format!("/admin/purchase-creation-bases?sales_order_id={sale_id}"), None)?;
        let choice = choices
            .as_array()
            .and_then(|entries| {
                entries.iter().find(|row| {
                    row["supplier_id"] == supplier && row["fulfillment_responsibility"] == kind.responsibility
                })
            })
            .ok_or_else(|| {
                format!(
                    "fixture supplier did not provide a {} purchase option: {choices}",
                    kind.responsibility
                )
            })?;
        let row = only(array(choice, "lines")?, "nonphysical purchase basis lines")?;
        let line = text(row, "sales_order_line_id")?.to_owned();
        let reviewer = purchase_approver(session, &base.token)?;
        let response = base.request("POST", PURCHASE,Some(&json!({
            "work_item_id":choice["work_item_id"],"sales_order_id":sale_id,"idempotency_key":"it-source-nonphysical",
            "lines":[{"sales_order_line_id":line,"source_type":"PURCHASE","basis_id":choice["basis_id"],
                "quantity":"1","expected_delivery_date":row["expected_delivery_date"]}],
        })))?;
        let po = only(array(&response, "orders")?, "nonphysical purchase orders")?;
        let purchase_id = text(po, "purchase_order_id")?.to_owned();
        let purchase =
            PendingPurchase::from_order(session, &base.token, reviewer, purchase_id.clone(), supplier)?;
        purchase.approve(&purchase.decision("it-approve-nonphysical-purchase")?)?;
        let order = purchase.recent_order()?;
        expect_field(&order, "status", &json!("EFFECTIVE"))?;
        expect_field(&order, "fulfillment_responsibility", &json!(kind.responsibility))?;
        let allocation =
            text(only(array(&order, "allocations")?, "approved purchase allocations")?, "id")?.to_owned();
        Ok(Self { sales, kind, sale_id, line, purchase_id, allocation })
    }

    fn variables<'b>(&'b self, id: &'b str) -> [(&'b str, &'b str); 7] {
        [
            (self.kind.variable, id),
            ("sales_order_line_id", &self.line),
            ("purchase_order_id", &self.purchase_id),
            ("purchase_line_sales_allocation_id", &self.allocation),
            ("fulfillment_no", NUMBER),
            ("fulfillment_evidence", "fulfillment_evidence.png"),
            ("contract_pdf", "proof.pdf"),
        ]
    }

    fn draft(&self) -> Result<Value> {
        let page = self.sales.base.request(
            "GET",
            &format!("{}?sales_order_line_id={}", self.kind.route, self.line),
            None,
        )?;
        let row = only(array(&page, "items")?, "automatically assigned nonphysical fulfillment draft")?;
        expect_field(row, "status", &json!("DRAFT"))?;
        Ok(row.clone())
    }

    fn detail(&self, id: &str) -> Result<Value> {
        self.sales.base.request("GET", &format!("{}/{id}", self.kind.route), None)
    }

    fn eligible(&self) -> Result<Value> {
        self.sales.base.request(
            "GET",
            &format!("/admin/customer-acceptances/eligible?sales_order_id={}", self.sale_id),
            None,
        )
    }

    fn operation_task(&self, id: &str) -> Result<Value> {
        self.sales.base.drain_resource_grants()?;
        let page = self.sales.base.request(
            "GET",
            "/admin/work-items?scope=mine&work_item_type=FULFILLMENT_OPERATION&page_size=50",
            None,
        )?;
        let task = array(&page, "items")?
            .iter()
            .find(|row| row["business_object_id"] == id)
            .ok_or_else(|| format!("no assigned task for fulfillment record {id}: {page}"))?;
        expect_field(task, "status", &json!("OPEN"))?;
        Ok(task.clone())
    }

    fn verify(&self, record: &Value, status: &str) -> Result<()> {
        expect_field(record, "status", &json!(status))?;
        expect_field(record, "sales_order_line_id", &json!(self.line))?;
        expect_field(record, "purchase_order_id", &json!(self.purchase_id))?;
        expect_field(record, "purchase_line_sales_allocation_id", &json!(self.allocation))?;
        if text(record, "quantity")?.parse::<f64>()? != 1.0 {
            return Err("nonphysical fulfillment did not retain the allocated quantity one".into());
        }
        Ok(())
    }

    fn confirm_command(&self, version: &Value, evidence: &str) -> Value {
        let mut command =
            json!({"version":version,"quantity":"1","result":"SUCCESS","evidence_attachment_id":evidence});
        if self.kind.product == SERVICE.product {
            command["completion_note"] = json!("已按客户要求完成服务");
            command["service_location"] = json!("集成测试服务地点");
            command["service_started_at"] = json!(CONFIRMED_AT - 1000);
            command["service_ended_at"] = json!(CONFIRMED_AT);
        } else {
            command["recipient_snapshot"] = json!("测试收货人");
            command["occurred_at"] = json!(CONFIRMED_AT);
        }
        command
    }
}

fn configure_product(sales: &mut SalesFixture<'_>, kind: Kind) -> Result<String> {
    let base = &sales.base;
    let category = base.request(
        "POST",
        "/admin/product-categories",
        Some(&json!({"name":"独立试验履约分类","product_kind":kind.product})),
    )?;
    let brand = base.request("POST", "/admin/product-brands", Some(&json!({"name":"履约测试品牌"})))?;
    let product=base.request("POST","/admin/products",Some(&json!({
        "product_kind":kind.product,"name":"集成测试专用履约商品","category_id":category["id"],"brand_id":brand["id"],"effective_from":"2026-01-01",
        "skus":[{"sku_no":"IT-NONPHYSICAL","name":"集成履约商品","base_unit_id":sales.sku["base_unit_id"],"sales_visible_price_gross":"20.00"}],
    })))?;
    let path = format!("/admin/products/{}/skus?page=1&page_size=10", text(&product, "id")?);
    let list = base.request("GET", &path, None)?;
    let sku = only(array(&list, "items")?, "new nonphysical SKU")?;
    if sku["listing_status"] != "listed" {
        base.request(
            "PUT",
            &format!("/admin/skus/{}/listing-status", text(sku, "id")?),
            Some(&json!({"version":sku["version"],"listing_status":"listed"})),
        )?;
    }
    let supplier=base.request("POST","/admin/supplier-profiles",Some(&json!({
        "idempotency_key":"it-nonphysical-supplier","party_no":"IT-NONPHYSICAL-SUPPLIER-PARTY","supplier_no":"IT-NONPHYSICAL-SUPPLIER",
        "legal_name":"独立履约测试供应商","settlement_mode":"monthly","reconciliation_cycle":"monthly","payment_term_snapshot":"PERIOD_MONTH_15",
        "invoice_type":"vat_special","invoice_tax_rate":"0.13","signing_entity_party_id":sales.company_id,"payment_entity_party_id":sales.company_id,
        "maintainer_user_id":base.account,"capability_codes":[kind.capability],"qualifications":[],
        "capability_owners":[{"capability_code":kind.capability,"owner_user_id":base.account}],"effective_from":"2026-01-01",
        "change_reason":"建立真实非实物供给测试前置",
    })))?;
    let supplier_id = text(&supplier, "supplier_id")?.to_owned();
    base.request("POST","/admin/supplier-offerings",Some(&json!({
        "sku_id":sku["id"],"supplier_id":supplier_id,"supplier_sku_code":"IT-NONPHYSICAL-OFFERING","source_type":"MANUAL",
        "terms":{"dropship_supply_price_gross":"12.00","bulk_supply_price_gross":"12.00","input_tax_rate":"0.13","bulk_minimum_order_quantity":"1","valid_from":"2026-01-01"},
        "availability_status":"AVAILABLE","available_quantity":"120","change_reason":"建立真实非实物供给测试前置","idempotency_key":"it-nonphysical-offering",
    })))?;
    sales.sku = sku.clone();
    Ok(supplier_id)
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_562", "success=true，前置为可履约购买分配和电子销售行，data 返回草稿及交付对象和数量"),
    ("TC_564", "success=true，data 包含 id、result、status、version"),
    (
        "TC_565",
        "使用 multipart/form-data。success=true，前置为电子交付草稿及可交付数量，data 返回已确认记录，凭证文件关联可查",
    ),
    ("TC_570", "success=true，前置为可履约购买分配和服务销售行，data 返回服务履约草稿及服务地点"),
    ("TC_572", "success=true，data 包含 id、result、status、version"),
    (
        "TC_573",
        "使用 multipart/form-data。success=true，前置为服务履约草稿及可交付数量，data 返回已确认记录，凭证文件关联可查",
    ),
    (
        "TC_2255",
        "success=true，使用 multipart/form-data，command 引用已具备读写资格的现场图片，data.status=CONFIRMED，返回原图片资产引用",
    ),
    (
        "TC_2256",
        "success=false，code=INVALID_REQUEST，使用 multipart/form-data。临时引用与图片分段不能一一对应，仍为草稿",
    ),
    (
        "TC_2257",
        "success=false，code=INVALID_REQUEST，使用 multipart/form-data。提示现场凭证格式不支持，仍为草稿",
    ),
    (
        "TC_2258",
        "success=false，code=CONFLICT，使用 multipart/form-data，已确认记录不会被重复确认或重复产生履约事实",
    ),
    (
        "TC_2260",
        "success=true，使用 multipart/form-data，command 引用已具备读写资格的现场图片，data.status=CONFIRMED，返回原图片资产引用",
    ),
    (
        "TC_2261",
        "success=false，code=INVALID_REQUEST，使用 multipart/form-data。临时引用与图片分段不能一一对应，仍为草稿",
    ),
    (
        "TC_2262",
        "success=false，code=INVALID_REQUEST，使用 multipart/form-data。提示现场凭证格式不支持，仍为草稿",
    ),
    (
        "TC_2263",
        "success=false，code=CONFLICT，使用 multipart/form-data，已确认记录不会被重复确认或重复产生履约事实",
    ),
];
