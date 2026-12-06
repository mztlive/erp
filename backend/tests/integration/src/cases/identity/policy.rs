use super::*;

const POLICY_ROLE: &str = "policy-it-identity";
const PREVIEW: &str = "/admin/authorization-policies/preview";
const APPLY: &str = "/admin/authorization-policies/apply";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    if matches!(case.id.as_str(), "TC_042" | "TC_1606") {
        return export(case, session, &admin);
    }
    let document = json!({
        "version": "1.0",
        "roles": [{"id": POLICY_ROLE, "name": "测试权限角色", "mode": "merge", "permissions": ["sales_order:list"]}],
        "bindings": [],
        "data_scopes": [],
    });
    let roles = get_array(session, &admin, "/admin/roles")?;
    ensure(roles.iter().all(|role| role["id"] != POLICY_ROLE), "policy role is already present in fixture")?;
    if matches!(case.id.as_str(), "TC_035" | "TC_037" | "TC_038") {
        let body = exercise(case, session, Some(&admin), &[("run_id", "identity")])?;
        ok(&body)?;
        let preview = &body["data"];
        let changes = array(preview, "changes")?;
        let normalized = &preview["document"];
        expect_field(normalized, "version", &json!("1.0"))?;
        text(preview, "review_hash")?;
        ensure(preview["policy_version"].is_u64(), "policy version is not a number")?;
        if case.id == "TC_038" {
            ensure(changes.is_empty(), "empty policy document produced changes")?;
            expect_field(normalized, "roles", &json!([]))?;
        } else {
            let role = find(array(normalized, "roles")?, "id", POLICY_ROLE)?;
            expect_field(role, "permissions", &json!(["sales_order:list"]))?;
            let [change] = changes else { return Err("expected precisely one previewed role change".into()) };
            expect_field(change, "target", &json!(POLICY_ROLE))?;
            expect_field(change, "kind", &json!("role"))?;
            expect_field(change, "before", &Value::Null)?;
            expect_field(&change["after"], "permissions", &json!(["sales_order:list"]))?;
        }
        return ensure(
            get_array(session, &admin, "/admin/roles")? == roles,
            "preview or validation persisted the role",
        );
    }

    let first_preview = preview_document(session, &admin, &document)?;
    let first_version = version(&first_preview)?;
    let first_hash = text(&first_preview, "review_hash")?;
    let key = "IT-POLICY-identity";
    let baseline = if matches!(case.id.as_str(), "TC_040" | "TC_1603" | "TC_1604") {
        let original_key = if case.id == "TC_1604" { "IT-POLICY-seed" } else { key };
        Some(apply_document(session, &admin, &document, first_version, first_hash, original_key)?)
    } else {
        None
    };
    let review = if case.id == "TC_1604" {
        let now = preview_document(session, &admin, &document)?;
        expect_field(&now, "changes", &json!([]))?;
        now
    } else {
        first_preview
    };
    let policy_version = version(&review)?;
    let hash = text(&review, "review_hash")?;
    if case.id == "TC_041" {
        create_role(session, &admin, "推进审核版本的角色", &[], &[])?;
        let current = preview_document(session, &admin, &document)?;
        ensure(version(&current)? > policy_version, "fixture did not advance policy version")?;
    }
    let payload = bind_template(&case.payload, &[("run_id", "identity"), ("policy_review_hash", hash)])?;
    let mut payload: Value = serde_json::from_str(&payload)?;
    // Setup may already have advanced the version. Use the snapshot read by the scenario.
    payload["expected_policy_version"] = json!(policy_version);
    let response =
        session.request(&case.method, &case.url, Some(&admin), Some(&payload), case.expected_status)?;
    let roles = get_array(session, &admin, "/admin/roles")?;
    match case.id.as_str() {
        "TC_039" | "TC_040" | "TC_1604" => {
            ok(&response)?;
            let receipt = &response["data"];
            let command_id = text(receipt, "command_id")?;
            let expected_changes = if case.id == "TC_1604" { 0 } else { 1 };
            expect_field(receipt, "change_count", &json!(expected_changes))?;
            expect_field(receipt, "policy_version", &json!(policy_version + expected_changes))?;
            expect_field(receipt, "replayed", &json!(case.id == "TC_040"))?;
            if case.id == "TC_040" {
                let original = baseline.as_ref().ok_or("missing original authorization receipt")?;
                expect_field(receipt, "command_id", &original["command_id"])?;
                verify_single_audit(session, &admin, command_id)?;
            }
            ensure(
                roles.iter().filter(|role| role["id"] == POLICY_ROLE).count() == 1,
                "expected exactly one policy role",
            )?;
            expect_field(find(&roles, "id", POLICY_ROLE)?, "permissions", &json!(["sales_order:list"]))
        },
        "TC_041" | "TC_1602" | "TC_1603" => {
            failed(&response, "CONFLICT")?;
            if case.id == "TC_1603" {
                let existing = find(&roles, "id", POLICY_ROLE)?;
                expect_field(existing, "name", &json!("测试权限角色"))?;
                expect_field(existing, "permissions", &json!(["sales_order:list"]))?;
                verify_single_audit(
                    session,
                    &admin,
                    text(baseline.as_ref().ok_or("missing original authorization receipt")?, "command_id")?,
                )
            } else {
                ensure(
                    roles.iter().all(|role| role["id"] != POLICY_ROLE),
                    "rejected policy command wrote a role",
                )
            }
        },
        _ => Err(format!("unknown authorization policy scenario {}", case.id).into()),
    }
}

fn export(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let selected = create_role(session, admin, "集成测试所选角色", &["sales_order:list"], &[])?;
    create_role(session, admin, "集成测试未选角色", &["admin:list"], &[])?;
    let body = exercise(case, session, Some(admin), &[("exportable_role_id", &selected)])?;
    if case.id == "TC_1606" {
        failed(&body, "INVALID_REQUEST")?;
        return expect_field(&body, "data", &Value::Null);
    }
    ok(&body)?;
    let data = &body["data"];
    let [role] = array(&data["document"], "roles")? else {
        return Err("export did not contain exactly the selected role".into());
    };
    expect_field(role, "id", &json!(selected))?;
    expect_field(role, "permissions", &json!(["sales_order:list"]))?;
    expect_field(&data["document"], "bindings", &json!([]))?;
    expect_field(&data["document"], "data_scopes", &json!([]))?;
    let profile = get_data(session, admin, "/account/profile")?;
    expect_field(data, "policy_version", &profile["policy_version"])
}

fn preview_document(session: &TestSession, admin: &str, document: &Value) -> Result<Value> {
    let body = session.request("POST", PREVIEW, Some(admin), Some(document), 200)?;
    ok(&body)?;
    Ok(body["data"].clone())
}

fn apply_document(
    session: &TestSession,
    admin: &str,
    document: &Value,
    version: u64,
    hash: &str,
    key: &str,
) -> Result<Value> {
    let body = session.request(
        "POST",
        APPLY,
        Some(admin),
        Some(&json!({
            "document":document,"expected_policy_version":version,"review_hash":hash,"idempotency_key":key,
        })),
        200,
    )?;
    ok(&body)?;
    Ok(body["data"].clone())
}

fn version(preview: &Value) -> Result<u64> {
    preview["policy_version"].as_u64().ok_or_else(|| "missing policy version".into())
}

fn verify_single_audit(session: &TestSession, admin: &str, command_id: &str) -> Result<()> {
    let audit =
        get_data(session, admin, "/admin/audit-events?object_type=authorization_policy&page_size=100")?;
    ensure(
        array(&audit, "items")?
            .iter()
            .filter(|event| {
                event["object_id"] == command_id && event["action_type"] == "authorization_policy.apply"
            })
            .count()
            == 1,
        "expected one policy application audit",
    )
}
