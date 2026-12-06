use super::*;
use crate::cases::commerce::fixtures::{SALES_PATH, SalesFixture};

pub(super) fn sales(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SalesFixture::new(session)?;
    let root = &fixture.base.token;
    let order = fixture.create_draft("IT-ACCESS-REAL-SALE", 2)?;
    let id = text(&order, "id")?;
    let persisted = if case.id == "TC_1596" {
        let version = match order["version"].as_u64() {
            Some(version) => version,
            None => text(&order, "version")?.parse()?,
        };
        let ended = fixture.base.request(
            "POST",
            &format!("{SALES_PATH}/{id}/void"),
            Some(&json!({"version":version})),
        )?;
        expect_field(&ended, "commercial_status", &json!("VOIDED"))?;
        ended
    } else {
        fixture.order(id)?
    };
    let response = exercise(
        case,
        session,
        Some(root),
        &[
            ("sales_account_id", &fixture.base.account),
            ("sales_order_id", id),
            ("editable_sales_order_id", id),
            ("completed_sales_order_id", id),
        ],
    )?;
    ok(&response)?;
    let steps = array(&response["data"], "steps")?;
    for step in steps {
        text(step, "message")?;
    }
    expect_field(find(steps, "layer", "具体单据范围")?, "status", &json!("passed"))?;
    match case.id.as_str() {
        "TC_031" => {
            text(&response["data"], "scope_version")?;
            ensure(
                text(&response["data"], "checked_at")?.contains('T'),
                "scope check lacks a checked-at timestamp",
            )?;
        },
        "TC_1595" => {
            expect_field(find(steps, "layer", "单据状态")?, "status", &json!("passed"))?;
            expect_field(find(steps, "layer", "保存内容")?, "status", &json!("review"))?;
        },
        "TC_1596" => expect_field(find(steps, "layer", "单据状态")?, "status", &json!("blocked"))?,
        id => return Err(format!("unrecognized exact sales access inspection {id}").into()),
    }
    ensure(fixture.order(id)? == persisted, "read-only inspection changed the sales order")
}

pub(super) fn organization(case: &Case, session: &TestSession) -> Result<()> {
    let root = session.login_admin()?;
    let inside = super::organization::create_unit(
        session,
        &root,
        "it-boundary-allowed",
        "授权范围内部门",
        "department",
        None,
    )?;
    let outside = super::organization::create_unit(
        session,
        &root,
        "it-boundary-excluded",
        "授权范围外部门",
        "department",
        None,
    )?;
    let inside = text(&inside, "id")?;
    let outside = text(&outside, "id")?;
    let (manager, _) = provision(
        session,
        &root,
        TEST_ACCOUNT,
        TEST_PASSWORD,
        &[
            "org_unit:list",
            "org_unit:manage",
            "person_query_qualification:manage",
            "admin:list",
            "role:list",
            "data_scope:create",
            "data_scope:list",
        ],
        &[],
    )?;
    let (excluded, _) = provision(session, &root, "it-outside-boundary-person", TEST_PASSWORD, &[], &[])?;
    for (person, org, key) in
        [(&manager, inside, "it-bind-boundary-manager"), (&excluded, outside, "it-bind-outside-member")]
    {
        super::organization::change(
            session,
            &root,
            key,
            "配置组织授权边界测试",
            json!({
                "operation":"transfer_member", "user_id":person, "org_unit_id":org,
            }),
        )?;
    }
    let path = format!("/admin/person-data-scopes/{manager}");
    let scope_before = get_data(session, &root, &path)?;
    ok(&session.request("PUT", &path, Some(&root), Some(&json!({
        "resource":"org_unit", "actions":["list", "manage"], "expected_policy_version":scope_before["policy_version"],
        "grants":[{"actions":["list", "manage"], "terms":[{"scope_type":"organization","target_dimension":"internal_org",
            "target_mode":"explicit","scope_targets":[inside],"include_descendants":true}]}],
    })), 200)?)?;
    let actor = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
    let before = get_data(session, &root, "/admin/org-units")?;
    let visible = get_data(session, &actor, "/admin/org-units")?;
    find(array(&visible, "units")?, "id", inside)?;
    let outside_visible = array(&visible, "units")?.iter().any(|unit| unit["id"] == outside);
    if case.id == "TC_1576" {
        let result = exercise(case, session, Some(&actor), &[])?;
        ok(&result)?;
        for field in ["version", "units", "memberships", "scope_version"] {
            expect_field(&result["data"], field, &visible[field])?;
        }
        find(array(&visible, "memberships")?, "user_id", &manager)?;
        return ensure(
            !outside_visible && array(&visible, "memberships")?.iter().all(|row| row["user_id"] != excluded),
            "scoped organization directory exposed the outside unit or its member",
        );
    }
    ensure(!outside_visible, "test account has not obtained the expected narrow organization range")?;
    let response = if case.id == "TC_1581" {
        let vars = [("run_id", "scoped-department"), ("out_of_scope_organization_id", outside)];
        let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
        payload["expected_version"] = before["version"].clone();
        session.request(&case.method, &case.url, Some(&actor), Some(&payload), case.expected_status)?
    } else {
        exercise(case, session, Some(&actor), &[("outside_scope_account_id", &excluded)])?
    };
    failed(&response, "PERMISSION_DENIED")?;
    expect_field(&response, "data", &Value::Null)?;
    let after = get_data(session, &root, "/admin/org-units")?;
    for field in ["version", "units", "memberships"] {
        expect_field(&after, field, &before[field])?;
    }
    if matches!(case.id.as_str(), "TC_1614" | "TC_1615") {
        ensure(!session.tick_resource_grants()?, "rejected maintenance left a resource grant event pending")?;
    }
    Ok(())
}

pub(super) fn binding(case: &Case, session: &TestSession) -> Result<()> {
    let root = session.login_admin()?;
    let (actor, role) = provision(
        session,
        &root,
        TEST_ACCOUNT,
        TEST_PASSWORD,
        &[
            "authorization_policy:preview",
            "authorization_policy:apply",
            "org_unit:manage",
            "org_unit:list",
            "admin:list",
            "role:list",
            "data_scope:list",
        ],
        &[],
    )?;
    let (managed, _) = provision(session, &root, "it-policy-binding-target", TEST_PASSWORD, &[], &[])?;
    let available = create_role(session, &root, "绑定授权前置角色", &["sales_order:list"], &[])?;
    let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
    let profile = get_data(session, &token, "/account/profile")?;
    expect_field(&profile, "userid", &json!(actor))?;
    expect_field(&profile, "role_ids", &json!([role]))?;
    let document = json!({"version":"1.0", "roles":[], "bindings":[{
        "user_id":managed, "mode":"merge", "role_ids":[available],
    }], "data_scopes":[]});
    let preview = session.request(
        "POST",
        "/admin/authorization-policies/preview",
        Some(&root),
        Some(&document),
        200,
    )?;
    ok(&preview)?;
    let review = &preview["data"];
    let vars = [
        ("managed_account_id", managed.as_str()),
        ("grantable_role_id", available.as_str()),
        ("policy_review_hash", text(review, "review_hash")?),
        ("run_id", "binding-denied"),
    ];
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    payload["expected_policy_version"] = review["policy_version"].clone();
    let snapshot = get_array(session, &root, "/admin/admins")?;
    let before = find(&snapshot, "id", &managed)?;
    let response =
        session.request(&case.method, &case.url, Some(&token), Some(&payload), case.expected_status)?;
    failed(&response, "PERMISSION_DENIED")?;
    let readback = get_array(session, &root, "/admin/admins")?;
    expect_field(find(&readback, "id", &managed)?, "role_ids", &before["role_ids"])
}
