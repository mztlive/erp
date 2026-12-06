use super::*;
use crate::spec::ABSENT_FIXTURE_ID;

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    match case.id.as_str() {
        "TC_1051" | "TC_1053" => list(case, session, &admin),
        "TC_1054" | "TC_1055" | "TC_2851" | "TC_2852" => create(case, session, &admin),
        "TC_1056" | "TC_1057" | "TC_1058" | "TC_1059" | "TC_1060" | "TC_1061" | "TC_1062" | "TC_2853"
        | "TC_2854" | "TC_2855" => change(case, session, &admin),
        "TC_1063" | "TC_1064" | "TC_1065" | "TC_1066" | "TC_1067" | "TC_1068" | "TC_2857" | "TC_2858"
        | "TC_2860" | "TC_2861" => templates(case, session, &admin),
        _ => Err(format!("unknown role scenario {}", case.id).into()),
    }
}

fn list(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let (_, role) = provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, &["admin:list"], &["WB-01"])?;
    if case.id == "TC_1053" {
        let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
        let response = exercise(case, session, Some(&token), &[])?;
        failed(&response, "PERMISSION_DENIED")?;
        return expect_field(&response, "requiredPermission", &json!("role:assignable_list"));
    }
    let body = exercise(case, session, Some(admin), &[])?;
    ok(&body)?;
    let items = array(&body, "data")?;
    let custom = find(items, "id", &role)?;
    expect_field(custom, "name", &json!(ROLE_NAME))?;
    expect_field(custom, "system", &json!(false))?;
    expect_field(custom, "permissions", &json!(["admin:list"]))?;
    expect_field(custom, "workbenches", &json!(["WB-01"]))?;
    ensure(custom["created_at"].as_u64().is_some_and(|time| time > 0), "missing role creation time")?;
    expect_field(find(items, "id", "role-root")?, "system", &json!(true))
}

fn role_record(session: &TestSession, admin: &str, id: &str) -> Result<Value> {
    let roles = get_array(session, admin, "/admin/roles")?;
    Ok(find(&roles, "id", id)?.clone())
}

fn create(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let before = get_array(session, admin, "/admin/roles")?;
    let response = exercise(case, session, Some(admin), &[])?;
    match case.id.as_str() {
        "TC_1054" | "TC_2851" => {
            ok(&response)?;
            let id = text(&response, "data")?;
            let record = role_record(session, admin, id)?;
            let (name, workbenches) = if case.id == "TC_2851" {
                ("集成测试角色补充", json!(["WB-01"]))
            } else {
                ("集成测试普通角色", json!([]))
            };
            expect_field(&record, "name", &json!(name))?;
            expect_field(&record, "permissions", &json!(["admin:list"]))?;
            expect_field(&record, "workbenches", &workbenches)?;
            if case.id == "TC_2851" {
                let user_id = create_account(session, admin, TEST_ACCOUNT, TEST_PASSWORD, id)?;
                let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
                let profile = get_data(session, &token, "/account/profile")?;
                expect_field(&profile, "userid", &json!(user_id))?;
                expect_field(&profile, "permissions", &json!(["admin:list"]))?;
                expect_field(&profile, "workbenches", &json!([]))?;
            }
            Ok(())
        },
        "TC_1055" | "TC_2852" => {
            if case.id == "TC_1055" {
                invalid_field(&response, "INVALID_REQUEST", "name")?;
            } else {
                failed(&response, "REQUEST_FIELD_INVALID")?;
            }
            ensure(get_array(session, admin, "/admin/roles")? == before, "invalid request created a role")
        },
        _ => unreachable!(),
    }
}

fn change(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let (account_id, id) =
        provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, &["admin:list"], &["WB-01"])?;
    let before = role_record(session, admin, &id)?;
    let saved_root = role_record(session, admin, "role-root")?;
    let actor_token = if case.id == "TC_2855" {
        provision(session, admin, "erp-it-role-editor", TEST_PASSWORD, &["role:update", "admin:list"], &[])?;
        session.login("erp-it-role-editor", TEST_PASSWORD)?
    } else {
        admin.to_owned()
    };
    let response = exercise(
        case,
        session,
        Some(&actor_token),
        &[("custom_role_id", &id), ("system_role_id", "role-root"), ("missing_role_id", ABSENT_FIXTURE_ID)],
    )?;
    match case.id.as_str() {
        "TC_1056" | "TC_1057" | "TC_2854" => {
            ok(&response)?;
            expect_field(&response, "data", &Value::Null)?;
            let mut expected = before;
            if case.id == "TC_1056" {
                expected["name"] = json!("集成测试角色已更新");
                expected["permissions"] = json!([]);
            } else if case.id == "TC_2854" {
                expected["workbenches"] = json!(["WB-02"]);
            }
            ensure(
                role_record(session, admin, &id)? == expected,
                "role update did not persist expected fields",
            )?;
            if case.id != "TC_1056" {
                let entries =
                    audit_items(session, admin, "resource_type=role&action=role.update&success=true")?;
                ensure(
                    entries.iter().any(|entry| entry["resource_id"] == id && entry["success"] == true),
                    "missing successful role update audit",
                )?;
            }
            Ok(())
        },
        "TC_1058" | "TC_1061" => {
            failed(&response, "PERMISSION_DENIED")?;
            ensure(text(&response, "errorMessage")?.contains("系统角色"), "wrong system-role restriction")?;
            ensure(role_record(session, admin, "role-root")? == saved_root, "system role changed")
        },
        "TC_1059" | "TC_1062" => {
            failed(&response, "NOT_FOUND")?;
            ensure(text(&response, "errorMessage")?.contains("角色"), "wrong missing-role message")
        },
        "TC_1060" => {
            ok(&response)?;
            expect_field(&response, "data", &Value::Null)?;
            let roles = get_array(session, admin, "/admin/roles")?;
            ensure(roles.iter().all(|role| role["id"] != id), "deleted role remains listed")?;
            let accounts = get_array(session, admin, "/admin/admins")?;
            expect_field(find(&accounts, "id", &account_id)?, "role_ids", &json!([]))?;
            let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
            let profile = get_data(session, &token, "/account/profile")?;
            expect_field(&profile, "permissions", &json!([]))
        },
        "TC_2853" | "TC_2855" => {
            let code = if case.id == "TC_2853" { "REQUEST_FIELD_INVALID" } else { "PERMISSION_DENIED" };
            failed(&response, code)?;
            ensure(role_record(session, admin, &id)? == before, "rejected change modified role")
        },
        _ => unreachable!(),
    }
}

fn catalog(session: &TestSession, token: &str) -> Result<Value> {
    get_data(session, token, "/admin/role-templates")
}

fn template<'a>(catalog: &'a Value, id: &str) -> Result<&'a Value> {
    find(array(catalog, "templates")?, "id", id)
}

fn prepare_generated(session: &TestSession, admin: &str) -> Result<()> {
    let before = catalog(session, admin)?;
    expect_field(template(&before, "role-sales")?, "state", &json!("missing"))?;
    let response = session.request(
        "POST",
        "/admin/role-templates/generate",
        Some(admin),
        Some(&json!({"template_ids":["role-sales"],"expected_policy_version":before["policy_version"]})),
        200,
    )?;
    ok(&response)?;
    let data = find(array(&response, "data")?, "id", "role-sales")?;
    expect_field(data, "created", &json!(true))?;
    expect_field(data, "state", &json!("existing"))
}

fn templates(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    if matches!(case.id.as_str(), "TC_1065" | "TC_2860") {
        prepare_generated(session, admin)?;
        if case.id == "TC_2860" {
            ok(&session.request("DELETE", "/admin/roles/role-sales", Some(admin), None, 200)?)?;
        }
    }
    let original_roles = get_array(session, admin, "/admin/roles")?;
    let initial_catalog = catalog(session, admin)?;
    let permissions = match case.id.as_str() {
        "TC_1063" | "TC_2861" => Some(vec!["role:list"]),
        "TC_2858" => {
            let mut sales_permissions: Vec<_> =
                array(template(&initial_catalog, "role-sales")?, "permissions")?
                    .iter()
                    .filter_map(Value::as_str)
                    .collect();
            sales_permissions.extend(["role:list", "role:create"]);
            Some(sales_permissions)
        },
        _ => None,
    };
    let token = if let Some(permissions) = permissions {
        provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, &permissions, &[])?;
        session.login(TEST_ACCOUNT, TEST_PASSWORD)?
    } else {
        admin.to_owned()
    };
    let current = catalog(session, &token)?;
    let policy_version = current["policy_version"].as_u64().ok_or("missing template policy version")?;
    if case.id == "TC_1066" {
        create_role(session, admin, ROLE_NAME, &[], &[])?;
        let newer = catalog(session, admin)?;
        ensure(
            newer["policy_version"].as_u64().is_some_and(|value| value > policy_version),
            "fixture did not advance policy",
        )?;
    }
    let response = if case.method == "GET" {
        exercise(case, session, Some(&token), &[])?
    } else {
        let rendered = bind_template(
            &case.payload,
            &[
                ("role_policy_version", &policy_version.to_string()),
                ("stale_role_policy_version", &policy_version.to_string()),
            ],
        )?;
        let mut payload: Value = serde_json::from_str(&rendered)?;
        payload["expected_policy_version"] = json!(policy_version);
        session.request(&case.method, &case.url, Some(&token), Some(&payload), case.expected_status)?
    };
    match case.id.as_str() {
        "TC_1063" => {
            ok(&response)?;
            let data = &response["data"];
            expect_field(data, "policy_version", &json!(policy_version))?;
            template(data, "role-sales")?;
            for option in array(data, "templates")? {
                text(option, "id")?;
                text(option, "state")?;
                array(option, "permissions")?;
                expect_field(option, "can_generate", &json!(false))?;
            }
            Ok(())
        },
        "TC_1064" | "TC_1065" | "TC_2860" => {
            ok(&response)?;
            let data = find(array(&response, "data")?, "id", "role-sales")?;
            expect_field(data, "created", &json!(case.id == "TC_1064"))?;
            let status = if case.id == "TC_2860" { "deleted" } else { "existing" };
            expect_field(data, "state", &json!(status))?;
            if case.id == "TC_2860" {
                ensure(
                    get_array(session, admin, "/admin/roles")? == original_roles,
                    "template generation restored a deleted role",
                )?;
            } else {
                let persisted = role_record(session, admin, "role-sales")?;
                expect_field(data, "name", &persisted["name"])?;
                if case.id == "TC_1065" {
                    ensure(
                        persisted == *find(&original_roles, "id", "role-sales")?,
                        "template replay changed an existing role",
                    )?;
                }
            }
            Ok(())
        },
        "TC_1066" | "TC_1067" | "TC_1068" | "TC_2857" | "TC_2858" | "TC_2861" => {
            let code = match case.expected_status {
                409 => "CONFLICT",
                403 => "PERMISSION_DENIED",
                _ => "INVALID_REQUEST",
            };
            failed(&response, code)?;
            if case.id == "TC_2861" {
                expect_field(&response, "requiredPermission", &json!("role:create"))?;
                expect_field(template(&current, "role-sales")?, "can_generate", &json!(false))?;
            }
            let after = catalog(session, admin)?;
            expect_field(template(&after, "role-sales")?, "state", &json!("missing"))?;
            if case.id == "TC_2858" {
                expect_field(template(&after, "role-warehouse")?, "state", &json!("missing"))?;
            }
            Ok(())
        },
        _ => unreachable!(),
    }
}
