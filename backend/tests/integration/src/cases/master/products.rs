use serde_json::{Value, json};

use super::dictionary::{ATTRIBUTE, BRAND, CATEGORY, UNIT};
use super::{Admin, changed, customer, empty, error, message_contains, number, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

pub(super) const PRODUCTS: &str = "/admin/products";
const SKUS: &str = "/admin/skus";
const POOL: &str = "/admin/sellable-skus";
const NAME: &str = "集成测试商品夹具";
const SKU: &str = "IT-PRODUCT-FIXTURE-SKU";
const VOUCHER: &str = "IT-PRODUCT-VOUCHER";
const EFFECTIVE: &str = "2026-01-01";

pub(super) struct Inputs {
    category: Value,
    brand: Value,
    unit: Value,
}

impl Inputs {
    pub(super) fn create(admin: &Admin<'_>, kind: &str) -> Result<Self> {
        Ok(Self {
            category: admin.send("POST", CATEGORY, &json!({"name": "测试商品分类", "product_kind": kind}))?,
            brand: admin.send("POST", BRAND, &json!({"name": "测试商品品牌"}))?,
            unit: admin.send("POST", UNIT, &json!({"unit_code": "IT-PROD-UNIT", "name": "测试商品单位", "symbol": "件", "quantity_scale": 0}))?,
        })
    }

    pub(super) fn variables(&self) -> Result<Vec<(&'static str, &str)>> {
        Ok(vec![
            ("product_category_id", text(&self.category, "id")?),
            ("voucher_product_category_id", text(&self.category, "id")?),
            ("product_brand_id", text(&self.brand, "id")?),
            ("unit_of_measure_id", text(&self.unit, "id")?),
        ])
    }

    pub(super) fn create_product(&self, admin: &Admin<'_>) -> Result<Value> {
        self.create_priced(admin, NAME, SKU, "129.00", "119.00")
    }

    pub(super) fn create_priced(
        &self,
        admin: &Admin<'_>,
        name: &str,
        sku_no: &str,
        dropship: &str,
        bulk: &str,
    ) -> Result<Value> {
        admin.send("POST", PRODUCTS, &json!({
            "product_kind": "PHYSICAL", "name": name, "category_id": self.category["id"], "brand_id": self.brand["id"],
            "effective_from": EFFECTIVE, "skus": [{"sku_no": sku_no, "name": name, "base_unit_id": self.unit["id"],
                "sales_visible_price_gross": dropship, "bulk_price_gross": bulk, "bulk_min_quantity": "10", "market_price": "159.00"}],
        }))
    }

    pub(super) fn voucher(&self, admin: &Admin<'_>) -> Result<Value> {
        admin.send("POST", "/admin/voucher-categories", &json!({
            "voucher_no": VOUCHER, "name": "Voucher fixture", "description": "Original fixture description",
            "category_id": self.category["id"], "brand_id": self.brand["id"], "sku": {"base_unit_id": self.unit["id"]},
        }))
    }
}

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    match case.id.as_str() {
        "TC_1905" | "TC_1906" => {
            let response = admin.case(case, &[], &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            return message_contains(&response, "销售价");
        },
        "TC_267" | "TC_268" | "TC_274" | "TC_276" | "TC_278" | "TC_280" | "TC_285" | "TC_287" | "TC_289"
        | "TC_293" | "TC_301" | "TC_303" | "TC_307" | "TC_310" | "TC_318" | "TC_320" | "TC_322"
        | "TC_325" => {
            return verify_validation(case, &admin);
        },
        _ => {},
    }
    customer::enroll_admin(&admin)?;
    if case.url.starts_with("/admin/voucher-category") || case.url.starts_with("/admin/voucher-categories") {
        return verify_voucher(case, &admin);
    }
    let inputs = Inputs::create(&admin, "PHYSICAL")?;
    if matches!(case.id.as_str(), "TC_266" | "TC_1909") {
        return verify_creation(case, &admin, &inputs);
    }
    let original = inputs.create_product(&admin)?;
    let read = ProductRead::load(&admin, text(&original, "id")?)?;
    let mut vars = inputs.variables()?;
    vars.extend(read.variables()?);
    match case.id.as_str() {
        "TC_264" | "TC_290" | "TC_295" | "TC_296" | "TC_297" | "TC_304" | "TC_306" | "TC_315" | "TC_323"
        | "TC_1908" => verify_read(case, &admin, &read, &vars),
        "TC_292" | "TC_294" => verify_handover(case, &admin, &read, &vars),
        "TC_288" | "TC_1910" => verify_revisions(case, &admin, &read, &vars),
        "TC_300" | "TC_302" | "TC_308" | "TC_309" | "TC_1911" => verify_listing(case, &admin, &read, &vars),
        "TC_313" => verify_coverage(case, &admin, &read, &vars),
        _ => Err(format!("unmapped product scenario {}", case.id).into()),
    }
}

fn verify_validation(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let vars = [
        ("product_category_id", ABSENT_FIXTURE_ID),
        ("voucher_product_category_id", ABSENT_FIXTURE_ID),
        ("product_brand_id", ABSENT_FIXTURE_ID),
        ("unit_of_measure_id", ABSENT_FIXTURE_ID),
        ("product_id", ABSENT_FIXTURE_ID),
        ("sku_id", ABSENT_FIXTURE_ID),
        ("sku_revision_id", ABSENT_FIXTURE_ID),
        ("sku_no", SKU),
        ("idempotency_key", "it-product-validation"),
        ("expected_version", "1"),
        ("voucher_sku_id", ABSENT_FIXTURE_ID),
        ("product_import_job_id", ABSENT_FIXTURE_ID),
        ("upload_id", ABSENT_FIXTURE_ID),
        ("request_id", "IT-PRODUCT-IMPORT"),
        ("product_workbook_bytes", "500"),
        ("uploaded_part_etag", "temporary-etag"),
    ];
    let numbers = [("expected_version", 1), ("product_workbook_bytes", 500), ("byte_size", 500)];
    let (code, field) = match case.id.as_str() {
        "TC_267" => ("INVALID_REQUEST", Some("skus")),
        "TC_268" => ("REQUEST_FIELD_INVALID", Some("product_kind")),
        "TC_274" => ("REQUEST_FIELD_INVALID", Some("file_name")),
        "TC_278" => ("REQUEST_FIELD_INVALID", Some("object_key")),
        "TC_293" => ("REQUEST_FIELD_INVALID", Some("target_user_id")),
        "TC_303" => ("REQUEST_FIELD_INVALID", Some("listing_status")),
        "TC_320" => ("REQUEST_FIELD_INVALID", Some("voucher_no")),
        "TC_325" => ("REQUEST_FIELD_INVALID", Some("idempotency_key")),
        _ if case.method == "GET" || case.method == "DELETE" => ("QUERY_INVALID", None),
        _ => ("REQUEST_FIELD_INVALID", Some("version")),
    };
    let response = admin.case(case, &vars, &numbers)?;
    error(&response, code, field)?;
    if case.id == "TC_267" {
        empty(&admin.get(&format!("{PRODUCTS}?product_kind=PHYSICAL"))?)?;
    }
    if matches!(case.id.as_str(), "TC_285" | "TC_307" | "TC_318") {
        message_contains(&response, "查询")?;
    }
    Ok(())
}

pub(super) struct ProductRead {
    pub(super) product: Value,
    pub(super) sku: Value,
}

impl ProductRead {
    pub(super) fn load(admin: &Admin<'_>, id: &str) -> Result<Self> {
        let product = admin.get(&format!("{PRODUCTS}/{id}"))?;
        let page = admin.get(&format!("{PRODUCTS}/{id}/skus"))?;
        let sku = one(&page, 100)?.clone();
        Ok(Self { product, sku })
    }

    pub(super) fn variables(&self) -> Result<Vec<(&'static str, &str)>> {
        Ok(vec![
            ("product_id", text(&self.product, "id")?),
            ("sku_id", text(&self.sku, "id")?),
            ("sku_revision_id", text(&self.sku, "current_revision_id")?),
            ("sku_no", text(&self.sku, "sku_no")?),
        ])
    }
}

fn verify_creation(case: &Case, admin: &Admin<'_>, inputs: &Inputs) -> Result<()> {
    if case.id == "TC_1909" {
        let attribute = admin.send(
            "POST",
            ATTRIBUTE,
            &json!({"attribute_code": "颜色", "name": "颜色", "value_type": "enum"}),
        )?;
        for label in ["红色", "蓝色"] {
            admin.send("POST", "/admin/sku-attribute-values", &json!({"attribute_id": attribute["id"], "value_code": label, "display_value": label, "sort_order": 1}))?;
        }
    }
    let response = admin.case(case, &inputs.variables()?, &[])?;
    let created = &response["data"];
    let id = text(created, "id")?;
    let revision = text(created, "current_revision_id")?;
    let product = admin.get(&format!("{PRODUCTS}/{id}"))?;
    expect_field(&product, "current_revision_id", &json!(revision))?;
    expect_field(&product, "status", &json!("active"))?;
    expect_field(&product, "version", &json!(1))?;
    let skus = admin.get(&format!("{PRODUCTS}/{id}/skus"))?;
    if case.id == "TC_1909" {
        expect_field(&skus, "total", &json!(2))?;
        let [a, b] = page(&skus, 1, 100)? else {
            return Err("expected two SKU rows for the new product".into());
        };
        let mut names = [text(a, "name")?, text(b, "name")?];
        names.sort_unstable();
        if names != ["红色杯", "蓝色杯"]
            || a["id"] == b["id"]
            || a["sku_no"] == b["sku_no"]
            || a["specification_signature"] == b["specification_signature"]
        {
            return Err(format!(
                "SKU fixtures did not retain distinct specifications and identities: {skus}"
            )
            .into());
        }
    } else {
        let sku = one(&skus, 100)?;
        text(sku, "current_revision_id")?;
        text(sku, "sku_no")?;
        expect_field(sku, "product_id", &product["id"])?;
        expect_field(sku, "base_unit_id", &inputs.unit["id"])?;
        expect_field(sku, "version", &json!(1))?;
    }
    Ok(())
}

fn verify_read(case: &Case, admin: &Admin<'_>, read: &ProductRead, vars: &[(&str, &str)]) -> Result<()> {
    let mut vars = vars.to_vec();
    vars.push(("unmatched_product_query", "IT-PRODUCT-WITHOUT-MATCH"));
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_264" => {
            text(data, "scope_version")?;
            expect_field(one(data, 10)?, "id", &read.product["id"])
        },
        "TC_290" => {
            for field in ["id", "status", "version", "current_revision_id"] {
                expect_field(data, field, &read.product[field])?;
            }
            Ok(())
        },
        "TC_295" | "TC_304" => {
            let row = one(data, if case.id == "TC_295" { 100 } else { 10 })?;
            expect_field(row, "product_id", &read.product["id"])?;
            expect_field(row, "id", &read.product["current_revision_id"])
        },
        "TC_296" | "TC_306" => {
            let row = one(data, if case.id == "TC_296" { 100 } else { 10 })?;
            expect_field(row, "product_id", &read.product["id"])?;
            expect_field(row, "id", &read.sku["id"])
        },
        "TC_297" | "TC_315" => {
            let row = one(data, if case.id == "TC_297" { 100 } else { 10 })?;
            expect_field(row, "sku_id", &read.sku["id"])?;
            expect_field(row, "id", &read.sku["current_revision_id"])
        },
        "TC_323" => expect_field(&response, "data", &Value::Null),
        "TC_1908" => empty(data),
        _ => unreachable!(),
    }
}

fn verify_handover(case: &Case, admin: &Admin<'_>, read: &ProductRead, vars: &[(&str, &str)]) -> Result<()> {
    let qualified = admin.with_permissions(&["product:update"])?;
    let profile = qualified.get("/account/profile")?;
    let target = text(&profile, "userid")?;
    let id = text(&read.product, "id")?;
    let path = format!("{PRODUCTS}/{id}/handover-candidates");
    let candidates =
        if case.id == "TC_294" { admin.case(case, vars, &[])?["data"].clone() } else { admin.get(&path)? };
    let rows = candidates.as_array().ok_or("expected product handover candidate array")?;
    if !rows.iter().any(|row| row["user_id"] == target)
        || rows.iter().any(|row| row["user_id"] == read.product["maintainer_user_id"])
    {
        return Err(format!(
            "candidate list omitted eligible target or included existing owner: {candidates}"
        )
        .into());
    }
    if case.id == "TC_294" {
        return Ok(());
    }
    let mut vars = vars.to_vec();
    vars.extend([("target_user_id", target), ("idempotency_key", "IT-PRODUCT-HANDOVER")]);
    let response = admin.case(case, &vars, &[("expected_version", number(&read.product, "version")?)])?;
    let data = &response["data"];
    expect_field(data, "product_id", &read.product["id"])?;
    expect_field(data, "maintainer_user_id", &json!(target))?;
    changed(&read.product, data)?;
    let saved = admin.get(&format!("{PRODUCTS}/{id}"))?;
    expect_field(&saved, "maintainer_user_id", &data["maintainer_user_id"])?;
    expect_field(&saved, "business_org_unit_id", &read.product["business_org_unit_id"])
}

fn verify_revisions(case: &Case, admin: &Admin<'_>, read: &ProductRead, vars: &[(&str, &str)]) -> Result<()> {
    let id = text(&read.product, "id")?;
    let version = number(&read.product, "version")?;
    let mut vars = vars.to_vec();
    let current = if case.id == "TC_1910" {
        let updated = admin.send("PUT", &format!("{PRODUCTS}/{id}"), &json!({
            "version": version, "name": "保留的商品名称", "category_id": read.product["category_id"], "brand_id": read.product["brand_id"],
            "status": "active", "effective_from": EFFECTIVE, "skus": [{"name": "保留的SKU名称", "base_unit_id": read.sku["base_unit_id"],
                "sku_id": read.sku["id"], "expected_sku_revision_id": read.sku["current_revision_id"], "sku_no": read.sku["sku_no"]}],
        }))?;
        changed(&read.product, &updated)?;
        Some(ProductRead::load(admin, id)?)
    } else {
        None
    };
    if let Some(current) = &current {
        vars.retain(|(key, _)| *key != "sku_revision_id");
        vars.push(("sku_revision_id", text(&current.sku, "current_revision_id")?));
    }
    let response = admin.case(case, &vars, &[("record_version", version), ("stale_version", version)])?;
    let saved = ProductRead::load(admin, id)?;
    if let Some(current) = &current {
        error(&response, "CONFLICT", None)?;
        if saved.product != current.product || saved.sku != current.sku {
            return Err("stale product command changed the current revisions".into());
        }
    } else {
        let data = &response["data"];
        changed(&read.product, data)?;
        expect_field(&saved.product, "current_revision_id", &data["current_revision_id"])?;
        expect_field(&saved.product, "name", &json!("集成测试资料"))?;
        expect_field(&saved.sku, "id", &read.sku["id"])?;
        expect_field(&saved.sku, "sku_no", &read.sku["sku_no"])?;
        if saved.product["current_revision_id"] == read.product["current_revision_id"]
            || saved.sku["current_revision_id"] == read.sku["current_revision_id"]
        {
            return Err("SPU and SKU revisions should advance together".into());
        }
    }
    Ok(())
}

fn verify_listing(case: &Case, admin: &Admin<'_>, read: &ProductRead, vars: &[(&str, &str)]) -> Result<()> {
    let id = text(&read.product, "id")?;
    let sku_id = text(&read.sku, "id")?;
    let path = format!("{SKUS}/{sku_id}/listing-status");
    let original_sku_version = number(&read.sku, "version")?;
    let mut latest = read.sku.clone();
    if matches!(case.id.as_str(), "TC_300" | "TC_309" | "TC_1911") {
        latest = admin.send(
            "PUT",
            &path,
            &json!({"version": original_sku_version, "listing_status": "listed"}),
        )?;
        changed(&read.sku, &latest)?;
    }
    let pool = format!("{POOL}?q={SKU}&page=1&page_size=10");
    if matches!(case.id.as_str(), "TC_300" | "TC_309") {
        provide_offering(admin, sku_id)?;
        expect_field(one(&admin.get(&pool)?, 10)?, "sku_id", &read.sku["id"])?;
    }
    let version =
        if case.id == "TC_300" { number(&read.product, "version")? } else { number(&latest, "version")? };
    let response =
        admin.case(case, vars, &[("record_version", version), ("stale_version", original_sku_version)])?;
    let saved = ProductRead::load(admin, id)?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_300" => {
            expect_field(data, "status", &json!("disabled"))?;
            expect_field(&saved.product, "status", &json!("disabled"))?;
            empty(&admin.get(&pool)?)
        },
        "TC_302" => {
            expect_field(data, "product_id", &read.product["id"])?;
            expect_field(data, "listing_status", &json!("listed"))?;
            expect_field(data, "sku_count", &json!(1))?;
            expect_field(data, "listed_sku_count", &json!(1))?;
            expect_field(&saved.sku, "listing_status", &json!("listed"))
        },
        "TC_308" | "TC_309" => {
            let status = if case.id == "TC_308" { "listed" } else { "unlisted" };
            expect_field(data, "id", &read.sku["id"])?;
            expect_field(data, "listing_status", &json!(status))?;
            changed(&latest, data)?;
            expect_field(&saved.sku, "listing_status", &json!(status))?;
            if status == "unlisted" {
                empty(&admin.get(&pool)?)?;
            }
            Ok(())
        },
        "TC_1911" => {
            error(&response, "CONFLICT", None)?;
            expect_field(&saved.sku, "listing_status", &latest["listing_status"])?;
            expect_field(&saved.sku, "version", &latest["version"])
        },
        _ => unreachable!(),
    }
}

fn provide_offering(admin: &Admin<'_>, sku_id: &str) -> Result<()> {
    let company = admin.send(
        "POST",
        "/admin/companies",
        &json!({
            "party_no": "IT-PRODUCT-COMPANY", "legal_name": "商品供给测试公司", "status": "active",
        }),
    )?;
    let account = admin.get("/account/profile")?;
    let supplier = admin.send("POST", "/admin/supplier-profiles", &json!({
        "idempotency_key": "it-product-supplier", "party_no": "IT-PRODUCT-SUPPLIER-PARTY", "supplier_no": "IT-PRODUCT-SUPPLIER",
        "legal_name": "商品供给测试供应商", "settlement_mode": "monthly", "reconciliation_cycle": "monthly",
        "payment_term_snapshot": "PERIOD_MONTH_15", "invoice_type": "vat_special", "invoice_tax_rate": "0.13",
        "signing_entity_party_id": company["id"], "payment_entity_party_id": company["id"], "maintainer_user_id": account["userid"],
        "capability_codes": ["physical"], "qualifications": [], "capability_owners": [{"capability_code": "physical", "owner_user_id": account["userid"]}],
        "effective_from": EFFECTIVE, "change_reason": "商品供给测试",
    }))?;
    admin.send("POST", "/admin/supplier-offerings", &json!({
        "sku_id": sku_id, "supplier_id": supplier["supplier_id"], "supplier_sku_code": SKU, "source_type": "MANUAL",
        "terms": {"dropship_supply_price_gross": "15.00", "bulk_supply_price_gross": "12.00", "input_tax_rate": "0.13",
            "bulk_minimum_order_quantity": "10", "valid_from": EFFECTIVE},
        "availability_status": "AVAILABLE", "available_quantity": "120", "change_reason": "商品供给测试", "idempotency_key": "it-product-offering",
    }))?;
    Ok(())
}

fn verify_coverage(case: &Case, admin: &Admin<'_>, read: &ProductRead, vars: &[(&str, &str)]) -> Result<()> {
    let sku_id = text(&read.sku, "id")?;
    provide_offering(admin, sku_id)?;
    admin.send(
        "PUT",
        &format!("{SKUS}/{sku_id}/listing-status"),
        &json!({"version": read.sku["version"], "listing_status": "listed"}),
    )?;
    let response = admin.case(case, vars, &[])?;
    let data = &response["data"];
    let [line] = data["items"].as_array().map(Vec::as_slice).ok_or("expected delivery coverage rows")? else {
        return Err(format!("expected coverage for the single requested SKU: {data}").into());
    };
    expect_field(line, "sku_id", &read.sku["id"])?;
    expect_field(line, "region_code", &json!("440305"))
}

fn verify_voucher(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let inputs = Inputs::create(admin, "VOUCHER")?;
    let mut vars = inputs.variables()?;
    vars.push(("voucher_no", VOUCHER));
    let original = if case.id == "TC_319" { Value::Null } else { inputs.voucher(admin)? };
    let sku = original["sku_id"].as_str().unwrap_or(ABSENT_FIXTURE_ID);
    vars.extend([("voucher_sku_id", sku), ("sku_id", sku)]);
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    let record = if case.id == "TC_317" { one(data, 10)? } else { data };
    let sku = text(record, "sku_id")?;
    let saved = admin.get(&format!("/admin/voucher-category-profiles?sku_id={sku}"))?;
    let rows = page(&saved, 1, 20)?;
    let saved =
        rows.iter().find(|row| row["id"] == record["id"]).ok_or("saved voucher profile revision missing")?;
    expect_field(saved, "id", &record["id"])?;
    expect_field(saved, "sku_id", &record["sku_id"])?;
    expect_field(saved, "status", &json!("active"))?;
    expect_field(saved, "sku_no", &json!(VOUCHER))?;
    if case.id == "TC_321" {
        expect_field(record, "description", &json!("集成测试商品介绍"))?;
        expect_field(saved, "description", &record["description"])?;
        number(record, "version")?;
    }
    Ok(())
}
