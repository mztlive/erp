use super::*;
use crate::spec::ABSENT_FIXTURE_ID;

const ORG_PATH: &str = "/admin/org-units";
const ROOT_UNIT: &str = "集成测试预置部门";
const NEW_UNIT: &str = "测试组织 identity-org";

pub(super) fn management(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    if matches!(case.id.as_str(), "TC_007" | "TC_1617" | "TC_1618") {
        let permissions = if case.id == "TC_007" { &["org_unit:list"][..] } else { &["admin:list"][..] };
        provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, permissions, &[])?;
        let viewer = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
        let body = exercise(case, session, Some(&viewer), &[("run_id", "identity-org")])?;
        if case.id == "TC_007" {
            ok(&body)?;
            expect_field(&body["data"], "units", &json!([]))?;
            return expect_field(&body["data"], "empty_reason", &json!("no_scope"));
        }
        return failed(&body, "PERMISSION_DENIED");
    }

    let state = get_data(session, &admin, ORG_PATH)?;
    let root = if case.id == "TC_1641" {
        create_unit(session, &admin, "org-root", ROOT_UNIT, "department", None)?
    } else {
        find(array(&state, "units")?, "name", "总部")?.clone()
    };
    let root_id = text(&root, "id")?;
    let actor = if matches!(case.id.as_str(), "TC_1633" | "TC_1643" | "TC_1644") {
        let (id, _) = provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
        Some(id)
    } else {
        None
    };
    let vars = [
        ("run_id", "identity-org"),
        ("parent_organization_id", root_id),
        ("organization_id", root_id),
        ("empty_organization_id", root_id),
        ("managed_account_id", actor.as_deref().unwrap_or(ABSENT_FIXTURE_ID)),
        ("current_person_name", ACCOUNT_NAME),
    ];
    if case.id == "TC_012" {
        create_unit(session, &admin, "org-newer", "版本已前进", "department", None)?;
    }
    let duplicate = if matches!(case.id.as_str(), "TC_011" | "TC_1579") {
        Some(change(
            session,
            &admin,
            "IT-ORG-identity-org",
            "集成测试组织设置",
            json!({
                "operation": "create_unit", "name": NEW_UNIT, "kind": "department",
            }),
        )?)
    } else {
        None
    };
    let before = get_data(session, &admin, ORG_PATH)?;
    let response = if case.id == "TC_1641" {
        let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
        payload["expected_version"] = before["version"].clone();
        session.request(&case.method, &case.url, Some(&admin), Some(&payload), case.expected_status)?
    } else {
        exercise(case, session, Some(&admin), &vars)?
    };
    let after = get_data(session, &admin, ORG_PATH)?;
    match case.id.as_str() {
        "TC_008" | "TC_010" | "TC_011" => {
            ok(&response)?;
            let data = &response["data"];
            text(data, "id")?;
            expect_field(&data["before"], "version", &json!(1))?;
            expect_field(&data["after"], "version", &json!(2))?;
            let unit = find(array(&data["after"], "units")?, "name", NEW_UNIT)?;
            expect_field(unit, "kind", &json!("department"))?;
            if case.id == "TC_008" {
                ensure(
                    after["units"] == before["units"] && after["version"] == before["version"],
                    "preview wrote organization data",
                )?;
            } else {
                let units = array(&after, "units")?;
                ensure(
                    units.iter().filter(|node| node["name"] == NEW_UNIT).count() == 1,
                    "organization was not created exactly once",
                )?;
                expect_field(&after, "version", &json!(2))?;
                if let Some(original) = duplicate {
                    expect_field(&response, "data", &original)?;
                }
            }
            Ok(())
        },
        "TC_012" | "TC_1579" | "TC_1644" => {
            failed(&response, "CONFLICT")?;
            ensure(
                after["units"] == before["units"] && after["version"] == before["version"],
                "rejected change modified organization data",
            )?;
            expect_field(&after, "people", &before["people"])
        },
        "TC_1628" | "TC_1632" | "TC_1633" | "TC_1641" | "TC_1643" => {
            ok(&response)?;
            let expected_version = before["version"].as_u64().ok_or("missing organization version")? + 1;
            expect_field(&response["data"]["after"], "version", &json!(expected_version))?;
            expect_field(&after, "version", &json!(expected_version))?;
            let units = array(&after, "units")?;
            match case.id.as_str() {
                "TC_1628" => {
                    let team = find(array(&response["data"]["after"], "units")?, "name", "集成测试团队")?;
                    expect_field(team, "parent_id", &json!(root_id))?;
                    expect_field(team, "kind", &json!("team"))
                },
                "TC_1632" => expect_field(find(units, "id", root_id)?, "name", &json!("测试部门新名称")),
                "TC_1633" => {
                    let leader = &find(units, "id", root_id)?["leader"];
                    expect_field(leader, "user_id", &json!(actor.ok_or("missing leader fixture")?))?;
                    ensure(!leader["assigned_at"].is_null(), "missing leader assignment time")
                },
                "TC_1641" => expect_field(find(units, "id", root_id)?, "enabled", &json!(false)),
                "TC_1643" => {
                    let id = actor.ok_or("missing person fixture")?;
                    let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
                    let profile = get_data(session, &token, "/account/profile")?;
                    expect_field(&profile, "userid", &json!(id))?;
                    expect_field(&profile, "name", &json!("测试人员新姓名"))?;
                    expect_field(&after, "memberships", &before["memberships"])?;
                    let original_role = find(array(&before, "roles")?, "name", ROLE_NAME)?;
                    expect_field(&profile, "role_ids", &json!([original_role["id"]]))
                },
                _ => unreachable!(),
            }
        },
        _ => Err(format!("unknown organization scenario {}", case.id).into()),
    }
}

pub(super) fn leader(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let applicant_role = create_role(session, &admin, "集成测试申请人", &[], &[])?;
    let applicant = create_account(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &applicant_role)?;
    let approvals = match case.id.as_str() {
        "TC_062" | "TC_1678" => &["approval_instance:read"][..],
        _ => &["approval_instance:read", "approval_instance:decide"][..],
    };
    let read_role = create_role(session, &admin, "集成测试审批负责人", approvals, &[])?;
    let leader = create_account(session, &admin, "erp-it-org-leader", TEST_PASSWORD, &read_role)?;
    if case.id == "TC_1678" {
        let decide_role =
            create_role(session, &admin, "集成测试仅审批决定", &["approval_instance:decide"], &[])?;
        ok(&session.request(
            "PUT",
            &format!("/admin/admins/{leader}/role"),
            Some(&admin),
            Some(&json!({"role_ids":[read_role,decide_role]})),
            200,
        )?)?;
    }

    let dept = if case.id == "TC_1675" {
        None
    } else {
        Some(create_unit(session, &admin, "leader-department", "审批测试部门", "department", None)?)
    };
    let parent = dept.as_ref().map(|value| text(value, "id")).transpose()?;
    let team = create_unit(session, &admin, "leader-team", "审批测试团队", "team", parent)?;
    let team_id = text(&team, "id")?;
    let selected = if case.id == "TC_059" { parent.ok_or("missing department")? } else { team_id };
    change(
        session,
        &admin,
        "leader-member",
        "指定申请人所属组织",
        json!({
            "operation": "transfer_member", "user_id": applicant, "org_unit_id": team_id,
        }),
    )?;
    change(
        session,
        &admin,
        "leader-assign",
        "指定测试审批负责人",
        json!({
            "operation": "set_leader", "user_id": leader, "org_unit_id": selected,
        }),
    )?;
    if case.id == "TC_1677" {
        ok(&session.request(
            "PUT",
            &format!("/admin/admins/{leader}"),
            Some(&admin),
            Some(&json!({"status":"suspended"})),
            200,
        )?)?;
    }
    let applicant_token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
    let authorization = format!("Bearer {applicant_token}");
    let received = session.send(&case.method, &case.url, &[("Authorization", &authorization)], None)?;
    received.expect_status(&case.method, &case.url, case.expected_status)?;
    let body = received.json()?;
    expect_field(&body, "status", &json!(case.expected_status))?;
    if matches!(case.id.as_str(), "TC_058" | "TC_059") {
        ok(&body)?;
        expect_field(&body["data"], "name", &json!(ACCOUNT_NAME))?;
        let name = if case.id == "TC_059" { "审批测试部门" } else { "审批测试团队" };
        expect_field(&body["data"], "organization_name", &json!(name))?;
        let cache = received.headers.get("cache-control").and_then(|value| value.to_str().ok());
        return ensure(cache == Some("private, no-store"), "expected private, no-store cache control");
    }
    failed(&body, "INVALID_REQUEST")?;
    expect_field(&body, "data", &Value::Null)?;
    let hint = match case.id.as_str() {
        "TC_062" => "审批读取或决定权限",
        "TC_1675" => "部门",
        "TC_1677" => "负责人",
        "TC_1678" => "角色",
        _ => unreachable!(),
    };
    ensure(text(&body, "errorMessage")?.contains(hint), "unexpected approval leader validation message")
}

pub(super) fn create_unit(
    session: &TestSession,
    admin: &str,
    key: &str,
    name: &str,
    kind: &str,
    parent: Option<&str>,
) -> Result<Value> {
    let result = change(
        session,
        admin,
        key,
        "组织集成测试前置",
        json!({
            "operation": "create_unit", "name": name, "kind": kind, "parent_id": parent,
        }),
    )?;
    Ok(find(array(&result["after"], "units")?, "name", name)?.clone())
}

pub(super) fn change(
    session: &TestSession,
    admin: &str,
    key: &str,
    reason: &str,
    operation: Value,
) -> Result<Value> {
    let state = get_data(session, admin, ORG_PATH)?;
    let response = session.request("POST", "/admin/org-units/change", Some(admin), Some(&json!({
        "expected_version": state["version"], "idempotency_key": key, "reason": reason, "change": operation,
    })), 200)?;
    ok(&response)?;
    Ok(response["data"].clone())
}

pub(super) fn memberships(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let (user, _) = provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
    let (other, _) = provision(session, &admin, "erp-it-other-org-member", TEST_PASSWORD, &[], &[])?;
    let state = get_data(session, &admin, ORG_PATH)?;
    let home_id = text(find(array(&state, "units")?, "name", "总部")?, "id")?;
    let outside = create_unit(session, &admin, "membership-destination", "测试新部门", "department", None)?;
    let outside_id = text(&outside, "id")?;
    let child = match case.id.as_str() {
        "TC_1630" | "TC_1631" => {
            Some(create_unit(session, &admin, "membership-child", "测试子团队", "team", Some(home_id))?)
        },
        _ => None,
    };
    let child_id = child.as_ref().map(|row| text(row, "id")).transpose()?.unwrap_or(ABSENT_FIXTURE_ID);
    if case.id == "TC_1629" {
        change(
            session,
            &admin,
            "membership-disable",
            "夹具停用部门",
            json!({"operation":"disable_unit","org_unit_id":outside_id}),
        )?;
    }
    if matches!(case.id.as_str(), "TC_1580" | "TC_1636" | "TC_1637" | "TC_1638" | "TC_1640") {
        assign(session, &admin, &user, home_id, "membership-original")?;
        if matches!(case.id.as_str(), "TC_1636" | "TC_1640") {
            // The previous affiliation must have started before the whole-second command timestamp.
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    if case.id == "TC_1630" {
        assign(session, &admin, &user, child_id, "membership-child-user")?;
    }
    if case.id == "TC_1634" {
        change(
            session,
            &admin,
            "membership-original-leader",
            "夹具设置原负责人",
            json!({"operation":"set_leader","org_unit_id":home_id,"user_id":user}),
        )?;
    }
    if case.id == "TC_1635" || case.id == "TC_1638" {
        let stored = session.request(
            "PUT",
            &format!("/admin/admins/{other}"),
            Some(&admin),
            Some(&json!({"status":"suspended"})),
            200,
        )?;
        ok(&stored)?;
    }
    let before = get_data(session, &admin, ORG_PATH)?;
    let moved = if case.id == "TC_1631" { home_id } else { child_id };
    let fields = [
        ("run_id", "memberships"),
        ("managed_account_id", user.as_str()),
        ("second_managed_account_id", other.as_str()),
        ("disabled_account_id", other.as_str()),
        ("organization_id", home_id),
        ("populated_organization_id", home_id),
        ("moving_organization_id", moved),
        ("descendant_organization_id", child_id),
        ("new_parent_organization_id", outside_id),
        ("disabled_organization_id", outside_id),
        ("destination_organization_id", outside_id),
    ];
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &fields)?)?;
    // Prepare related units and memberships through the real API before taking the command's version.
    payload["expected_version"] = before["version"].clone();
    let body =
        session.request(&case.method, &case.url, Some(&admin), Some(&payload), case.expected_status)?;
    let after = get_data(session, &admin, ORG_PATH)?;
    let units = array(&after, "units")?;
    let memberships = array(&after, "memberships")?;
    if case.expected_status >= 400 {
        failed(&body, if case.expected_status == 409 { "CONFLICT" } else { "INVALID_REQUEST" })?;
        ensure(
            before["version"] == after["version"]
                && before["units"] == after["units"]
                && before["memberships"] == after["memberships"],
            "rejected organization operation changed persisted state",
        )?;
        if case.id == "TC_1580" {
            expect_field(find(units, "id", home_id)?, "enabled", &json!(true))?;
        }
        return Ok(());
    }
    ok(&body)?;
    let expected_version = before["version"].as_u64().ok_or("missing organization change version")? + 1;
    expect_field(&after, "version", &json!(expected_version))?;
    expect_field(&body["data"]["after"], "version", &json!(expected_version))?;
    match case.id.as_str() {
        "TC_1630" => {
            expect_field(find(units, "id", child_id)?, "parent_id", &json!(outside_id))?;
            expect_field(&after, "memberships", &before["memberships"])
        },
        "TC_1634" => {
            expect_field(find(units, "id", home_id)?, "leader", &Value::Null)?;
            expect_field(&after, "memberships", &before["memberships"])
        },
        "TC_1636" => {
            let history = array(&body["data"]["after"], "memberships")?;
            let old = history
                .iter()
                .find(|row| row["user_id"] == user && row["org_unit_id"] == home_id)
                .ok_or("historic affiliation is missing")?;
            let new = memberships
                .iter()
                .find(|row| row["user_id"] == user && row["org_unit_id"] == outside_id)
                .ok_or("new affiliation is missing")?;
            expect_field(old, "valid_to", &new["valid_from"])?;
            expect_field(new, "valid_to", &Value::Null)
        },
        "TC_1639" => {
            let first = find(memberships, "user_id", &user)?;
            let second = find(memberships, "user_id", &other)?;
            for row in [first, second] {
                expect_field(row, "org_unit_id", &json!(outside_id))?;
                expect_field(row, "valid_to", &Value::Null)?;
            }
            expect_field(first, "valid_from", &second["valid_from"])
        },
        "TC_1640" => {
            let history = array(&body["data"]["after"], "memberships")?;
            let old = find(history, "user_id", &user)?;
            let original = find(array(&before, "memberships")?, "user_id", &user)?;
            expect_field(old, "id", &original["id"])?;
            ensure(!old["valid_to"].is_null(), "ending an affiliation did not close its interval")?;
            ensure(
                history.iter().filter(|row| row["user_id"] == user).count() == 1,
                "ending an affiliation created a replacement",
            )
        },
        _ => unreachable!(),
    }
}

fn assign(session: &TestSession, admin: &str, user: &str, org: &str, key: &str) -> Result<()> {
    change(
        session,
        admin,
        key,
        "设置夹具成员的当前部门",
        json!({"operation":"transfer_member","user_id":user,"org_unit_id":org}),
    )?;
    Ok(())
}
