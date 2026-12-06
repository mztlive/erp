use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{bind_template, expect_field};

use super::fixtures::CommerceFixture;
use super::{array, assert_empty_page, documented_request, request, text, version};

const CREATE_KEY: &str = "it-commerce-booklet-create";
const BOOKLETS: &str = "/admin/sales-selection-booklets";
pub const SELECTION_PASSWORD: &str = "TestSelection2026!";

pub fn publish_for_customer(
    session: &TestSession,
    bearer: &str,
    customer_id: &str,
    sku_id: &str,
) -> Result<String> {
    let created = super::data_request(
        session,
        "POST",
        BOOKLETS,
        bearer,
        Some(&json!({
            "idempotency_key": CREATE_KEY, "customer_id": customer_id, "form": "SINGLE_SKU",
            "access_password": SELECTION_PASSWORD, "pool_source_kind": "SELECTION", "sku_ids": [sku_id],
        })),
    )?;
    let id = text(&created, "id")?;
    session.tick_sales_selection()?;
    let path = format!("{BOOKLETS}/{id}");
    let before = super::data_request(session, "GET", &path, bearer, None)?;
    expect_field(&before, "status", &json!("PENDING_PUBLISH"))?;
    super::data_request(
        session,
        "POST",
        &format!("{path}/publish"),
        bearer,
        Some(&json!({
            "idempotency_key": "it-commerce-publish-fixture", "expected_version": version(&before)?,
            "batch_id": text(&before, "batch_id")?,
        })),
    )?;
    let link = super::data_request(session, "GET", &format!("{path}/link"), bearer, None)?;
    text(&link, "public_path")?
        .strip_prefix("/s/")
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "published selection did not provide a relative link".into())
}

pub(super) fn booklets(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = CommerceFixture::new(session)?;
    if case.id == "TC_1180" {
        let response =
            documented_request(session, case, &fixture.token, &[("customer_id", &fixture.customer_id)])?;
        let data = &response["data"];
        text(data, "scope_version")?;
        return assert_empty_page(&data["page"], 10);
    }
    let sku = fixture.product()?;
    let sku_id = text(&sku, "id")?;
    let creation_vars = [
        ("customer_id", fixture.customer_id.as_str()),
        ("sellable_sku_id", sku_id),
        ("idempotency_key", CREATE_KEY),
    ];
    let payload = json!({
        "idempotency_key": CREATE_KEY, "customer_id": fixture.customer_id, "form": "SINGLE_SKU",
        "access_password": "TestSelection2026!", "pool_source_kind": "SELECTION", "sku_ids": [sku_id],
    });
    if matches!(case.id.as_str(), "TC_1185" | "TC_1188") {
        let response = documented_request(session, case, &fixture.token, &creation_vars)?;
        return assert_created(&response["data"], &fixture, sku_id);
    }
    let created = fixture.request("POST", BOOKLETS, Some(&payload))?;
    assert_created(&created, &fixture, sku_id)?;
    let id = text(&created, "id")?;
    let detail_path = format!("{BOOKLETS}/{id}");
    if needs_prepared_booklet(&case.id) {
        session.tick_sales_selection()?;
    }
    let before = fixture.request("GET", &detail_path, None)?;
    let old_version = version(&before)?;
    let exact_version = old_version.to_string();
    let detail_vars = [("selection_booklet_id", id), ("expected_version", exact_version.as_str())];
    match case.id.as_str() {
        "TC_1183" | "TC_1187" => {
            let result = documented_request(session, case, &fixture.token, &creation_vars)?;
            let data = &result["data"];
            text(data, "scope_version")?;
            let page = &data["page"];
            expect_field(page, "page", &json!(1))?;
            expect_field(page, "page_size", &json!(10))?;
            expect_field(page, "total", &json!(1))?;
            let [row] = array(page, "items")? else {
                return Err("expected one customer's selection booklet".into());
            };
            expect_field(row, "id", &json!(id))?;
            expect_field(row, "customer_id", &json!(fixture.customer_id))
        },
        "TC_1195" | "TC_1218" => {
            let result = documented_request(session, case, &fixture.token, &detail_vars)?;
            let data = &result["data"];
            for field in
                ["id", "version", "customer_id", "status", "batch_id", "prepare_stage", "link_revoked"]
            {
                expect_field(data, field, &before[field])?;
            }
            array(data, "items")?;
            Ok(())
        },
        "TC_2980" => {
            let replay = documented_request(session, case, &fixture.token, &creation_vars)?;
            let data = &replay["data"];
            expect_field(data, "id", &json!(id))?;
            expect_field(data, "version", &json!(old_version))?;
            expect_field(data, "prepare_stage", &before["prepare_stage"])?;
            let list = fixture.request(
                "GET",
                &format!("{BOOKLETS}?page=1&page_size=10&customer_id={}", fixture.customer_id),
                None,
            )?;
            expect_field(&list["page"], "total", &json!(1))?;
            let after = fixture.request("GET", &detail_path, None)?;
            expect_field(&after, "version", &before["version"])
        },
        "TC_1189" | "TC_1191" | "TC_2985" => {
            expect_field(&before, "status", &json!("PENDING_PUBLISH"))?;
            let party = fixture.request("POST", "/admin/parties", Some(&json!({
                "party_no": "IT-COMMERCE-COPY-PARTY", "legal_name": "集成测试目标客户", "change_reason": "新建",
            })))?;
            let target = fixture.request(
                "POST",
                "/admin/customers",
                Some(&json!({
                    "party_id": party["id"], "customer_no": "IT-COMMERCE-COPY-CUSTOMER",
                    "valid_from": "2026-01-01", "change_reason": "商务集成测试建档",
                })),
            )?;
            let customer_id = text(&target, "id")?;
            let all_vars = [
                detail_vars[0],
                detail_vars[1],
                ("customer_id", customer_id),
                ("target_customer_id", customer_id),
                ("idempotency_key", "it-commerce-booklet-copy"),
            ];
            let path = bind_template(&case.url, &all_vars)?;
            let mut body: Value = serde_json::from_str(&bind_template(&case.payload, &all_vars)?)?;
            body["expected_version"] = json!(old_version);
            let result =
                request(session, &case.method, &path, &fixture.token, Some(&body), case.expected_status)?;
            let copy = &result["data"];
            if text(copy, "id")? == id {
                return Err("copied selection booklet reused the source ID".into());
            }
            expect_field(copy, "customer_id", &json!(customer_id))?;
            for field in ["form", "pool_source_kind", "sku_ids", "tiers"] {
                expect_field(copy, field, &before[field])?;
            }
            let after = fixture.request("GET", &detail_path, None)?;
            expect_field(&after, "version", &json!(old_version))?;
            expect_field(&after, "status", &before["status"])
        },
        "TC_2982" => {
            let result = documented_request(session, case, &fixture.token, &detail_vars)?;
            expect_field(&result, "code", &json!("NOT_FOUND"))?;
            expect_field(&result, "data", &Value::Null)
        },
        "TC_1196" | "TC_1219" | "TC_1215" | "TC_1230" | "TC_1202" | "TC_1222" | "TC_1203" => {
            prepared_lifecycle(case, &fixture, id, &before)
        },
        "TC_1205" | "TC_1206" | "TC_1217" | "TC_1223" | "TC_1224" | "TC_1231" | "TC_1233" | "TC_1236"
        | "TC_1237" | "TC_1252" => published_booklet(case, &fixture, id, &before),
        _ => Err(format!("unknown booklet scenario {}", case.id).into()),
    }
}

fn needs_prepared_booklet(case_id: &str) -> bool {
    matches!(
        case_id,
        "TC_1189"
            | "TC_1191"
            | "TC_2985"
            | "TC_1196"
            | "TC_1219"
            | "TC_1215"
            | "TC_1230"
            | "TC_1202"
            | "TC_1222"
            | "TC_1203"
            | "TC_1205"
            | "TC_1206"
            | "TC_1217"
            | "TC_1223"
            | "TC_1224"
            | "TC_1231"
            | "TC_1233"
            | "TC_1236"
            | "TC_1237"
            | "TC_1252"
    )
}

fn prepared_lifecycle(case: &Case, fixture: &CommerceFixture<'_>, id: &str, before: &Value) -> Result<()> {
    expect_field(before, "status", &json!("PENDING_PUBLISH"))?;
    let before_version = version(before)?;
    let expected_version = before_version.to_string();
    let batch_id = text(before, "batch_id")?;
    let variables = [
        ("selection_booklet_id", id),
        ("expected_version", expected_version.as_str()),
        ("idempotency_key", "it-change-prepared-booklet"),
        ("selection_prepare_batch_id", batch_id),
    ];
    let path = bind_template(&case.url, &variables)?;
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &variables)?)?;
    payload["expected_version"] = json!(before_version);
    let response =
        request(fixture.session, &case.method, &path, &fixture.token, Some(&payload), case.expected_status)?;
    let detail = fixture.request("GET", &format!("{BOOKLETS}/{id}"), None)?;
    if case.id == "TC_1203" {
        expect_field(&response, "code", &json!("INVALID_REQUEST"))?;
        if !text(&response, "errorMessage")?.contains("重新预览") {
            return Err(
                "missing confirmation should instruct the caller to preview the prepared batch".into()
            );
        }
        for field in ["status", "version", "batch_id", "items"] {
            expect_field(&detail, field, &before[field])?;
        }
        return Ok(());
    }
    let expected_status = match case.id.as_str() {
        "TC_1196" | "TC_1219" => "PREPARING",
        "TC_1215" | "TC_1230" => "VOIDED",
        "TC_1202" | "TC_1222" => "PUBLISHED",
        _ => return Err("unknown prepared selection transition".into()),
    };
    let result = &response["data"];
    expect_field(result, "id", &json!(id))?;
    expect_field(result, "status", &json!(expected_status))?;
    expect_field(&detail, "status", &result["status"])?;
    expect_field(&detail, "version", &result["version"])?;
    if version(result)? <= before_version {
        return Err("selection booklet version did not advance".into());
    }
    if expected_status == "PREPARING" {
        expect_field(result, "prepare_stage", &json!("QUEUED"))?;
    }
    if expected_status == "PUBLISHED" {
        expect_field(result, "public_url", &Value::Null)?;
        expect_field(result, "public_path", &Value::Null)?;
        let link = fixture.request("GET", &format!("{BOOKLETS}/{id}/link"), None)?;
        let public_path = text(&link, "public_path")?;
        if !public_path.starts_with("/s/") || public_path.len() <= 3 {
            return Err("published booklet did not provide a relative /s/ link".into());
        }
        expect_field(&link, "public_url", &json!(public_path))?;
    }
    Ok(())
}

fn assert_created(data: &Value, fixture: &CommerceFixture<'_>, sku_id: &str) -> Result<()> {
    let id = text(data, "id")?;
    expect_field(data, "book_id", &json!(id))?;
    version(data)?;
    expect_field(data, "customer_id", &json!(fixture.customer_id))?;
    expect_field(data, "status", &json!("PREPARING"))?;
    expect_field(data, "prepare_stage", &json!("QUEUED"))?;
    expect_field(data, "form", &json!("SINGLE_SKU"))?;
    expect_field(data, "sku_ids", &json!([sku_id]))
}

fn published_booklet(case: &Case, fixture: &CommerceFixture<'_>, id: &str, before: &Value) -> Result<()> {
    expect_field(before, "status", &json!("PENDING_PUBLISH"))?;
    let published = fixture.request(
        "POST",
        &format!("{BOOKLETS}/{id}/publish"),
        Some(&json!({
            "idempotency_key": "it-commerce-publish-fixture", "expected_version": version(before)?,
            "batch_id": text(before, "batch_id")?,
        })),
    )?;
    expect_field(&published, "status", &json!("PUBLISHED"))?;
    let link = fixture.request("GET", &format!("{BOOKLETS}/{id}/link"), None)?;
    let public_path = text(&link, "public_path")?;
    let public_token = public_path
        .strip_prefix("/s/")
        .filter(|token| !token.is_empty())
        .ok_or("published selection did not provide a relative link")?;
    let variables = [("selection_booklet_id", id), ("selection_link_token", public_token)];
    if matches!(case.id.as_str(), "TC_1205" | "TC_1206" | "TC_1217" | "TC_1223" | "TC_1224" | "TC_1231") {
        let result = documented_request(fixture.session, case, &fixture.token, &variables)?;
        let data = &result["data"];
        if matches!(case.id.as_str(), "TC_1217" | "TC_1231") {
            expect_field(data, "book_id", &json!(id))?;
            if data["expected_version"].as_u64().is_none() {
                return Err("missing selection session version".into());
            }
            expect_field(data, "selections", &json!([]))?;
            expect_field(data, "total_amount", &Value::Null)?;
        } else {
            expect_field(data, "public_path", &json!(public_path))?;
            expect_field(data, "public_url", &json!(public_path))?;
            if matches!(case.id.as_str(), "TC_1206" | "TC_1224") {
                expect_field(data, "id", &json!(id))?;
                expect_field(data, "status", &json!("PUBLISHED"))?;
            }
        }
        return Ok(());
    }
    let path = bind_template(&case.url, &variables)?;
    let payload = if case.payload.is_empty() { None } else { Some(serde_json::from_str(&case.payload)?) };
    let result =
        fixture.session.request(&case.method, &path, None, payload.as_ref(), case.expected_status)?;
    expect_field(&result, "success", &json!(case.expected_status < 400))?;
    if case.id == "TC_1237" {
        expect_field(&result, "code", &json!("PERMISSION_DENIED"))?;
        expect_field(&result, "data", &Value::Null)?;
        if !text(&result, "errorMessage")?.contains("访问密码有误") {
            return Err("invalid password was rejected for an unexpected reason".into());
        }
    } else if case.id == "TC_1233" {
        let page = &result["data"];
        expect_field(page, "kind", &json!("LOCKED"))?;
        expect_field(page, "items", &json!([]))?;
        expect_field(page, "choices", &json!([]))?;
    } else {
        let data = &result["data"];
        text(data, "access_token")?;
        let page = &data["page"];
        expect_field(page, "kind", &json!("SELECTING"))?;
        let [card] = array(page, "items")? else {
            return Err("expected one public selection card".into());
        };
        text(card, "item_id")?;
    }
    Ok(())
}
