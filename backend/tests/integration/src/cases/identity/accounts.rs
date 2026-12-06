use std::collections::HashSet;

use super::*;
use crate::spec::ABSENT_FIXTURE_ID;

pub(super) fn profile(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    match case.id.as_str() {
        "TC_056" => {
            let permissions = ["sales_order:list", "sales_inquiry:list", "work_item:list"];
            let (id, role) =
                provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &permissions, &["WB-01"])?;
            let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
            let response = exercise(case, session, Some(&token), &[])?;
            ok(&response)?;
            let profile = &response["data"];
            expect_field(profile, "userid", &json!(id))?;
            expect_field(profile, "account", &json!(TEST_ACCOUNT))?;
            expect_field(profile, "name", &json!(ACCOUNT_NAME))?;
            expect_field(profile, "role_ids", &json!([role]))?;
            expect_field(profile, "workbenches", &json!(["WB-01"]))?;
            let actual: HashSet<_> =
                array(profile, "permissions")?.iter().filter_map(Value::as_str).collect();
            ensure(actual == HashSet::from(permissions), "incorrect permissions in account profile")?;
            ensure(profile["policy_version"].is_u64(), "missing policy version in account profile")?;
            ensure(
                profile["organization_version"].is_u64(),
                "missing organization version in account profile",
            )
        },
        "TC_057" => {
            let (id, role) = provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &["admin:list"], &[])?;
            let deleted =
                session.request("DELETE", &format!("/admin/roles/{role}"), Some(&admin), None, 200)?;
            ok(&deleted)?;
            let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
            let response = exercise(case, session, Some(&token), &[])?;
            ok(&response)?;
            expect_field(&response["data"], "userid", &json!(id))?;
            for field in ["role_ids", "workbenches", "permissions"] {
                expect_field(&response["data"], field, &json!([]))?;
            }
            Ok(())
        },
        "TC_063" | "TC_1680" => {
            let body = exercise(case, session, Some(&admin), &[])?;
            ok(&body)?;
            let regions = array(&body, "data")?;
            expect_field(find(regions, "code", "440000")?, "parent_code", &Value::Null)?;
            expect_field(find(regions, "code", "440305")?, "parent_code", &json!("440300"))?;
            let mut codes = HashSet::new();
            for region in regions {
                let code = text(region, "code")?;
                ensure(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()), "invalid region code")?;
                ensure(codes.insert(code), "duplicate region code")?;
            }
            if case.id == "TC_1680" {
                for region in regions {
                    let code = text(region, "code")?;
                    if code.ends_with("0000") {
                        expect_field(region, "parent_code", &Value::Null)?;
                    } else {
                        let parent = text(region, "parent_code")?;
                        ensure(codes.contains(parent), "region parent is missing")?;
                        let proper_level = if code.ends_with("00") {
                            parent.ends_with("0000") && code[..2] == parent[..2]
                        } else {
                            parent.ends_with("00") && !parent.ends_with("0000") && code[..4] == parent[..4]
                        };
                        // Some province-administered counties do not have an intervening city.
                        ensure(
                            proper_level || (parent.ends_with("0000") && code[..2] == parent[..2]),
                            "region has an invalid parent level",
                        )?;
                    }
                }
            }
            Ok(())
        },
        "TC_1673" => {
            provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
            let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
            let body = exercise(case, session, Some(&token), &[])?;
            failed(&body, "INVALID_REQUEST")?;
            expect_field(&body, "data", &Value::Null)?;
            ensure(text(&body, "errorMessage")?.contains("所属组织"), "wrong organization error")
        },
        _ => Err(format!("unknown profile scenario {}", case.id).into()),
    }
}

pub(super) fn admins(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    match case.id.as_str() {
        "TC_064" | "TC_065" => list_admins(case, session, &admin),
        "TC_1683" => account_lifecycle_listing(case, session, &admin),
        "TC_066" | "TC_067" | "TC_068" | "TC_069" | "TC_070" | "TC_1684" | "TC_1685" | "TC_1686"
        | "TC_1688" | "TC_1689" => create_admin(case, session, &admin),
        "TC_071" | "TC_072" | "TC_073" | "TC_074" | "TC_075" | "TC_076" | "TC_077" | "TC_1690"
        | "TC_1691" | "TC_1692" | "TC_1693" | "TC_1694" | "TC_1695" | "TC_1696" => {
            update_admin(case, session, &admin)
        },
        "TC_078" | "TC_079" | "TC_1697" | "TC_1698" => delete_admin(case, session, &admin),
        _ => Err(format!("unknown administrator scenario {}", case.id).into()),
    }
}

fn admin_record(session: &TestSession, admin: &str, account: &str) -> Result<Value> {
    let accounts = get_array(session, admin, "/admin/admins")?;
    Ok(find(&accounts, "account", account)?.clone())
}

fn assert_absent(session: &TestSession, admin: &str, account: &str) -> Result<()> {
    ensure(
        get_array(session, admin, "/admin/admins")?.iter().all(|row| row["account"] != account),
        "unexpected administrator in list",
    )
}

fn list_admins(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let (id, role) = provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
    if case.id == "TC_065" {
        let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
        let response = exercise(case, session, Some(&token), &[])?;
        failed(&response, "PERMISSION_DENIED")?;
        return expect_field(&response, "requiredPermission", &json!("admin:list"));
    }
    let response = exercise(case, session, Some(admin), &[])?;
    ok(&response)?;
    let item = find(array(&response, "data")?, "id", &id)?;
    expect_field(item, "account", &json!(TEST_ACCOUNT))?;
    expect_field(item, "name", &json!(ACCOUNT_NAME))?;
    expect_field(item, "status", &json!("active"))?;
    expect_field(item, "role_ids", &json!([role]))?;
    ensure(item["created_at"].as_u64().is_some_and(|time| time > 0), "missing administrator creation time")?;
    ensure(
        item.as_object()
            .is_some_and(|obj| obj.keys().all(|key| !key.contains("password") && !key.contains("secret"))),
        "administrator listing exposed credentials",
    )
}

fn create_admin(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let role = create_role(session, admin, ROLE_NAME, &["admin:list"], &[])?;
    let mut preserved = None;
    if matches!(case.id.as_str(), "TC_070" | "TC_1685") {
        let id = create_account(session, admin, TEST_ACCOUNT, TEST_PASSWORD, &role)?;
        if case.id == "TC_1685" {
            ok(&session.request("DELETE", &format!("/admin/admins/{id}"), Some(admin), None, 200)?)?;
        } else {
            preserved = Some(admin_record(session, admin, TEST_ACCOUNT)?);
        }
    }
    let actor = if case.id == "TC_1689" {
        create_account(session, admin, "erp-it-limited-admin", TEST_PASSWORD, &role)?;
        session.login("erp-it-limited-admin", TEST_PASSWORD)?
    } else {
        admin.to_owned()
    };
    let response = exercise(
        case,
        session,
        Some(&actor),
        &[
            ("new_admin_account", TEST_ACCOUNT),
            ("existing_admin_account", TEST_ACCOUNT),
            ("deleted_admin_account", TEST_ACCOUNT),
            ("assignable_role_id", &role),
            ("missing_role_id", ABSENT_FIXTURE_ID),
        ],
    )?;
    match case.id.as_str() {
        "TC_066" | "TC_1684" => {
            ok(&response)?;
            expect_field(&response, "data", &Value::Null)?;
            let list = get_array(session, admin, "/admin/admins")?;
            ensure(
                list.iter().filter(|row| row["account"] == TEST_ACCOUNT).count() == 1,
                "expected exactly one administrator with the requested account",
            )?;
            let created = find(&list, "account", TEST_ACCOUNT)?;
            expect_field(created, "name", &json!("集成测试管理员"))?;
            expect_field(created, "status", &json!("active"))?;
            expect_field(created, "role_ids", &json!([role]))?;
            if case.id == "TC_1684" {
                verify_admin_audit(session, admin, "admin.create", text(created, "id")?)?;
            }
            return Ok(());
        },
        "TC_067" => invalid_field(&response, "REQUEST_FIELD_INVALID", "account")?,
        "TC_068" => invalid_field(&response, "INVALID_REQUEST", "password")?,
        "TC_069" => invalid_field(&response, "INVALID_REQUEST", "role_ids")?,
        "TC_070" | "TC_1685" => failed(&response, "CONFLICT")?,
        "TC_1686" => {
            failed(&response, "BUSINESS_RULE_BLOCKED")?;
            let audits = audit_items(session, admin, "action=admin.create&success=true")?;
            ensure(audits.is_empty(), "invalid administrator creation wrote a success audit")?;
        },
        "TC_1688" => failed(&response, "PERMISSION_DENIED")?,
        "TC_1689" => {
            failed(&response, "PERMISSION_DENIED")?;
            expect_field(&response, "requiredPermission", &json!("admin:create"))?;
        },
        _ => unreachable!(),
    }
    if let Some(original) = preserved {
        ensure(
            admin_record(session, admin, TEST_ACCOUNT)? == original,
            "duplicate administrator changed existing account",
        )
    } else {
        assert_absent(session, admin, TEST_ACCOUNT)
    }
}

fn update_admin(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let permissions = if case.id == "TC_1693" { &["audit_log:list"][..] } else { &["admin:list"][..] };
    let (id, role) = provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, permissions, &[])?;
    let replacement = create_role(session, admin, "集成测试替换角色", &["admin:list"], &[])?;
    let current = admin_record(session, admin, "admin")?;
    let vars = [
        ("managed_admin_id", id.as_str()),
        ("current_admin_id", text(&current, "id")?),
        ("missing_admin_id", ABSENT_FIXTURE_ID),
        ("missing_role_id", ABSENT_FIXTURE_ID),
        ("assignable_role_id", role.as_str()),
        ("replacement_role_id", replacement.as_str()),
    ];
    let previous_token = if matches!(case.id.as_str(), "TC_1690" | "TC_1691") {
        Some(session.login(TEST_ACCOUNT, TEST_PASSWORD)?)
    } else {
        None
    };
    if case.id == "TC_1691" {
        ok(&session.request(
            "PUT",
            &format!("/admin/admins/{id}"),
            Some(admin),
            Some(&json!({"status":"suspended"})),
            200,
        )?)?;
    }
    let effective_actor = match case.id.as_str() {
        "TC_1693" => Some(&["admin:update"][..]),
        "TC_1695" | "TC_1696" => Some(&["admin:update", "admin:list"][..]),
        _ => None,
    };
    let actor_token = if let Some(permissions) = effective_actor {
        provision(session, admin, "erp-it-limited-admin", TEST_PASSWORD, permissions, &[])?;
        session.login("erp-it-limited-admin", TEST_PASSWORD)?
    } else {
        admin.to_owned()
    };
    let before = admin_record(session, admin, TEST_ACCOUNT)?;
    let response = exercise(case, session, Some(&actor_token), &vars)?;
    let after = admin_record(session, admin, TEST_ACCOUNT)?;
    match case.id.as_str() {
        "TC_071" => {
            ok(&response)?;
            expect_field(&response, "data", &Value::Null)?;
            expect_field(&after, "name", &json!("集成测试停用管理员"))?;
            expect_field(&after, "status", &json!("suspended"))?;
            expect_field(&after, "role_ids", &before["role_ids"])
        },
        "TC_075" | "TC_1695" => {
            ok(&response)?;
            expect_field(&response, "data", &Value::Null)?;
            expect_field(&after, "role_ids", &json!([replacement]))?;
            if case.id == "TC_1695" {
                let profile = get_data(session, &actor_token, "/account/profile")?;
                ensure(
                    array(&profile, "permissions")?
                        .iter()
                        .all(|permission| permission != "admin:update_role"),
                    "comprehensive editing actor unexpectedly has separate role-update permission",
                )?;
            }
            Ok(())
        },
        "TC_1690" | "TC_1691" => {
            ok(&response)?;
            let new_password = if case.id == "TC_1690" { "AdminReset-2026" } else { TEST_PASSWORD };
            let renewed = session.login(TEST_ACCOUNT, new_password)?;
            let profile = get_data(session, &renewed, "/account/profile")?;
            expect_field(&profile, "userid", &json!(id))?;
            let previous_token = previous_token.as_deref().ok_or("missing original token")?;
            failed(
                &session.request("GET", "/account/profile", Some(previous_token), None, 401)?,
                "UNAUTHENTICATED",
            )?;
            if case.id == "TC_1690" {
                expect_field(&after, "name", &json!("综合更新名称"))?;
                expect_field(&after, "role_ids", &json!([replacement]))?;
                failed(
                    &session.request(
                        "POST",
                        "/login",
                        None,
                        Some(&json!({
                            "account":TEST_ACCOUNT, "password":TEST_PASSWORD, "account_kind":"admin",
                        })),
                        401,
                    )?,
                    "UNAUTHENTICATED",
                )?;
                verify_admin_audit(session, admin, "admin.update", &id)
            } else {
                expect_field(&after, "status", &json!("active"))
            }
        },
        _ => {
            match case.id.as_str() {
                "TC_072" => invalid_field(&response, "REQUEST_FIELD_INVALID", "status")?,
                "TC_073" | "TC_077" => {
                    failed(&response, "NOT_FOUND")?;
                    ensure(
                        text(&response, "errorMessage")?.contains("管理员"),
                        "unexpected missing administrator error",
                    )?;
                },
                "TC_074" => {
                    failed(&response, "PERMISSION_DENIED")?;
                    expect_field(&admin_record(session, admin, "admin")?, "status", &json!("active"))?;
                },
                "TC_076" => invalid_field(&response, "INVALID_REQUEST", "role_ids")?,
                "TC_1692" => {
                    invalid_field(&response, "INVALID_REQUEST", "password")?;
                    session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
                },
                "TC_1693" => failed(&response, "PERMISSION_DENIED")?,
                "TC_1694" => failed(&response, "BUSINESS_RULE_BLOCKED")?,
                "TC_1696" => {
                    failed(&response, "PERMISSION_DENIED")?;
                    expect_field(&response, "requiredPermission", &json!("admin:update_role"))?;
                },
                _ => unreachable!(),
            }
            ensure(after == before, "rejected edit changed target administrator")
        },
    }
}

fn delete_admin(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let (id, _) = provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
    let protected = admin_record(session, admin, "admin")?;
    let mut token = admin.to_owned();
    if case.id == "TC_1697" {
        provision(session, admin, "erp-it-delete-actor", TEST_PASSWORD, &["*:*"], &[])?;
        token = session.login("erp-it-delete-actor", TEST_PASSWORD)?;
    }
    let deleted_token =
        if case.id == "TC_1698" { Some(session.login(TEST_ACCOUNT, TEST_PASSWORD)?) } else { None };
    let response = exercise(
        case,
        session,
        Some(&token),
        &[
            ("managed_admin_id", &id),
            ("missing_admin_id", ABSENT_FIXTURE_ID),
            ("protected_admin_id", text(&protected, "id")?),
        ],
    )?;
    match case.id.as_str() {
        "TC_078" | "TC_1698" => {
            ok(&response)?;
            expect_field(&response, "data", &Value::Null)?;
            assert_absent(session, admin, TEST_ACCOUNT)?;
            if let Some(deleted_token) = deleted_token {
                failed(
                    &session.request("GET", "/account/profile", Some(&deleted_token), None, 401)?,
                    "UNAUTHENTICATED",
                )?;
                verify_admin_audit(session, admin, "admin.delete", &id)?;
            }
            Ok(())
        },
        "TC_079" => failed(&response, "NOT_FOUND"),
        "TC_1697" => {
            failed(&response, "PERMISSION_DENIED")?;
            ensure(
                text(&response, "errorMessage")?.contains("系统内置角色"),
                "unexpected protected administrator message",
            )?;
            ensure(admin_record(session, admin, "admin")? == protected, "protected administrator changed")
        },
        _ => unreachable!(),
    }
}

fn verify_admin_audit(session: &TestSession, admin: &str, action: &str, resource_id: &str) -> Result<()> {
    let records = audit_items(session, admin, &format!("action={action}&success=true&resource_type=admin"))?;
    ensure(
        records
            .iter()
            .filter(|record| {
                record["resource_id"] == resource_id
                    && record["action"] == action
                    && record["success"] == true
            })
            .count()
            == 1,
        "expected exactly one successful administrator audit for the target",
    )
}

fn account_lifecycle_listing(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let role = create_role(session, admin, ROLE_NAME, &[], &[])?;
    let mut expected = Vec::new();
    for (login, status) in [
        ("erp-it-list-active", "active"),
        ("erp-it-list-suspended", "suspended"),
        ("erp-it-list-archived", "archived"),
    ] {
        let id = create_account(session, admin, login, TEST_PASSWORD, &role)?;
        if status != "active" {
            let path = format!("/admin/admins/{id}");
            ok(&session.request("PUT", &path, Some(admin), Some(&json!({"status":status})), 200)?)?;
        }
        expected.push((login, status, id));
    }
    let removed = create_account(session, admin, "erp-it-list-deleted", TEST_PASSWORD, &role)?;
    ok(&session.request("DELETE", &format!("/admin/admins/{removed}"), Some(admin), None, 200)?)?;
    let supplier = "erp-it-list-supplier";
    let portal = crate::cases::supplier::create_portal_fixture(session, supplier, TEST_PASSWORD)?;
    ok(&portal)?;
    expect_field(&portal["data"], "account", &json!(supplier))?;
    let portal_id = text(&portal["data"], "account_id")?;
    let body = exercise(case, session, Some(admin), &[])?;
    ok(&body)?;
    let items = array(&body, "data")?;
    for (account, status, id) in expected {
        let actual = find(items, "id", &id)?;
        expect_field(actual, "account", &json!(account))?;
        expect_field(actual, "status", &json!(status))?;
    }
    ensure(
        items.iter().all(|record| record["id"] != removed && record["id"] != portal_id),
        "administrator list includes a deleted or supplier account",
    )
}
