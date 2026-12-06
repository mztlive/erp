use super::*;
use crate::client::HttpResponse;

const NEW_PASSWORD: &str = "NewPass-2026";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    match case.id.as_str() {
        "TC_166" | "TC_167" | "TC_168" | "TC_169" | "TC_170" | "TC_171" | "TC_172" | "TC_173" | "TC_174"
        | "TC_184" | "TC_1788" | "TC_1789" | "TC_1790" | "TC_1791" | "TC_1792" | "TC_1793" | "TC_1798" => {
            credentials(case, session)
        },
        "TC_190" => supplier_session(case, session),
        "TC_175" | "TC_176" | "TC_177" | "TC_1794" => login_wire_format(case, session),
        "TC_178" | "TC_185" => rate_limit(case, session),
        "TC_186" | "TC_188" | "TC_191" | "TC_1800" | "TC_1801" | "TC_1802" | "TC_1803" => {
            session_auth(case, session)
        },
        "TC_179" | "TC_180" | "TC_181" | "TC_182" | "TC_183" | "TC_189" | "TC_1805" | "TC_1806"
        | "TC_1807" | "TC_1808" | "TC_1809" => password(case, session),
        _ => Err(format!("unknown authentication scenario {}", case.id).into()),
    }
}

fn credentials(case: &Case, session: &TestSession) -> Result<()> {
    let fixture_account = match case.id.as_str() {
        "TC_184" => ("minimum-password-admin", "Test06"),
        "TC_1789" => ("a123456789b123456789c123456789xy", "p123456789q123456789r123456789xy"),
        _ => (TEST_ACCOUNT, TEST_PASSWORD),
    };
    let admin = match case.id.as_str() {
        "TC_170" | "TC_184" | "TC_1789" | "TC_1798" => Some(session.login_admin()?),
        _ => None,
    };
    let fixture_id = if let Some(root) = admin.as_deref() {
        let (id, _) = provision(session, root, fixture_account.0, fixture_account.1, &[], &[])?;
        if case.id == "TC_170" {
            change_status(session, root, &id, "suspended")?;
        }
        Some(id)
    } else {
        None
    };
    let admin_account = if case.id == "TC_1798" { TEST_ACCOUNT } else { "admin" };
    let admin_password = if case.id == "TC_1798" { TEST_PASSWORD } else { session.admin_password() };
    let vars = [
        ("admin_account", admin_account),
        ("admin_password", admin_password),
        ("missing_admin_account", "erp-it-missing"),
        ("disabled_admin_account", fixture_account.0),
        ("disabled_admin_password", fixture_account.1),
        ("supplier_account", "erp-it-missing-supplier"),
        ("supplier_password", TEST_PASSWORD),
        ("minimum_password_admin_account", fixture_account.0),
        ("upper_admin_account", "ADMIN"),
        ("admin_account_32_chars", fixture_account.0),
        ("admin_password_32_chars", fixture_account.1),
    ];
    let response = exercise(case, session, None, &vars)?;
    match case.id.as_str() {
        "TC_166" | "TC_167" | "TC_184" | "TC_1789" | "TC_1798" => {
            ok(&response)?;
            let token = text(&response["data"], "token")?;
            let profile = get_data(session, token, "/account/profile")?;
            let expected_account = match case.id.as_str() {
                "TC_184" | "TC_1789" => fixture_account.0,
                _ => admin_account,
            };
            expect_field(&profile, "account", &json!(expected_account))?;
            if let Some(id) = fixture_id {
                expect_field(&profile, "userid", &json!(id))?;
            }
            if case.id == "TC_1798" {
                let root = admin.as_deref().ok_or("missing audit reader")?;
                let items = audit_items(
                    session,
                    root,
                    &format!("actor_account={TEST_ACCOUNT}&action=auth.login&success=true"),
                )?;
                let [audit] = items.as_slice() else {
                    return Err("expected one successful login audit".into());
                };
                expect_field(audit, "actor_account", &json!(TEST_ACCOUNT))?;
                expect_field(audit, "actor_type", &json!("admin"))?;
                expect_field(audit, "resource_type", &json!("auth"))?;
                expect_field(audit, "action", &json!("auth.login"))?;
                expect_field(audit, "success", &json!(true))?;
            }
            Ok(())
        },
        "TC_168" | "TC_169" | "TC_170" | "TC_171" | "TC_1788" => unauthenticated(&response),
        "TC_172" | "TC_1792" => invalid_field(&response, "REQUEST_FIELD_INVALID", "account_kind"),
        "TC_1793" => invalid_field(&response, "REQUEST_FIELD_INVALID", "password"),
        "TC_173" | "TC_1790" => invalid_field(&response, "INVALID_REQUEST", "account"),
        "TC_174" | "TC_1791" => invalid_field(&response, "INVALID_REQUEST", "password"),
        _ => unreachable!(),
    }
}

fn unauthenticated(response: &Value) -> Result<()> {
    failed(response, "UNAUTHENTICATED")?;
    expect_field(response, "errorMessage", &json!("登录状态已失效，请重新登录"))?;
    expect_field(response, "retryable", &json!(false))?;
    expect_field(response, "data", &Value::Null)
}

fn change_status(session: &TestSession, admin: &str, id: &str, status: &str) -> Result<()> {
    let response = session.request(
        "PUT",
        &format!("/admin/admins/{id}"),
        Some(admin),
        Some(&json!({"status":status})),
        200,
    )?;
    ok(&response)
}

fn json_at_status(response: &HttpResponse, expected: u16) -> Result<Value> {
    if response.status != expected {
        return Err(format!(
            "expected HTTP {expected}, got {} ({})",
            response.status,
            String::from_utf8_lossy(&response.body)
        )
        .into());
    }
    let body = response.json()?;
    expect_field(&body, "status", &json!(expected))?;
    Ok(body)
}

fn login_wire_format(case: &Case, session: &TestSession) -> Result<()> {
    let (content_type, payload, code) = match case.id.as_str() {
        "TC_175" => ("application/json", case.payload.clone(), Some("REQUEST_BODY_INVALID")),
        "TC_176" => ("text/plain", login_payload(case, session)?, Some("REQUEST_CONTENT_TYPE_INVALID")),
        "TC_177" => (
            "application/json",
            json!({
                "account":"admin", "password":"a".repeat(4097), "account_kind":"admin",
            })
            .to_string(),
            Some("REQUEST_BODY_UNAVAILABLE"),
        ),
        "TC_1794" => ("application/vnd.erp+json", login_payload(case, session)?, None),
        _ => unreachable!(),
    };
    let response =
        session.send(&case.method, &case.url, &[("Content-Type", content_type)], Some(payload.as_bytes()))?;
    let body = json_at_status(&response, case.expected_status)?;
    if let Some(code) = code {
        failed(&body, code)?;
    } else {
        ok(&body)?;
        text(&body["data"], "token")?;
    }
    Ok(())
}

fn login_payload(case: &Case, session: &TestSession) -> Result<String> {
    bind_template(&case.payload, &[("admin_account", "admin"), ("admin_password", session.admin_password())])
}

fn rate_limit(case: &Case, session: &TestSession) -> Result<()> {
    let mut headers = vec![("Content-Type", "application/json")];
    let authorization;
    let (count, payload, expected) = if case.id == "TC_178" {
        (20, login_payload(case, session)?, 401)
    } else {
        let root = session.login_admin()?;
        provision(session, &root, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
        authorization = format!("Bearer {}", session.login(TEST_ACCOUNT, TEST_PASSWORD)?);
        headers.push(("Authorization", &authorization));
        (10, bind_template(&case.payload, &[("new_admin_password", NEW_PASSWORD)])?, 422)
    };
    for _ in 0..count {
        let response = session.send(&case.method, &case.url, &headers, Some(payload.as_bytes()))?;
        json_at_status(&response, expected)?;
    }
    let response = session.send(&case.method, &case.url, &headers, Some(payload.as_bytes()))?;
    let body = json_at_status(&response, case.expected_status)?;
    failed(&body, "RATE_LIMITED")?;
    if case.id == "TC_178" {
        expect_field(&body, "retryable", &json!(true))?;
    }
    let retry_after = response
        .headers
        .get("Retry-After")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    ensure(retry_after.is_some_and(|seconds| seconds > 0), "expected positive Retry-After")
}

fn session_auth(case: &Case, session: &TestSession) -> Result<()> {
    let authorization = match case.id.as_str() {
        "TC_186" => None,
        "TC_188" => Some("Basic dGVzdDp0ZXN0".to_owned()),
        "TC_1800" => Some("Bearer invalid-test-token".to_owned()),
        "TC_1801" => {
            let root = session.login_admin()?;
            let profile = get_data(session, &root, "/account/profile")?;
            let auth = format!("bearer {root}");
            let response = session.send(&case.method, &case.url, &[("Authorization", &auth)], None)?;
            let body = json_at_status(&response, case.expected_status)?;
            ok(&body)?;
            return expect_field(&body["data"], "userid", &profile["userid"]);
        },
        "TC_1802" => Some(format!("Bearer {} extra", session.login_admin()?)),
        "TC_191" | "TC_1803" => {
            let admin = session.login_admin()?;
            let (id, _) = provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
            let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
            if case.id == "TC_191" {
                change_status(session, &admin, &id, "suspended")?;
            } else {
                let response =
                    session.request("DELETE", &format!("/admin/admins/{id}"), Some(&admin), None, 200)?;
                ok(&response)?;
            }
            Some(format!("Bearer {token}"))
        },
        _ => unreachable!(),
    };
    let headers: Vec<_> =
        authorization.as_deref().map(|value| ("Authorization", value)).into_iter().collect();
    let response = session.send(&case.method, &case.url, &headers, None)?;
    unauthenticated(&json_at_status(&response, case.expected_status)?)
}

fn password(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let (id, _) = provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
    let original = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
    let vars = [("admin_password", TEST_PASSWORD), ("new_admin_password", NEW_PASSWORD)];
    if case.id == "TC_189" {
        let changed = session.request(
            "POST",
            "/account/password",
            Some(&original),
            Some(&json!({
                "old_password": TEST_PASSWORD, "new_password": NEW_PASSWORD,
            })),
            200,
        )?;
        ok(&changed)?;
        return unauthenticated(&exercise(case, session, Some(&original), &vars)?);
    }
    if case.id == "TC_1809" {
        let before = get_data(session, &original, "/account/profile")?;
        let authorization = format!("Bearer {original}");
        let oversized = json!({"old_password": TEST_PASSWORD, "new_password": "n".repeat(4097)}).to_string();
        let response = session.send(
            &case.method,
            &case.url,
            &[("Content-Type", "application/json"), ("Authorization", &authorization)],
            Some(oversized.as_bytes()),
        )?;
        failed(&json_at_status(&response, case.expected_status)?, "REQUEST_BODY_UNAVAILABLE")?;
        return unchanged_credentials(session, &original, &before);
    }
    let response = exercise(case, session, Some(&original), &vars)?;
    match case.id.as_str() {
        "TC_179" | "TC_1808" => {
            ok(&response)?;
            expect_field(&response, "data", &Value::Null)?;
            let new_password = if case.id == "TC_1808" { "NewPass01 " } else { NEW_PASSWORD };
            let renewed = session.login(TEST_ACCOUNT, new_password)?;
            let profile = get_data(session, &renewed, "/account/profile")?;
            expect_field(&profile, "userid", &json!(id))?;
            let rejected_password = if case.id == "TC_1808" { "NewPass01" } else { TEST_PASSWORD };
            let rejected = session.request(
                "POST",
                "/login",
                None,
                Some(&json!({
                    "account": TEST_ACCOUNT, "password": rejected_password, "account_kind":"admin",
                })),
                401,
            )?;
            unauthenticated(&rejected)?;
            if case.id == "TC_179" {
                unauthenticated(&session.request("GET", "/account/profile", Some(&original), None, 401)?)?;
                let audit = audit_items(
                    session,
                    &admin,
                    &format!("actor_account={TEST_ACCOUNT}&action=auth.change_password&success=true"),
                )?;
                ensure(audit.len() == 1, "expected one successful password change audit")?;
                expect_field(&audit[0], "actor_id", &json!(id))?;
                expect_field(&audit[0], "action", &json!("auth.change_password"))?;
                expect_field(&audit[0], "success", &json!(true))?;
            }
            Ok(())
        },
        "TC_180" => {
            failed(&response, "BUSINESS_RULE_BLOCKED")?;
            expect_field(&response, "errorMessage", &json!("原密码不正确，请核对后重新输入"))?;
            let unchanged = get_data(session, &original, "/account/profile")?;
            unchanged_credentials(session, &original, &unchanged)
        },
        "TC_181" => {
            invalid_field(&response, "INVALID_REQUEST", "new_password")?;
            expect_field(&response["fieldErrors"], "new_password", &json!("新密码不能与原密码相同"))
        },
        "TC_182" | "TC_1806" => invalid_field(&response, "INVALID_REQUEST", "new_password"),
        "TC_1805" => invalid_field(&response, "INVALID_REQUEST", "old_password"),
        "TC_183" => invalid_field(&response, "REQUEST_FIELD_INVALID", "old_password"),
        "TC_1807" => failed(&response, "REQUEST_FIELD_INVALID"),
        _ => unreachable!(),
    }
}

fn unchanged_credentials(session: &TestSession, original: &str, profile_before: &Value) -> Result<()> {
    let renewed = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
    for token in [original, &renewed] {
        ensure(
            get_data(session, token, "/account/profile")? == *profile_before,
            "credential rejection changed account state",
        )?;
    }
    Ok(())
}

fn supplier_session(case: &Case, session: &TestSession) -> Result<()> {
    let account = "erp-it-supplier-login";
    let portal = crate::cases::supplier::create_portal_fixture(session, account, TEST_PASSWORD)?;
    ok(&portal)?;
    let authorized = session.request(
        "POST",
        "/supplier-portal/login",
        None,
        Some(&json!({"account":account,"password":TEST_PASSWORD})),
        200,
    )?;
    ok(&authorized)?;
    let token = text(&authorized["data"], "token")?;
    expect_field(&authorized["data"]["profile"], "account_id", &portal["data"]["account_id"])?;
    unauthenticated(&exercise(case, session, Some(token), &[])?)
}
