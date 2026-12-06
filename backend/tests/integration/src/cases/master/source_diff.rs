use serde_json::{Value, json};

use super::{Admin, error, number, one, page, text};
use crate::cases::supplier::{real_adoption_source, refresh_adopted_catalog_source};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{bind_template, expect_field};

const COMPANY_NAME: &str = "公司保留的商品名称";
const SUPPLIER_NAME: &str = "补查来源商品";
const PRICE: &str = "38.25";
const KEY: &str = "integration-product-source-decision";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let source = real_adoption_source(session)?;
    let admin = Admin::login(session)?;
    let product_id = source.product_id.as_str();
    let sku_id = source.sku_id.as_str();
    let product = format!("/admin/products/{product_id}");
    let diff = format!("{product}/source-diff");
    let before = admin.get(&diff)?;
    expect_field(&before["source"], "catalog_item_id", &json!(source.catalog_id))?;
    expect_field(&before["source"], "connection_id", &json!(source.connection_id))?;
    revise_company_product(&admin, &product, product_id, sku_id)?;
    let comparison = admin.get(&diff)?;
    let stale = number(&comparison, "source_version")?;
    expect_field(&presentation_price(&admin, &product, sku_id)?, "sales_visible_price_gross", &json!(PRICE))?;
    refresh_adopted_catalog_source(session, &source.connection_id)?;
    let pending = admin.get(&diff)?;
    expect_field(&pending, "product_id", &json!(product_id))?;
    let source_revision = number(&pending, "source_version")?;
    if source_revision <= stale {
        return Err(format!("updated source observation did not advance version {stale}: {pending}").into());
    }
    verify_name_diff(&pending)?;
    expect_field(&admin.get(&product)?, "name", &json!(COMPANY_NAME))?;
    expect_field(&presentation_price(&admin, &product, sku_id)?, "sales_visible_price_gross", &json!(PRICE))?;
    if case.id == "TC_1916" {
        let response = admin.case(case, &[("product_id", product_id)], &[])?;
        verify_name_diff(&response["data"])?;
        return expect_field(&response["data"], "source_version", &pending["source_version"]);
    }

    let next = format!("{diff}/resolve");
    let payload = decision_payload(case, product_id, sku_id, &pending, stale)?;
    let before_product = admin.get(&product)?;
    let before_sku = current_sku(&admin, &product)?;
    let before_versions = revisions(&admin, product_id)?;
    let first = match case.id.as_str() {
        "TC_1924" | "TC_1925" => {
            let mut initial = payload.clone();
            initial["decisions"][0]["action"] = json!("ADOPT");
            Some(admin.send("POST", &next, &initial)?)
        },
        _ => None,
    };
    let saved = admin.get(&diff)?;
    let saved_product = admin.get(&product)?;
    let saved_sku = current_sku(&admin, &product)?;
    let saved_versions = revisions(&admin, product_id)?;
    let response = admin.request(&case.method, &next, Some(&payload), case.expected_status)?;
    match case.id.as_str() {
        "TC_324" => {
            let resolved = &response["data"];
            let latest = admin.get(&diff)?;
            expect_field(resolved, "source_version", &latest["source_version"])?;
            expect_field(resolved, "pending_count", &latest["pending_count"])?;
            verify_resolved(
                &admin,
                &product,
                product_id,
                &pending,
                &before_product,
                &before_versions,
                &latest,
            )
        },
        "TC_1917" => {
            error(&response, "CONFLICT", None)?;
            unchanged(&pending, &admin.get(&diff)?, "stale source confirmation changed pending differences")?;
            unchanged(
                &before_product,
                &admin.get(&product)?,
                "stale source confirmation changed the product",
            )?;
            unchanged(
                &before_sku,
                &current_sku(&admin, &product)?,
                "stale source confirmation changed the SKU",
            )?;
            unchanged(
                &before_versions,
                &revisions(&admin, product_id)?,
                "stale source confirmation added a revision",
            )
        },
        "TC_1924" | "TC_1925" => {
            let first = first.ok_or("missing accepted original source confirmation")?;
            expect_field(&first, "source_version", &saved["source_version"])?;
            verify_resolved(
                &admin,
                &product,
                product_id,
                &pending,
                &before_product,
                &before_versions,
                &saved,
            )?;
            if case.id == "TC_1924" {
                unchanged(&first, &response["data"], "identical command did not replay the first receipt")?;
            } else {
                error(&response, "CONFLICT", None)?;
            }
            unchanged(&saved, &admin.get(&diff)?, "replaying a source decision changed source state")?;
            unchanged(
                &saved_product,
                &admin.get(&product)?,
                "replaying a source decision changed the product",
            )?;
            unchanged(
                &saved_sku,
                &current_sku(&admin, &product)?,
                "replaying a source decision changed the SKU",
            )?;
            unchanged(
                &saved_versions,
                &revisions(&admin, product_id)?,
                "replaying a source decision added another revision",
            )?;
            expect_field(
                &presentation_price(&admin, &product, sku_id)?,
                "sales_visible_price_gross",
                &json!(PRICE),
            )
        },
        _ => Err(format!("unmapped supplier product difference case {}", case.id).into()),
    }
}

fn revise_company_product(admin: &Admin<'_>, path: &str, product_id: &str, sku_id: &str) -> Result<()> {
    let current = admin.get(path)?;
    let sku = current_sku(admin, path)?;
    expect_field(&sku, "id", &json!(sku_id))?;
    expect_field(&sku, "specification_signature", &json!("规格=标准规格"))?;
    let history = revisions(admin, product_id)?;
    let prior = page(&history, 1, 20)?
        .iter()
        .find(|row| row["id"] == current["current_revision_id"])
        .ok_or("current product revision missing")?;
    admin.send("PUT", path, &json!({
        "version": current["version"], "name": COMPANY_NAME,
        "category_id": current["category_id"], "brand_id": current["brand_id"], "status": current["status"],
        "effective_from": text(prior, "effective_from")?, "skus": [{
            "sku_id": sku_id, "expected_sku_revision_id": sku["current_revision_id"],
            "sku_no": sku["sku_no"], "name": sku["name"], "base_unit_id": sku["base_unit_id"],
            "spec_entries": [{"attribute_code": "规格", "attribute_value_code": "标准规格"}],
            "sales_visible_price_gross": PRICE
        }]
    }))?;
    Ok(())
}

fn current_sku(admin: &Admin<'_>, path: &str) -> Result<Value> {
    let list = admin.get(&format!("{path}/skus"))?;
    Ok(one(&list, 100)?.clone())
}

fn presentation_price(admin: &Admin<'_>, product: &str, sku_id: &str) -> Result<Value> {
    let current = current_sku(admin, product)?;
    let list = admin.get(&format!("/admin/sku-revisions?sku_id={sku_id}&page=1&page_size=20"))?;
    let revision = page(&list, 1, 20)?
        .iter()
        .find(|revision| revision["id"] == current["current_revision_id"])
        .ok_or("current company SKU revision is missing")?;
    Ok(revision.clone())
}

fn revisions(admin: &Admin<'_>, id: &str) -> Result<Value> {
    admin.get(&format!("/admin/product-revisions?product_id={id}&page=1&page_size=20"))
}

fn verify_name_diff(diff: &Value) -> Result<()> {
    let fields = diff["fields"].as_array().ok_or("pending difference fields missing")?;
    let row = fields
        .iter()
        .find(|row| row["field"] == "NAME")
        .ok_or_else(|| format!("source refresh did not create a product-name difference: {diff}"))?;
    expect_field(row, "company", &json!({"type": "TEXT", "value": COMPANY_NAME}))?;
    expect_field(row, "supplier", &json!({"type": "TEXT", "value": SUPPLIER_NAME}))
}

fn decision_payload(case: &Case, product: &str, sku: &str, current: &Value, stale: u64) -> Result<Value> {
    let raw = bind_template(
        &case.payload,
        &[
            ("idempotency_key", KEY),
            ("product_id", product),
            ("sku_id", sku),
            ("stale_source_version", &stale.to_string()),
        ],
    )?;
    let mut result: Value = serde_json::from_str(&raw)?;
    // The live initial adoption and refresh issue observable revisions. Use their CAS values
    // for the same documented ADOPT/KEEP request against this isolated product.
    result["expected_product_version"] = current["product_version"].clone();
    result["expected_source_version"] =
        if case.id == "TC_1917" { json!(stale) } else { current["source_version"].clone() };
    result["expected_sku_versions"][sku] = current["sku_versions"][sku].clone();
    Ok(result)
}

fn verify_resolved(
    admin: &Admin<'_>,
    path: &str,
    id: &str,
    pending: &Value,
    prior: &Value,
    prior_versions: &Value,
    resolved: &Value,
) -> Result<()> {
    if resolved["fields"]
        .as_array()
        .ok_or("resolved source has no field list")?
        .iter()
        .any(|field| field["field"] == "NAME")
    {
        return Err(format!("confirmed NAME difference remained pending: {resolved}").into());
    }
    if number(resolved, "source_version")? <= number(pending, "source_version")? {
        return Err("source decision did not advance the source revision".into());
    }
    let product = admin.get(path)?;
    expect_field(&product, "name", &json!(SUPPLIER_NAME))?;
    if product["current_revision_id"] == prior["current_revision_id"] {
        return Err("adopting the supplier name did not create a product revision".into());
    }
    expect_field(&revisions(admin, id)?, "total", &json!(number(prior_versions, "total")? + 1))
}

fn unchanged(before: &Value, after: &Value, reason: &str) -> Result<()> {
    if after != before {
        return Err(format!("{reason}: expected {before}, observed {after}").into());
    }
    Ok(())
}
