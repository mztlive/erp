use serde_json::{Value, json};

use super::products::{Inputs, ProductRead};
use super::{Admin, customer, one, text};
use crate::cases::commerce::selection::{SELECTION_PASSWORD, publish_for_customer};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{bind_template, expect_field};

const POOL: &str = "/admin/sellable-skus";
const SKU: &str = "IT-SALES-POOL-SKU";
const DATE: &str = "2026-01-01";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    customer::enroll_admin(&admin)?;
    match case.id.as_str() {
        "TC_311" => verify_supplier_details(case, &admin),
        "TC_1907" => verify_bulk_range(case, &admin),
        "TC_1918" => verify_region(case, &admin),
        "TC_3488" => verify_public_selection(case, &admin),
        _ => Err(format!("unmapped sellable SKU case {}", case.id).into()),
    }
}

fn verify_public_selection(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let sku = seed_three_supplier_product(admin)?;
    let customer = customer::create_profile(admin, false)?;
    let pool = admin.get(&format!("{POOL}?q={SKU}&page=1&page_size=10"))?;
    let internal = one(&pool, 10)?;
    expect_field(internal, "supplier_codes", &json!(["SUP-A", "SUP-B"]))?;
    expect_field(internal, "sales_visible_price_gross", &json!("129.00"))?;
    let token = publish_for_customer(
        admin.session,
        &admin.token,
        text(&customer, "customer_id")?,
        text(&sku, "id")?,
    )?;
    let path = bind_template(&case.url, &[("selection_link_token", &token)])?;
    let unlocked = admin.session.request(
        "POST",
        &format!("{path}/unlock"),
        None,
        Some(&json!({"password": SELECTION_PASSWORD})),
        200,
    )?;
    let access = text(&unlocked["data"], "access_token")?;
    let response = admin.session.send(&case.method, &path, &[("x-selection-access", access)], None)?;
    response.expect_status(&case.method, &path, case.expected_status)?;
    let body = response.json()?;
    expect_field(&body, "success", &json!(true))?;
    let Some([item]) = body["data"]["items"].as_array().map(Vec::as_slice) else {
        return Err("published selection did not contain exactly one SKU card".into());
    };
    expect_field(item, "name", &json!("供应商编号验证商品"))?;
    expect_field(item, "price", &json!("129.00"))?;
    verify_public_fields(&body)
}

fn verify_public_fields(node: &Value) -> Result<()> {
    match node {
        Value::Object(fields) => {
            for (key, child) in fields {
                if matches!(
                    key.as_str(),
                    "sales_visible_price_gross"
                        | "bulk_price_gross"
                        | "market_price"
                        | "bulk_min_quantity"
                        | "supplier_codes"
                        | "supplier_id"
                        | "supplier_ids"
                        | "dropship_supply_price_gross"
                        | "bulk_supply_price_gross"
                        | "input_tax_rate"
                ) {
                    return Err(format!("public selection leaked internal key {key}").into());
                }
                verify_public_fields(child)?;
            }
        },
        Value::Array(items) => {
            for item in items {
                verify_public_fields(item)?;
            }
        },
        Value::String(value) if ["SUP-A", "SUP-B", "SUP-C"].iter().any(|code| value.contains(code)) => {
            return Err("public selection leaked a supplier code value".into());
        },
        _ => {},
    }
    Ok(())
}

fn active_sku(
    admin: &Admin<'_>,
    input: &Inputs,
    name: &str,
    code: &str,
    dropship: &str,
    bulk: &str,
) -> Result<Value> {
    let created = input.create_priced(admin, name, code, dropship, bulk)?;
    let sku = ProductRead::load(admin, text(&created, "id")?)?.sku;
    admin.send(
        "PUT",
        &format!("/admin/skus/{}/listing-status", text(&sku, "id")?),
        &json!({"version": sku["version"], "listing_status": "listed"}),
    )?;
    Ok(sku)
}

pub(super) fn seed_three_supplier_product(admin: &Admin<'_>) -> Result<Value> {
    let input = Inputs::create(admin, "PHYSICAL")?;
    let sku = active_sku(admin, &input, "供应商编号验证商品", SKU, "129.00", "119.00")?;
    let company = company(admin)?;
    for (code, valid_to) in [("SUP-B", None), ("SUP-A", None), ("SUP-C", Some("2026-02-01"))] {
        let supplier = supplier(admin, code, text(&company, "id")?)?;
        offering(admin, &supplier, &sku, valid_to, None)?;
    }
    Ok(sku)
}

fn verify_supplier_details(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let sku = seed_three_supplier_product(admin)?;
    let sales = admin.with_permissions(&["sellable_sku:list"])?;
    let vars = [("sellable_sku_no", SKU)];
    let first = sales.case(case, &vars, &[])?;
    let second = sales.case(case, &vars, &[])?;
    let first = one(&first["data"], 10)?;
    let second = one(&second["data"], 10)?;
    if first != second {
        return Err("successive reads of the sellable SKU disagreed".into());
    }
    expect_field(first, "sku_id", &sku["id"])?;
    expect_field(first, "supplier_codes", &json!(["SUP-A", "SUP-B"]))?;
    for (field, amount) in [
        ("sales_visible_price_gross", "129.00"),
        ("bulk_price_gross", "119.00"),
        ("market_price", "159.00"),
        ("bulk_min_quantity", "10"),
    ] {
        expect_field(first, field, &json!(amount))?;
    }
    for key in [
        "supplier_ids",
        "supplier_id",
        "dropship_supply_price_gross",
        "bulk_supply_price_gross",
        "input_tax_rate",
        "bulk_minimum_order_quantity",
    ] {
        if first.get(key).is_some() {
            return Err(format!("sales pool leaked supplier-internal field {key}").into());
        }
    }
    Ok(())
}

fn verify_bulk_range(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let input = Inputs::create(admin, "PHYSICAL")?;
    let included = active_sku(admin, &input, "a 商品集采价在区间内", "IT-POOL-BULK-IN", "60.00", "19.00")?;
    let excluded = active_sku(admin, &input, "b 商品仅代发价在区间内", "IT-POOL-DROP-IN", "20.00", "90.00")?;
    let company = company(admin)?;
    let supplier = supplier(admin, "SUP-PRICE", text(&company, "id")?)?;
    for sku in [&included, &excluded] {
        offering(admin, &supplier, sku, None, None)?;
    }
    let before = admin.get(&format!("{POOL}?page=1&page_size=10"))?;
    expect_field(&before, "total", &json!(2))?;
    let response = admin.case(case, &[], &[])?;
    let row = one(&response["data"], 10)?;
    expect_field(row, "sku_id", &included["id"])?;
    expect_field(row, "bulk_price_gross", &json!("19.00"))?;
    expect_field(row, "sales_visible_price_gross", &json!("60.00"))
}

fn verify_region(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let input = Inputs::create(admin, "PHYSICAL")?;
    let included = active_sku(admin, &input, "地区部分可配送商品", "IT-POOL-REGION-IN", "29.00", "19.00")?;
    let excluded = active_sku(admin, &input, "地区完全不可配送商品", "IT-POOL-REGION-OUT", "29.00", "19.00")?;
    let company = company(admin)?;
    let supplier = supplier(admin, "SUP-REGION", text(&company, "id")?)?;
    let supplier_id = text(&supplier, "supplier_id")?;
    let path = format!("/admin/suppliers/{supplier_id}/delivery-templates");
    let partial = admin.send("POST", &path, &json!({
        "name": "仅一处地区集采运费另计", "is_default": false,
        "dropship": {"default_term": "NOT_DELIVERABLE"},
        "bulk": {"default_term": "NOT_DELIVERABLE", "rules": [{"region_code": "440305", "term": "FREIGHT_EXTRA"}]}
    }))?;
    let unavailable = admin.send(
        "POST",
        &path,
        &json!({
            "name": "所有区域不配送", "is_default": false,
            "dropship": {"default_term": "NOT_DELIVERABLE"}, "bulk": {"default_term": "NOT_DELIVERABLE"}
        }),
    )?;
    offering(admin, &supplier, &included, None, Some(text(&partial, "id")?))?;
    offering(admin, &supplier, &excluded, None, Some(text(&unavailable, "id")?))?;
    let before = admin.get(&format!("{POOL}?page=1&page_size=10"))?;
    expect_field(&before, "total", &json!(2))?;
    admin.session.tick_delivery_coverage()?;
    let sales = admin.with_permissions(&["sellable_sku:list"])?;
    let response = sales.case(case, &[], &[])?;
    let item = one(&response["data"], 10)?;
    expect_field(item, "sku_id", &included["id"])?;
    expect_field(item, "delivery_freight_extra", &json!(true))
}

fn company(admin: &Admin<'_>) -> Result<Value> {
    admin.send(
        "POST",
        "/admin/companies",
        &json!({"party_no": "IT-POOL-COMPANY", "legal_name": "商品池测试结算公司", "status": "active"}),
    )
}

fn supplier(admin: &Admin<'_>, code: &str, company_id: &str) -> Result<Value> {
    let account = admin.get("/account/profile")?;
    admin.send("POST", "/admin/supplier-profiles", &json!({
        "idempotency_key": format!("it-pool-supplier-{code}"), "party_no": format!("IT-POOL-PARTY-{code}"), "supplier_no": code,
        "legal_name": format!("商品池测试供应商 {code}"), "settlement_mode": "monthly", "reconciliation_cycle": "monthly",
        "payment_term_snapshot": "PERIOD_MONTH_15", "invoice_type": "vat_special", "invoice_tax_rate": "0.13",
        "signing_entity_party_id": company_id, "payment_entity_party_id": company_id, "maintainer_user_id": account["userid"],
        "capability_codes": ["physical"], "qualifications": [], "capability_owners": [{"capability_code": "physical", "owner_user_id": account["userid"]}],
        "effective_from": DATE, "change_reason": "商品池测试",
    }))
}

fn offering(
    admin: &Admin<'_>,
    supplier: &Value,
    sku: &Value,
    valid_to: Option<&str>,
    delivery_template: Option<&str>,
) -> Result<()> {
    let sku_id = text(sku, "id")?;
    let supplier_id = text(supplier, "supplier_id")?;
    admin.send("POST", "/admin/supplier-offerings", &json!({
        "sku_id": sku_id, "supplier_id": supplier_id, "supplier_sku_code": sku["sku_no"], "source_type": "MANUAL",
        "terms": {"dropship_supply_price_gross": "15.00", "bulk_supply_price_gross": "12.00", "input_tax_rate": "0.13",
            "bulk_minimum_order_quantity": "10", "valid_from": DATE, "valid_to": valid_to},
        "delivery_template_id": delivery_template, "availability_status": "AVAILABLE", "available_quantity": "120",
        "change_reason": "商品池测试", "idempotency_key": format!("it-pool-offer-{sku_id}-{supplier_id}"),
    }))?;
    Ok(())
}
