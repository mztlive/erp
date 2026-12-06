//! Production callback intake and catalog worker using an isolated upstream transport.

use super::*;

const PRODUCT: &str = "product-1";
const SPEC: &str = "spec-1";

pub(super) fn configured_source(
    session: &TestSession,
    mode: &str,
) -> Result<(SupplierSetup, String, String)> {
    configured_source_for(session, SupplierSetup::new(session)?, mode)
}

pub(super) fn configured_source_for(
    session: &TestSession,
    supplier: SupplierSetup,
    mode: &str,
) -> Result<(SupplierSetup, String, String)> {
    let input = supplier.supplier_profile("catalog-callback-supplier");
    configured_source_from_profile(session, supplier, mode, input)
}

pub(super) fn configured_recovery_source(session: &TestSession) -> Result<(SupplierSetup, String, String)> {
    let supplier =
        SupplierSetup::new_with_company(session, "IT-W29-CONNECTION-COMPANY", "集成恢复供应商结算公司")?;
    let mut input = supplier.supplier_profile("it-w29-connection-supplier");
    input["party_no"] = json!("IT-W29-CONNECTION-PARTY");
    input["supplier_no"] = json!("IT-W29-CONNECTION-SUPPLIER");
    input["legal_name"] = json!("集成恢复供应商");
    configured_source_from_profile(session, supplier, "healthy", input)
}

fn configured_source_from_profile(
    session: &TestSession,
    supplier: SupplierSetup,
    mode: &str,
    mut input: Value,
) -> Result<(SupplierSetup, String, String)> {
    input["capability_codes"] = json!(["physical", "api"]);
    input["capability_owners"] = json!([
        {"capability_code":"physical","owner_user_id":supplier.maintainer_id},
        {"capability_code":"api","owner_user_id":supplier.maintainer_id},
    ]);
    if mode == "purchase_orders" {
        input["bank_account"] = json!({"bank_name":"集成测试银行","account_number":"99900002345"});
    }
    let created = supplier.create_supplier(session, &input)?;
    let supplier_id = string(&created["data"], "supplier_id")?.to_owned();
    let endpoint = session.supplier_fixture_setup(mode, &supplier_id, &supplier.maintainer_id)?;
    let connection_id = string(&endpoint, "connection_id")?.to_owned();
    Ok((supplier, supplier_id, connection_id))
}

struct CatalogFixture {
    supplier: SupplierSetup,
    supplier_id: String,
    connection_id: String,
    sku_id: String,
    offering_id: String,
    catalog_id: String,
}

impl CatalogFixture {
    fn new(session: &TestSession) -> Result<Self> {
        let (supplier, supplier_id, connection_id) = configured_source(session, "catalog")?;
        let sku = super::offerings::sku_with_unit(session, &supplier, "CALLBACK", "30.00", "个")?;
        let sku_id = string(&sku, "id")?.to_owned();
        let offering = supplier.send(session, "POST", "/admin/supplier-offerings", Some(&json!({
            "sku_id":sku_id,"supplier_id":supplier_id,"supplier_product_code":PRODUCT,
            "supplier_sku_code":SPEC,"source_type":"API","source_connection_id":connection_id,
            "terms":{"dropship_supply_price_gross":"10.00","input_tax_rate":"0.13","valid_from":BUSINESS_DATE},
            "availability_status":"AVAILABLE","available_quantity":"5","change_reason":"预置原供应商报价",
            "idempotency_key":"seed-callback-api-offering"
        })), 200)?;
        let offering_id = string(&offering["data"], "offering_id")?.to_owned();
        let link = session.supplier_catalog_fixture(json!({"operation":"link","offering_id":offering_id,
            "sku_no":string(&sku,"sku_no")?,"product_id":string(&sku,"product_id")?}))?;
        let catalog_id = string(&link, "catalog_id")?.to_owned();
        Ok(Self { supplier, supplier_id, connection_id, sku_id, offering_id, catalog_id })
    }

    fn assert_prices(&self, session: &TestSession, price: u32, revision: u32) -> Result<()> {
        let connection = &self.connection_id;
        let catalog = self.supplier.send(
            session,
            "GET",
            &format!("/admin/supplier-api-connections/{connection}/catalog?page=1&page_size=10"),
            None,
            200,
        )?;
        let item = array(&catalog["data"], "items")?
            .iter()
            .find(|item| item["id"] == self.catalog_id)
            .ok_or("catalog item missing in authorized readback")?;
        check_price(item, "purchase_price", price)?;
        let offering = self.supplier.send(
            session,
            "GET",
            &format!("/admin/supplier-offerings/{}", self.offering_id),
            None,
            200,
        )?;
        let current = &offering["data"];
        expect_field(current, "current_revision_no", &json!(revision))?;
        check_price(current, "dropship_supply_price_gross", price)?;
        let sales = self.supplier.send(
            session,
            "GET",
            &format!("/admin/sku-revisions?sku_id={}&page=1&page_size=10", self.sku_id),
            None,
            200,
        )?;
        let [row] = array(&sales["data"], "items")? else {
            return Err("expected original company SKU pricing revision".into());
        };
        check_price(row, "sales_visible_price_gross", 30)
    }

    fn submit(
        &self,
        case: &Case,
        session: &TestSession,
        mut envelope: Value,
        claimed_price: &str,
    ) -> Result<String> {
        let old_status = session.supplier_fixture_status()?;
        let before = array(&old_status, "receipts")?;
        envelope["data"] = json!([{"product_id":PRODUCT,"spec_id":SPEC,"clearing_price":claimed_price}]);
        let path = bind_template(&case.url, &[("dangaoshushu_connection_id", &self.connection_id)])?;
        let body = serde_json::to_vec(&envelope)?;
        let result =
            session.send(&case.method, &path, &[("content-type", "application/json")], Some(&body))?;
        result.expect_status(&case.method, &path, case.expected_status)?;
        let result = result.json()?;
        expect_field(&result, "code", &json!(200))?;
        expect_field(&result, "message", &json!("success"))?;
        let after = session.supplier_fixture_status()?;
        let receipts = array(&after, "receipts")?;
        check(receipts.len() == before.len() + 1, "new signed notification should create one receipt")?;
        let receipt = receipts
            .iter()
            .find(|receipt| before.iter().all(|old| old["id"] != receipt["id"]))
            .ok_or("missing newly committed callback receipt")?;
        expect_field(receipt, "status", &json!("received"))?;
        expect_field(&receipt["hints"][0], "object_id", &json!(SPEC))?;
        Ok(string(receipt, "id")?.to_owned())
    }
}

fn check_price(row: &Value, field: &str, whole_yuan: u32) -> Result<()> {
    let actual = string(row, field)?;
    check(
        actual.parse::<f64>()? == f64::from(whole_yuan),
        &format!("expected {field}={whole_yuan:.2} yuan, got {actual}"),
    )
}

fn tick(session: &TestSession, price_cents: u32, fail: bool, due: bool) -> Result<()> {
    let result = session.supplier_catalog_fixture(
        json!({"operation":"tick","price_cents":price_cents,"fail":fail,"due":due}),
    )?;
    expect_field(&result, "processed", &json!(1))
}

fn receipt(session: &TestSession, id: &str) -> Result<Value> {
    let state = session.supplier_fixture_status()?;
    array(&state, "receipts")?
        .iter()
        .find(|row| row["id"] == id)
        .cloned()
        .ok_or_else(|| format!("missing callback receipt {id}").into())
}

pub(super) fn price(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = CatalogFixture::new(session)?;
    fixture.assert_prices(session, 10, 1)?;
    let payloads = session.supplier_fixture_status()?;
    let active = &payloads["callback_envelope"];
    let id = fixture.submit(case, session, active.clone(), "11.00")?;
    fixture.assert_prices(session, 10, 1)?;
    expect_field(&session.supplier_fixture_status()?, "callback_reads", &json!(0))?;
    if case.id == "TC_3470" {
        tick(session, 1200, true, false)?;
        let waiting = receipt(session, &id)?;
        expect_field(&waiting, "status", &json!("received"))?;
        string(&waiting, "error")?;
        check(!waiting["next_attempt_at"].is_null(), "temporarily failed callback has no retry time")?;
        fixture.assert_prices(session, 10, 1)?;
    }
    tick(session, 1200, false, case.id == "TC_3470")?;
    let applied = receipt(session, &id)?;
    expect_field(&applied, "status", &json!("applied"))?;
    expect_field(&applied, "error", &Value::Null)?;
    fixture.assert_prices(session, 12, 2)?;
    if case.id == "TC_3471" {
        let previous = &payloads["prior_callback_envelope"];
        check(
            previous["timestamp"].as_u64() < active["timestamp"].as_u64(),
            "second envelope must have been signed earlier",
        )?;
        let late = fixture.submit(case, session, previous.clone(), "9.00")?;
        fixture.assert_prices(session, 12, 2)?;
        tick(session, 1300, false, false)?;
        expect_field(&receipt(session, &late)?, "status", &json!("applied"))?;
        fixture.assert_prices(session, 13, 3)?;
    }
    Ok(())
}

pub(super) fn portal_api_readonly(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = CatalogFixture::new(session)?;
    super::portal::open_account(session, &fixture.supplier, &fixture.supplier_id)?;
    let login = super::portal::credentials(session, super::portal::PASSWORD)?;
    let token = super::portal::token(&login)?;
    let path = format!("/supplier-portal/offerings/{}", fixture.offering_id);
    let before = session.request("GET", &path, Some(token), None, 200)?;
    expect_field(&before["data"], "source_type", &json!("API"))?;
    let result = response(
        case,
        session,
        Some(token),
        &[
            ("portal_owned_api_offering_id", &fixture.offering_id),
            ("operation_key", "it-portal-api-readonly"),
        ],
    )?;
    error(&result, "PERMISSION_DENIED", None)?;
    let after = session.request("GET", &path, Some(token), None, 200)?;
    check(
        after["data"] == before["data"],
        "denied write changed the upstream offering viewed from the portal",
    )
}

pub(super) fn identity_review(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = CatalogFixture::new(session)?;
    let path = format!(
        "/admin/supplier-api-connections/{}/catalog/{}/identity-review",
        fixture.connection_id, fixture.catalog_id
    );
    let before = fixture.supplier.send(session, "GET", &path, None, 200)?;
    let source = &before["data"];
    expect_field(source, "item_id", &json!(fixture.catalog_id))?;
    expect_field(source, "company_sku_id", &json!(fixture.sku_id))?;
    expect_field(source, "source_specification", &json!("标准规格"))?;
    expect_field(source, "company_unit_code", &json!("IT-OFFER-UNIT-CALLBACK"))?;
    expect_field(source, "company_unit_name", &json!("个"))?;
    expect_field(source, "offering_version", &json!(1))?;
    expect_field(source, "requires_identity_review", &json!(false))?;
    let token = Some(fixture.supplier.admin.as_str());
    let mut vars = vec![
        ("connection_id", fixture.connection_id.as_str()),
        ("catalog_item_id", fixture.catalog_id.as_str()),
    ];
    if case.id == "TC_1347" {
        let result = response(case, session, token, &vars)?;
        return check(
            result["data"] == *source,
            "catalog review did not return the persisted offering and company SKU",
        );
    }
    let other = fixture.supplier.send(
        session,
        "POST",
        "/admin/unit-of-measures",
        Some(&json!({
            "unit_code":"IT-OTHER-IDENTITY-UNIT","name":"另一个基础单位","symbol":"箱","quantity_scale":0
        })),
        200,
    )?;
    vars.extend([
        ("operation_key", "it-catalog-unit-change"),
        ("sku_revision_id", string(source, "sku_revision_id")?),
        ("source_specification", string(source, "source_specification")?),
        ("other_unit_id", string(&other["data"], "id")?),
    ]);
    let mut request: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    // Linking the observed catalog item to its offering advances its version during setup.
    request["expected_version"] = source["item_version"].clone();
    let result = fixture.supplier.send(session, &case.method, &path, Some(&request), case.expected_status)?;
    error(&result, "INVALID_REQUEST", None)?;
    let after = fixture.supplier.send(session, "GET", &path, None, 200)?;
    check(after["data"] == *source, "denied unit change altered protected source identity")
}

fn send_notification(session: &TestSession, path: &str, bytes: &[u8]) -> Result<crate::client::HttpResponse> {
    session.send("POST", path, &[("content-type", "application/json")], Some(bytes))
}

fn expect_ack(result: &crate::client::HttpResponse, path: &str) -> Result<()> {
    result.expect_status("POST", path, 200)?;
    let result = result.json()?;
    expect_field(&result, "code", &json!(200))?;
    expect_field(&result, "message", &json!("success"))
}

pub(super) fn failed_receipt_store(case: &Case, session: &TestSession) -> Result<()> {
    let (_, _, connection_id) = configured_source(session, "callbacks")?;
    let path = bind_template(&case.url, &[("dangaoshushu_connection_id", &connection_id)])?;
    let mut notice = session.supplier_fixture_status()?["callback_envelope"].clone();
    notice["data"] = json!([{"product_id":PRODUCT,"spec_id":SPEC,"clearing_price":"15.00"}]);
    let body = serde_json::to_vec(&notice)?;
    session.supplier_catalog_fixture(json!({"operation":"receipt_store","fails":true}))?;
    let failed_post = send_notification(session, &path, &body);
    // Restore the lease collection validator even if the first request failed at the transport boundary.
    session.supplier_catalog_fixture(json!({"operation":"receipt_store","fails":false}))?;
    let result = failed_post?;
    result.expect_status("POST", &path, case.expected_status)?;
    let error_response = result.json()?;
    error(&error_response, "INTERNAL_ERROR", None)?;
    expect_field(&session.supplier_fixture_status()?, "receipts", &json!([]))?;
    expect_ack(&send_notification(session, &path, &body)?, &path)?;
    expect_ack(&send_notification(session, &path, &body)?, &path)?;
    let stored = session.supplier_fixture_status()?;
    let [receipt] = array(&stored, "receipts")? else {
        return Err("restored receipt storage must record exactly one replayed notification".into());
    };
    expect_field(receipt, "status", &json!("received"))
}

fn catalog_items(session: &TestSession, fixture: &SupplierSetup, connection: &str) -> Result<Vec<Value>> {
    let page = fixture.send(
        session,
        "GET",
        &format!("/admin/supplier-api-connections/{connection}/catalog?page=1&page_size=10"),
        None,
        200,
    )?;
    Ok(array(&page["data"], "items")?.to_vec())
}

fn read_item<'a>(items: &'a [Value], spec: &str) -> Result<&'a Value> {
    items
        .iter()
        .find(|item| item["spec_id"] == spec)
        .ok_or_else(|| format!("catalog fixture specification {spec} missing").into())
}

fn submit_product_notification(
    session: &TestSession,
    path: &str,
    use_prior_envelope: bool,
) -> Result<String> {
    let state = session.supplier_fixture_status()?;
    let received = array(&state, "receipts")?;
    let envelope = if use_prior_envelope { "prior_callback_envelope" } else { "callback_envelope" };
    let mut notice = state[envelope].clone();
    notice["id"] = json!(PRODUCT);
    if !path.ends_with("/product") {
        notice["type"] = json!("product");
    }
    let body = serde_json::to_vec(&notice)?;
    expect_ack(&send_notification(session, path, &body)?, path)?;
    let after = session.supplier_fixture_status()?;
    let added: Vec<_> = array(&after, "receipts")?
        .iter()
        .filter(|item| received.iter().all(|existing| existing["id"] != item["id"]))
        .collect();
    let [current] = added.as_slice() else {
        return Err("notification should add one receipt".into());
    };
    expect_field(current, "status", &json!("received"))?;
    Ok(string(current, "id")?.to_owned())
}

pub(super) fn refresh_purchase_source(session: &TestSession, connection_id: &str) -> Result<()> {
    let path = format!("/callbacks/dangaoshushu/{connection_id}/product");
    let receipt_id = submit_product_notification(session, &path, false)?;
    tick(session, 100, false, false)?;
    expect_field(&receipt(session, &receipt_id)?, "status", &json!("applied"))
}

pub(super) fn refresh_adopted_catalog_source(session: &TestSession, connection_id: &str) -> Result<()> {
    let path = format!("/callbacks/dangaoshushu/{connection_id}/product");
    let receipt_id = submit_product_notification(session, &path, false)?;
    session.supplier_catalog_fixture(
        json!({"operation":"vendor_catalog","attributes_updated":true,"unavailable":false,"city":2}),
    )?;
    tick(session, 1000, false, false)?;
    expect_field(&receipt(session, &receipt_id)?, "status", &json!("applied"))
}

pub(super) fn product_attributes(case: &Case, session: &TestSession) -> Result<()> {
    let (fixture, _, id) = configured_source(session, "catalog_variants")?;
    let path = bind_template(&case.url, &[("dangaoshushu_connection_id", &id)])?;
    let before = catalog_items(session, &fixture, &id)?;
    check(before.len() == 3, "test requires two variants and one unrelated supplier item")?;
    let receipt_id = submit_product_notification(session, &path, false)?;
    check(
        catalog_items(session, &fixture, &id)? == before,
        "notification changed product before consumption",
    )?;
    session.supplier_catalog_fixture(
        json!({"operation":"vendor_catalog","attributes_updated":true,"unavailable":false,"city":2}),
    )?;
    tick(session, 1000, false, false)?;
    expect_field(&receipt(session, &receipt_id)?, "status", &json!("applied"))?;
    let updated = catalog_items(session, &fixture, &id)?;
    for (spec, name) in [(SPEC, "补查标准规格"), ("spec-2", "补查加大规格")] {
        let item = read_item(&updated, spec)?;
        expect_field(item, "id", &read_item(&before, spec)?["id"])?;
        expect_field(item, "name", &json!("补查来源商品"))?;
        expect_field(item, "specification", &json!(name))?;
    }
    check(
        read_item(&updated, "spec-3")? == read_item(&before, "spec-3")?,
        "product notification changed an unrelated item on the same connection",
    )
}

pub(super) fn availability_or_regions(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = CatalogFixture::new(session)?;
    let path = bind_template(&case.url, &[("dangaoshushu_connection_id", &fixture.connection_id)])?;
    let offering_path = format!("/admin/supplier-offerings/{}", fixture.offering_id);
    if case.id == "TC_3475" {
        let before = fixture.supplier.send(session, "GET", &offering_path, None, 200)?;
        expect_field(&before["data"], "availability_status", &json!("AVAILABLE"))?;
        let receipt_id = submit_product_notification(session, &path, false)?;
        let paused = fixture.supplier.send(session, "GET", &offering_path, None, 200)?;
        check(before["data"] == paused["data"], "intake changed the offering before catalog consumption")?;
        session.supplier_catalog_fixture(
            json!({"operation":"vendor_catalog","attributes_updated":false,"unavailable":true,"city":2}),
        )?;
        tick(session, 1000, false, false)?;
        expect_field(&receipt(session, &receipt_id)?, "status", &json!("applied"))?;
        let updated = catalog_items(session, &fixture.supplier, &fixture.connection_id)?;
        expect_field(read_item(&updated, SPEC)?, "availability", &json!("UNAVAILABLE"))?;
        let current = fixture.supplier.send(session, "GET", &offering_path, None, 200)?;
        expect_field(&current["data"], "availability_status", &json!("UNAVAILABLE"))?;
        expect_field(&current["data"], "status", &before["data"]["status"])?;
        fixture.assert_prices(session, 10, 1)
    } else {
        let template = super::offerings::template(session, &fixture.supplier, &fixture.supplier_id, false)?;
        let template_id = string(&template, "id")?;
        fixture.supplier.send(
            session,
            "POST",
            "/admin/supplier-offerings/delivery-template",
            Some(&json!({"offering_ids":[fixture.offering_id],"template_id":template_id})),
            200,
        )?;
        session
            .supplier_catalog_fixture(json!({"operation":"seed_catalog_regions"}))
            .map_err(|error| format!("CSV_BLOCKED previous verified supplier region fixture: {error}"))?;
        let before = catalog_items(session, &fixture.supplier, &fixture.connection_id)?;
        expect_field(&read_item(&before, SPEC)?["source_service_regions"], "included", &json!(["110100"]))?;
        let initial_template = fixture.supplier.send(session, "GET", &offering_path, None, 200)?;
        expect_field(&initial_template["data"]["delivery_template"], "template_id", &json!(template_id))?;
        let template_list_path = format!("/admin/suppliers/{}/delivery-templates", fixture.supplier_id);
        let initial_list = fixture.supplier.send(session, "GET", &template_list_path, None, 200)?;
        let initial_version = array(&initial_list, "data")?
            .iter()
            .find(|row| row["id"] == template_id)
            .ok_or("manual delivery template was absent before the callback")?;
        expect_field(initial_version, "version", &template["version"])?;
        let receipt_id = submit_product_notification(session, &path, false)?;
        check(
            catalog_items(session, &fixture.supplier, &fixture.connection_id)? == before,
            "receiving city notification changed source regions before the worker ran",
        )?;
        session.supplier_catalog_fixture(
            json!({"operation":"vendor_catalog","attributes_updated":false,"unavailable":false,"city":3}),
        )?;
        tick(session, 1000, false, false)?;
        let result = receipt(session, &receipt_id)?;
        check(
            result["status"] == "applied",
            &format!("production cities consumer failed to apply the received notice: {result}"),
        )?;
        let updated = catalog_items(session, &fixture.supplier, &fixture.connection_id)?;
        expect_field(&read_item(&updated, SPEC)?["source_service_regions"], "included", &json!(["310100"]))?;
        let current_template = fixture.supplier.send(session, "GET", &offering_path, None, 200)?;
        expect_field(
            &current_template["data"],
            "delivery_template",
            &initial_template["data"]["delivery_template"],
        )?;
        let after_list = fixture.supplier.send(session, "GET", &template_list_path, None, 200)?;
        let current_version = array(&after_list, "data")?
            .iter()
            .find(|row| row["id"] == template_id)
            .ok_or("manual delivery template disappeared during source region refresh")?;
        expect_field(current_version, "version", &initial_version["version"])
    }
}

pub(super) fn updated_identity(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = CatalogFixture::new(session)?;
    let path = format!(
        "/admin/supplier-api-connections/{}/catalog/{}/identity-review",
        fixture.connection_id, fixture.catalog_id
    );
    let before = fixture.supplier.send(session, "GET", &path, None, 200)?;
    expect_field(&before["data"], "requires_identity_review", &json!(false))?;
    refresh_adopted_catalog_source(session, &fixture.connection_id)?;
    let changed = fixture.supplier.send(session, "GET", &path, None, 200)?;
    let source = &changed["data"];
    expect_field(source, "requires_identity_review", &json!(true))?;
    expect_field(source, "source_specification", &json!("补查标准规格"))?;
    expect_field(source, "company_sku_id", &before["data"]["company_sku_id"])?;
    let offering_version = if case.id == "TC_3152" {
        let template = super::offerings::template(session, &fixture.supplier, &fixture.supplier_id, false)?;
        fixture.supplier.send(
            session,
            "POST",
            "/admin/supplier-offerings/delivery-template",
            Some(&json!({
                "offering_ids":[fixture.offering_id],"template_id":template["id"]
            })),
            200,
        )?;
        let after = fixture.supplier.send(session, "GET", &path, None, 200)?;
        check(
            after["data"]["offering_version"].as_u64() > before["data"]["offering_version"].as_u64(),
            "assigning offering delivery terms should advance the offering lock version",
        )?;
        expect_field(&after["data"], "item_version", &source["item_version"])?;
        before["data"]["offering_version"].clone()
    } else {
        source["offering_version"].clone()
    };
    let vars = [
        ("connection_id", fixture.connection_id.as_str()),
        ("catalog_item_id", fixture.catalog_id.as_str()),
        ("operation_key", "it-verify-changed-supplier-identity"),
        ("sku_revision_id", string(source, "sku_revision_id")?),
        ("source_specification", string(source, "source_specification")?),
        ("unit_id", string(source, "company_unit_id")?),
    ];
    let target = bind_template(&case.url, &vars)?;
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    payload["expected_version"] = source["item_version"].clone();
    payload["expected_offering_version"] = offering_version;
    let result =
        fixture.supplier.send(session, &case.method, &target, Some(&payload), case.expected_status)?;
    let current = fixture.supplier.send(session, "GET", &path, None, 200)?;
    expect_field(&current["data"], "company_sku_id", &source["company_sku_id"])?;
    if case.id == "TC_3152" {
        error(&result, "CONFLICT", None)?;
        expect_field(&current["data"], "item_version", &source["item_version"])?;
        expect_field(&current["data"], "requires_identity_review", &json!(true))
    } else {
        expect_field(&result, "success", &json!(true))?;
        expect_field(&current["data"], "requires_identity_review", &json!(false))?;
        expect_field(&current["data"], "company_unit_id", &source["company_unit_id"])
    }
}
