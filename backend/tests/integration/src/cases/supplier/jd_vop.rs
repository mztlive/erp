use std::thread;
use std::time::Duration;

use super::*;

const FIRST_OPERATION: &str = "00000000-0000-4000-8000-000000000021";
const EXPIRED_OPERATION: &str = "00000000-0000-4000-8000-000000000022";
const ACCESS: &str = "erp-it-entered-access-token";
const REFRESH: &str = "erp-it-entered-refresh-token";
const EXPIRY: i64 = 1_893_456_000;
const RSA_VECTOR: &str = include_str!(
    "../../../../../crates/adapters/erp-connector-jd-vop/src/authorization_protocol/rsa_offline_fixture.json"
);

fn read_status(
    fixture: &SupplierSetup,
    session: &TestSession,
    connection_id: &str,
    operation: &str,
) -> Result<Value> {
    fixture.send(
        session,
        "GET",
        &format!(
            "/admin/supplier-api-connections/{connection_id}/jd-vop-authorization?operation_id={operation}"
        ),
        None,
        200,
    )
}

fn enter_tokens(fixture: &SupplierSetup, session: &TestSession, connection_id: &str) -> Result<Value> {
    fixture.send(
        session,
        "POST",
        &format!("/admin/supplier-api-connections/{connection_id}/jd-vop-tokens"),
        Some(&json!({"operation_id":FIRST_OPERATION,"access_token":ACCESS,"refresh_token":REFRESH,"expires_at":EXPIRY})),
        200,
    )
}

fn completed(result: &Value, expected_expiry: Option<i64>) -> Result<()> {
    expect_field(result, "success", &json!(true))?;
    let data = &result["data"];
    let expected_state = if expected_expiry.is_some() { "configured" } else { "authorized" };
    expect_field(data, "state", &json!(expected_state))?;
    expect_field(data, "operation_state", &json!("completed"))?;
    expect_field(data, "operation_id", &json!(FIRST_OPERATION))?;
    check(
        data["version"].as_u64().is_some_and(|version| version > 0),
        "expected a saved credential version",
    )?;
    if let Some(expiry) = expected_expiry {
        expect_field(data, "expires_at", &json!(expiry))?;
    }
    Ok(())
}

fn concealed(result: &Value, credentials: &[&str]) -> Result<()> {
    let projection = result.to_string();
    check(
        credentials.iter().all(|value| !projection.contains(value)),
        "JD response exposes test credentials",
    )?;
    for name in ["access_token", "refresh_token", "private_key", "password", "username"] {
        check(result["data"].get(name).is_none(), "JD status includes a credential field")?;
    }
    Ok(())
}

pub(super) fn authorization(case: &Case, session: &TestSession) -> Result<()> {
    let (fixture, _, connection) = super::callback_catalog::configured_source(session, "jd_vop")
        .map_err(|error| format!("CSV_BLOCKED JD fixture setup: {error}"))?;
    let mut overrides = vec![
        ("jd_connection_id", connection.as_str()),
        ("jd_operation_uuid", FIRST_OPERATION),
        ("jd_test_access_token", ACCESS),
        ("jd_test_refresh_token", REFRESH),
    ];
    match case.id.as_str() {
        "TC_1311" => {
            let stored = response(case, session, Some(&fixture.admin), &overrides)?;
            completed(&stored, Some(EXPIRY))?;
            concealed(&stored, &[ACCESS, REFRESH])?;
            let readback = read_status(&fixture, session, &connection, FIRST_OPERATION)?;
            completed(&readback, Some(EXPIRY))?;
            expect_field(&readback["data"], "version", &stored["data"]["version"])?;
            concealed(&readback, &[ACCESS, REFRESH])
        },
        "TC_1313" | "TC_1351" => {
            let stored = enter_tokens(&fixture, session, &connection)
                .map_err(|error| format!("CSV_BLOCKED prior JD credential configuration: {error}"))?;
            completed(&stored, Some(EXPIRY))?;
            if case.id == "TC_1313" {
                let readback = response(case, session, Some(&fixture.admin), &overrides)?;
                completed(&readback, Some(EXPIRY))?;
                expect_field(&readback["data"], "version", &stored["data"]["version"])?;
                return concealed(&readback, &[ACCESS, REFRESH]);
            }
            overrides[1].1 = EXPIRED_OPERATION;
            let rejected = response(case, session, Some(&fixture.admin), &overrides)?;
            error(&rejected, "JD_VOP_TOKEN_INPUT_INVALID", None)?;
            concealed(&rejected, &[ACCESS, REFRESH])?;
            let current = read_status(&fixture, session, &connection, FIRST_OPERATION)?;
            completed(&current, Some(EXPIRY))?;
            expect_field(&current["data"], "version", &stored["data"]["version"])?;
            let expired = read_status(&fixture, session, &connection, EXPIRED_OPERATION)?;
            expect_field(&expired["data"], "operation_id", &Value::Null)?;
            expect_field(&expired["data"], "operation_state", &Value::Null)
        },
        "TC_1314" => {
            let vector: Value = serde_json::from_str(RSA_VECTOR)?;
            let password = string(&vector, "password")?;
            let private_pem = serde_json::to_string(string(&vector, "private_pem")?)?;
            let fixture_status = session.supplier_fixture_status()?;
            let oauth = &fixture_status["jd_oauth"];
            expect_field(oauth, "authorize_calls", &json!(0))?;
            overrides.extend([
                ("jd_test_username", "erp-it-jd-buyer"),
                ("jd_test_password", password),
                ("jd_test_private_key", &private_pem[1..private_pem.len() - 1]),
                ("registered_test_redirect_uri", string(oauth, "registered_redirect")?),
            ]);
            let secrets = [
                password,
                "-----BEGIN PRIVATE KEY-----",
                "erp-it-jd-loopback-access",
                "erp-it-jd-loopback-refresh",
                "erp-it-loopback-code",
            ];
            let accepted = response(case, session, Some(&fixture.admin), &overrides)?;
            concealed(&accepted, &secrets)?;
            expect_field(&accepted["data"], "operation_id", &json!(FIRST_OPERATION))?;
            for _ in 0..30 {
                let current = read_status(&fixture, session, &connection, FIRST_OPERATION)?;
                concealed(&current, &secrets)?;
                if current["data"]["operation_state"] == "completed" {
                    completed(&current, None)?;
                    let observations = session.supplier_fixture_status()?;
                    let calls = &observations["jd_oauth"];
                    expect_field(calls, "authorize_calls", &json!(1))?;
                    expect_field(calls, "exchange_calls", &json!(1))?;
                    return expect_field(calls, "rejected_calls", &json!(0));
                }
                if current["data"]["state"] != "authorizing" {
                    return Err(format!("JD OAuth did not complete: {}", current["data"]).into());
                }
                thread::sleep(Duration::from_millis(100));
            }
            Err("JD OAuth did not reach its completed state within three seconds".into())
        },
        _ => unreachable!(),
    }
}
