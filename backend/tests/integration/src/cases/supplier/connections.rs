use super::*;
use crate::spec::ABSENT_FIXTURE_ID;

const CONNECTION_CODE: &str = "it-dangaoshushu-connection";
const CONNECTIONS: &str = "/admin/supplier-api-connections";

fn create_connection(
    session: &TestSession,
    fixture: &SupplierSetup,
    supplier_id: &str,
    code: &str,
    connector: &str,
) -> Result<Value> {
    let result = fixture.send(
        session,
        "POST",
        CONNECTIONS,
        Some(&json!({
            "supplier_id":supplier_id,"connection_code":code,"connector_type":connector
        })),
        200,
    )?;
    Ok(result["data"].clone())
}

pub(super) fn business_profile(case: &Case, session: &TestSession) -> Result<()> {
    let (setup, _, connection) = super::callback_catalog::configured_source(session, "business_profile")
        .map_err(|error| format!("CSV_BLOCKED business profile registry fixture: {error}"))?;
    let issued = session.supplier_fixture_status()?;
    let path = format!("{CONNECTIONS}/{connection}");
    let before = setup.send(session, "GET", &path, None, 200)?;
    expect_field(&before["data"], "version", &json!(1))?;
    let receipt = response(
        case,
        session,
        Some(&setup.admin),
        &[
            ("connection_id", &connection),
            ("operation_key", "it-supplier-business-profile"),
            ("business_profile_reference_id", string(&issued, "business_profile_reference")?),
        ],
    )?;
    expect_field(&receipt["data"], "connection_version", &json!(2))?;
    let detail = setup.send(session, "GET", &path, None, 200)?;
    expect_field(&detail["data"], "version", &json!(2))?;
    check(
        !detail.to_string().contains("config://erp-it/business-profile"),
        "connection detail exposes the internal profile reference",
    )?;
    expect_field(&detail["data"]["safe_references"]["business_profile"], "state", &json!("BOUND"))
}

pub(super) fn connector_types(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let result = response(case, session, Some(&admin), &[])?;
    let options = array(&result, "data")?;
    for protocol in ["dangaoshushu", "jd_vop"] {
        let option = options
            .iter()
            .find(|option| option["code"] == protocol)
            .ok_or_else(|| format!("missing connector type {protocol}"))?;
        string(option, "label")?;
    }
    Ok(())
}

pub(super) fn registry(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let created = fixture.make_supplier(session)?;
    let supplier = string(&created["data"], "supplier_id")?;
    let connection = match case.id.as_str() {
        "TC_1322" | "TC_1340" | "TC_1343" | "TC_1349" | "TC_1331" | "TC_3145" | "TC_3149" | "TC_3150" => {
            Some(create_connection(session, &fixture, supplier, CONNECTION_CODE, "dangaoshushu")?)
        },
        "TC_1312" | "TC_1315" | "TC_3140" | "TC_3141" => {
            Some(create_connection(session, &fixture, supplier, "it-jd-connection", "jd_vop")?)
        },
        _ => None,
    };
    let connection_id = match &connection {
        Some(connection) => string(connection, "id")?,
        None => ABSENT_FIXTURE_ID,
    };
    let result = response(
        case,
        session,
        Some(&fixture.admin),
        &[
            ("supplier_id", supplier),
            ("connection_id", connection_id),
            ("connection_code", CONNECTION_CODE),
            ("missing_supplier_id", ABSENT_FIXTURE_ID),
            ("operation_key", "supplier-connection-acceptance"),
            ("jd_connection_id", connection_id),
            ("jd_operation_uuid", "00000000-0000-4000-8000-000000000019"),
            ("jd_test_access_token", "test-access-token-019"),
            ("jd_test_refresh_token", "test-refresh-token-019"),
            ("jd_test_username", "test-jd-user-019"),
            ("jd_test_password", "test-jd-password-019"),
            ("registered_test_redirect_uri", "https://example.invalid/test-jd-callback"),
            ("jd_test_private_key", "test-jd-private-key-019"),
            ("catalog_item_id", ABSENT_FIXTURE_ID),
        ],
    )?;
    let data = &result["data"];
    match case.id.as_str() {
        "TC_1322" => expect_field(&result, "data", &json!([])),
        "TC_1340" => {
            expect_field(data, "total", &json!(1))?;
            let items = array(data, "items")?;
            check(items.len() == 1, "expected only the matched connection")?;
            expect_field(&items[0], "id", &json!(connection_id))?;
            expect_field(&items[0], "supplier_id", &json!(supplier))
        },
        "TC_1341" => {
            expect_field(data, "supplier_id", &json!(supplier))?;
            expect_field(data, "connection_code", &json!(CONNECTION_CODE))?;
            expect_field(data, "connector_type", &json!("dangaoshushu"))?;
            expect_field(data, "status", &json!("disabled"))?;
            expect_field(data, "version", &json!(1))?;
            let id = string(data, "id")?;
            let detail = fixture.send(session, "GET", &format!("{CONNECTIONS}/{id}"), None, 200)?;
            expect_field(&detail["data"], "status", &json!("disabled"))
        },
        "TC_1342" => error(&result, "REQUEST_FIELD_INVALID", Some("connector_type")),
        "TC_1343" => {
            expect_field(data, "id", &json!(connection_id))?;
            expect_field(data, "status", &json!("disabled"))?;
            array(data, "declared_capabilities")?;
            array(data, "allowed_actions")?;
            check(data.get("credential_reference").is_none(), "connection exposes credential reference")?;
            expect_field(&data["safe_references"]["credential"], "state", &json!("MISSING"))
        },
        "TC_1349" => {
            expect_field(data, "items", &json!([]))?;
            expect_field(data, "total", &json!(0))?;
            expect_field(data, "jobs", &json!([]))?;
            string(data, "coverage")?;
            Ok(())
        },
        "TC_1331" | "TC_3145" | "TC_3149" => {
            error(&result, "INVALID_REQUEST", None)?;
            string(&result, "errorMessage")?;
            Ok(())
        },
        "TC_3146" | "TC_3147" => {
            error(&result, "INVALID_REQUEST", None)?;
            let list =
                fixture.send(session, "GET", &format!("{CONNECTIONS}?supplier_id={supplier}"), None, 200)?;
            expect_field(&list["data"], "total", &json!(0))
        },
        "TC_3148" => error(&result, "NOT_FOUND", None),
        "TC_3150" => {
            error(&result, "BUSINESS_RULE_BLOCKED", None)?;
            expect_field(&result, "errorMessage", &json!("供应商连接检查未配置"))
        },
        "TC_1312" | "TC_1315" | "TC_3140" | "TC_3141" => {
            let expected = match case.id.as_str() {
                "TC_1312" => "JD_VOP_TOKEN_INPUT_INVALID",
                "TC_1315" => "INVALID_REQUEST",
                "TC_3140" => "JD_VOP_AUTH_INPUT_INVALID",
                _ => "JD_VOP_AUTH_UNAVAILABLE",
            };
            error(&result, expected, None)?;
            check(
                result.get("fieldErrors").is_none(),
                "specialized response must not include credential field paths",
            )?;
            check(
                !result.to_string().contains("test-jd-")
                    && !result.to_string().contains("test-access-token-019")
                    && !result.to_string().contains("test-refresh-token-019"),
                "response includes synthetic upstream credentials",
            )
        },
        _ => unreachable!(),
    }
}

pub(super) fn invalid_query(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let placeholders = ["connection_id", "dangaoshushu_connection_id", "supplier_order_id", "offering_id"];
    let vars: Vec<_> = placeholders.into_iter().map(|name| (name, ABSENT_FIXTURE_ID)).collect();
    let result = response(case, session, Some(&admin), &vars)?;
    error(&result, "QUERY_INVALID", None)
}

pub(super) fn invalid_body(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let field = match case.id.as_str() {
        "TC_1345" | "TC_1403" => "action",
        "TC_1384" => "split_no",
        "TC_1391" => "lines",
        "TC_1398" => "expected_version",
        "TC_1421" => "terms",
        "TC_1424" => "availability_status",
        "TC_1427" => "rows",
        _ => unreachable!(),
    };
    let placeholders = [
        "connection_id",
        "supplier_id",
        "supplier_order_id",
        "sku_id",
        "offering_id",
        "offering_revision_id",
        "supplier_action_id",
        "delivery_template_id",
        "confirmed_town_ticket",
    ];
    let mut vars: Vec<_> = placeholders.into_iter().map(|name| (name, ABSENT_FIXTURE_ID)).collect();
    vars.extend([
        ("operation_key", "it-supplier-invalid-body"),
        ("operation_id", "it-invalid-supplier-operation"),
        ("fulfillment_order_no", "IT-SUPPLIER-FULFILLMENT"),
        ("encrypted_test_address", "fixture-encrypted-address"),
        ("test_address_fingerprint", "fixture-fingerprint"),
        ("supplier_sku_code", "fixture-supplier-sku"),
    ]);
    let result = response(case, session, Some(&admin), &vars)?;
    error(&result, "REQUEST_FIELD_INVALID", Some(field))
}

pub(super) fn callback(case: &Case, session: &TestSession) -> Result<()> {
    let path = bind_template(&case.url, &[("dangaoshushu_connection_id", ABSENT_FIXTURE_ID)])?;
    let payload = if case.id == "TC_1356" { vec![b'x'; 256 * 1024 + 1] } else { b"{}".to_vec() };
    let result =
        session.send(&case.method, &path, &[("content-type", "application/json")], Some(&payload))?;
    check(
        result.status == case.expected_status,
        &format!(
            "expected callback status {}, got {} ({})",
            case.expected_status,
            result.status,
            String::from_utf8_lossy(&result.body)
        ),
    )?;
    if case.id == "TC_1357" {
        let body = result.json()?;
        error(&body, "NOT_FOUND", None)?;
        check(string(&body, "errorMessage")?.contains("未配置"), "expected unconfigured callback message")?;
    }
    Ok(())
}
