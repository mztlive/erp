use super::*;
use crate::spec::ABSENT_FIXTURE_ID;

pub(super) fn person(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let permissions = match case.id.as_str() {
        "TC_1572" => &[][..],
        "TC_005" => &["work_item:manage", "work_item:list"][..],
        _ => &["work_item:manage"][..],
    };
    let (user, _) = provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, permissions, &[])?;
    let path = format!("/admin/person-data-scopes/{user}");
    let organizations = get_data(session, &admin, "/admin/org-units")?;
    let home = find(array(&organizations, "units")?, "name", "总部")?;
    let org_id = text(home, "id")?;
    let disabled = if case.id == "TC_1573" {
        let unit = organization::create_unit(
            session,
            &admin,
            "scope-seed-disabled",
            "已停用目标部门",
            "department",
            None,
        )?;
        let id = text(&unit, "id")?;
        organization::change(
            session,
            &admin,
            "scope-disable-unit",
            "测试范围不含停用部门",
            json!({"operation":"disable_unit","org_unit_id":id}),
        )?;
        Some(id.to_owned())
    } else {
        None
    };

    let before_initial = get_data(session, &admin, &path)?;
    let stored_term = organization_term(org_id);
    if matches!(case.id.as_str(), "TC_005" | "TC_033" | "TC_1571") {
        let (actions, grants) = if case.id == "TC_005" {
            (
                json!(["list", "manage"]),
                json!([
                    {"actions":["list"],"terms":[stored_term]},
                    {"actions":["manage"],"terms":[stored_term]},
                ]),
            )
        } else {
            (json!(["manage"]), json!([{"actions":["manage"],"terms":[stored_term]}]))
        };
        let saved = session.request(
            "PUT",
            &path,
            Some(&admin),
            Some(&json!({
                "resource":"work_item", "actions":actions, "grants":grants,
                "expected_policy_version": before_initial["policy_version"], "replace_legacy":true,
            })),
            200,
        )?;
        ok(&saved)?;
    }
    if case.id == "TC_1571" {
        let saved = session.request(
            "PUT",
            &format!("/admin/admins/{user}"),
            Some(&admin),
            Some(&json!({"status":"suspended"})),
            200,
        )?;
        ok(&saved)?;
    }

    let profile = get_data(session, &admin, "/account/profile")?;
    let vars = [
        ("managed_account_id", user.as_str()),
        ("disabled_account_id", user.as_str()),
        ("disabled_organization_id", disabled.as_deref().unwrap_or(ABSENT_FIXTURE_ID)),
        ("organization_id", org_id),
        ("admin_account_id", text(&profile, "userid")?),
    ];
    if case.id == "TC_033" {
        let body = exercise(case, session, Some(&admin), &vars)?;
        ok(&body)?;
        let audit = &body["data"];
        let [row] = array(audit, "items")? else {
            return Err("expected one scope-change audit event".into());
        };
        expect_field(audit, "total", &json!(1))?;
        expect_field(row, "actor_id", &profile["userid"])?;
        expect_field(row, "object_type", &json!("person_data_scope"))?;
        expect_field(row, "object_id", &json!(user))?;
        return expect_field(row, "action_type", &json!("person_data_scope.replace"));
    }
    if case.id == "TC_1571" {
        let response = exercise(case, session, Some(&admin), &vars)?;
        ok(&response)?;
        expect_field(&response["data"], "businesses", &json!([]))?;
        return expect_field(
            &find_scope(&response["data"], "manage")?["expression"],
            "alternatives",
            &json!([[stored_term]]),
        );
    }

    let actor = if case.id == "TC_1616" {
        provision(session, &admin, "erp-it-scope-viewer", TEST_PASSWORD, &["admin:list"], &[])?;
        session.login("erp-it-scope-viewer", TEST_PASSWORD)?
    } else {
        admin.clone()
    };
    let before = get_data(session, &admin, &path)?;
    let expected_version = before["policy_version"].as_u64().ok_or("missing policy version before change")?;
    let payload = bind_template(&case.payload, &vars)?;
    let mut payload: Value = serde_json::from_str(&payload)?;
    if case.id != "TC_1575" {
        payload["expected_policy_version"] = json!(expected_version);
    }
    let response =
        session.request(&case.method, &path, Some(&actor), Some(&payload), case.expected_status)?;
    let after = get_data(session, &admin, &path)?;
    match case.id.as_str() {
        "TC_003" | "TC_005" => {
            ok(&response)?;
            expect_field(&response, "data", &Value::Null)?;
            expect_field(&after, "policy_version", &json!(expected_version + 1))?;
            let manage = find_scope(&after, "manage")?;
            expect_field(manage, "user_id", &json!(user))?;
            if case.id == "TC_003" {
                expect_field(&manage["expression"], "alternatives", &json!([[stored_term]]))
            } else {
                expect_field(&manage["expression"], "alternatives", &json!([]))?;
                ensure(
                    find_scope(&after, "list")? == find_scope(&before, "list")?,
                    "clearing manage changed list scope",
                )
            }
        },
        "TC_004" | "TC_1572" | "TC_1573" | "TC_1575" | "TC_1616" => {
            let code = match case.id.as_str() {
                "TC_1575" => "CONFLICT",
                "TC_1616" => "PERMISSION_DENIED",
                _ => "INVALID_REQUEST",
            };
            failed(&response, code)?;
            ensure(before == after, "rejected scope change modified persisted data or policy revision")?;
            let audits =
                get_data(session, &admin, "/admin/audit-events?object_type=person_data_scope&page_size=20")?;
            ensure(
                array(&audits, "items")?.iter().all(|entry| entry["object_id"] != user),
                "rejected scope write created a change audit",
            )
        },
        _ => Err(format!("unknown access scope scenario {}", case.id).into()),
    }
}

fn organization_term(org: &str) -> Value {
    json!({"scope_type":"organization","target_dimension":"internal_org","scope_targets":[org],
        "target_mode":"explicit","include_descendants":false})
}

fn find_scope<'a>(document: &'a Value, action: &str) -> Result<&'a Value> {
    array(document, "items")?
        .iter()
        .find(|item| item["resource"] == "work_item" && item["action"] == action)
        .ok_or_else(|| format!("missing work item scope for {action}").into())
}

pub(super) fn inspect(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let user = if case.id == "TC_1593" {
        ABSENT_FIXTURE_ID.to_owned()
    } else {
        let permissions =
            if case.id == "TC_1594" { &["sales_order:list"][..] } else { &["sales_order:detail"][..] };
        provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, permissions, &[])?.0
    };
    let body = exercise(
        case,
        session,
        Some(&admin),
        &[("sales_account_id", &user), ("missing_account_id", &user), ("sales_order_id", ABSENT_FIXTURE_ID)],
    )?;
    match case.id.as_str() {
        "TC_1592" | "TC_1593" | "TC_1594" => {
            ok(&body)?;
            let steps = array(&body["data"], "steps")?;
            let (layer, status) = match case.id.as_str() {
                "TC_1592" => {
                    expect_field(find(steps, "layer", "操作权限")?, "status", &json!("passed"))?;
                    ("对象上下文", "review")
                },
                "TC_1593" => ("账号", "blocked"),
                _ => ("操作权限", "blocked"),
            };
            let actual = find(steps, "layer", layer)?;
            text(actual, "message")?;
            expect_field(actual, "status", &json!(status))
        },
        "TC_1597" => failed(&body, "INVALID_REQUEST"),
        _ => unreachable!(),
    }
}

pub(super) fn grant_maintenance(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let body = exercise(case, session, Some(&admin), &[])?;
    ok(&body)?;
    if case.id == "TC_051" {
        return expect_field(&body, "data", &Value::Null);
    }
    let data = &body["data"];
    expect_field(data, "dry_run", &json!(true))?;
    expect_field(data, "appended", &json!(0))?;
    for key in ["scanned", "eligible", "appended", "existing", "terminated"] {
        ensure(data[key].is_u64(), &format!("missing backfill count {key}"))?;
    }
    expect_field(data, "invalid", &json!([]))?;
    expect_field(data, "next_cursor", &Value::Null)
}
