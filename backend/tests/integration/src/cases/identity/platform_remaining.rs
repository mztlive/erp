use std::thread;
use std::time::Duration;

use super::*;
use crate::spec::CaseHandler;

const PLATFORM_USER: &str = "erp-it-platform-actor";
const ASSIGNABLE: &str = "/admin/roles/assignable";
const ROLES: &str = "/admin/roles";
const IDENTITY_GATE: &str = "X-Erp-It-Identity-Gate";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(module, id, expected_contract)| RegisteredCase {
            module,
            id,
            expected_contract,
            handler: CaseHandler::Scenario(run),
        })
        .collect()
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    match case.module.as_str() {
        "authentication" => authentication(case, session),
        "roles" => roles(case, session),
        "admin_accounts" => create_with_disabled_role(case, session),
        "approval_process" => approvals::retire_definition(case, session),
        "account_profile" => profile(case, session),
        _ => Err(format!("unrecognized platform case {}", case.id).into()),
    }
}

fn fixture(session: &TestSession, command: Value) -> Result<Value> {
    session
        .change_platform_fixture(command)
        .map_err(|error| format!("CSV_BLOCKED isolated platform-state prerequisite: {error}").into())
}

fn disable_role(session: &TestSession, id: &str) -> Result<()> {
    fixture(session, json!({"operation":"disabled_role","id":id}))?;
    Ok(())
}

fn assign_roles(session: &TestSession, admin: &str, id: &str, roles: &[&str]) -> Result<()> {
    ok(&session.request(
        "PUT",
        &format!("/admin/admins/{id}/role"),
        Some(admin),
        Some(&json!({"role_ids":roles})),
        200,
    )?)
}

fn profile(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    if case.id == "TC_1672" {
        return profile_policy_change(case, session, &admin);
    }
    if matches!(case.id.as_str(), "TC_1674" | "TC_1676") {
        return historical_team(case, session, &admin);
    }
    let (id, active) = provision(
        session,
        &admin,
        PLATFORM_USER,
        TEST_PASSWORD,
        &["sales_order:list", "sales_inquiry:list", "work_item:list"],
        &["WB-01"],
    )?;
    if case.id == "TC_1670" {
        let other = create_account(session, &admin, "erp-it-platform-other", TEST_PASSWORD, &active)?;
        fixture(session, json!({"operation":"padded_avatar","id":id}))?;
        fixture(session, json!({"operation":"blank_avatar","id":other}))?;
        let token = session.login(PLATFORM_USER, TEST_PASSWORD)?;
        let response = exercise(case, session, Some(&token), &[])?;
        ok(&response)?;
        expect_field(&response["data"], "userid", &json!(id))?;
        expect_field(&response["data"], "avatar", &json!("https://example.invalid/avatar.png"))?;
        let other_token = session.login("erp-it-platform-other", TEST_PASSWORD)?;
        let second = exercise(case, session, Some(&other_token), &[])?;
        ok(&second)?;
        expect_field(&second["data"], "userid", &json!(other))?;
        return expect_field(&second["data"], "avatar", &Value::Null);
    }
    let disabled = create_role(
        session,
        &admin,
        "待停用采购工作台",
        &["purchase_order:list", "work_item:list"],
        &["WB-02"],
    )?;
    assign_roles(session, &admin, &id, &[&active, &disabled])?;
    let token = session.login(PLATFORM_USER, TEST_PASSWORD)?;
    let before = get_data(session, &token, "/account/profile")?;
    for role in [&active, &disabled] {
        ensure(array(&before, "role_ids")?.contains(&json!(role)), "fixture member lacked an assigned role")?;
    }
    disable_role(session, &disabled)?;
    let response = exercise(case, session, Some(&token), &[])?;
    ok(&response)?;
    expect_field(&response["data"], "userid", &json!(id))?;
    expect_field(&response["data"], "workbenches", &json!(["WB-01"]))
}

fn gate(session: &TestSession, command: &str, key: &str, phase: Option<&str>) -> Result<()> {
    let mut body = json!({"command":command,"key":key});
    if let Some(phase) = phase {
        body["phase"] = json!(phase);
    }
    session
        .change_identity_gate_fixture(body)
        .map_err(|error| format!("CSV_BLOCKED isolated identity phase {command} for {key}: {error}"))?;
    Ok(())
}

fn profile_policy_change(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let (_, role) = provision(session, admin, PLATFORM_USER, TEST_PASSWORD, &[], &[])?;
    let token = session.login(PLATFORM_USER, TEST_PASSWORD)?;
    let initial = get_data(session, &token, "/account/profile")?;
    let revision = initial["policy_version"].as_u64().ok_or("missing policy revision")?;
    let gate_key = "profile-policy-read";
    gate(session, "arm", gate_key, Some("profile_policy_read"))?;
    let authorization = format!("Bearer {token}");
    thread::scope(|scope| {
        let request = scope.spawn(|| {
            session.send(
                &case.method,
                &case.url,
                &[("Authorization", &authorization), (IDENTITY_GATE, gate_key)],
                None,
            )
        });
        let change = (|| {
            gate(session, "wait", gate_key, None)?;
            ok(&session.request(
                "PUT",
                &format!("{ROLES}/{role}"),
                Some(admin),
                Some(&json!({"permissions":["admin:list"]})),
                200,
            )?)?;
            let new_profile = get_data(session, &token, "/account/profile")?;
            ensure(
                new_profile["policy_version"].as_u64().is_some_and(|current| current > revision),
                "a committed role policy edit did not advance the policy version",
            )
        })();
        let release = gate(session, "release", gate_key, None);
        let response = request.join().map_err(|_| "profile reader thread unexpectedly panicked")?;
        change?;
        release?;
        let response = response?;
        response.expect_status(&case.method, &case.url, case.expected_status)?;
        let body = response.json()?;
        failed(&body, "DATA_SCOPE_CHANGED")?;
        expect_field(&body, "data", &Value::Null)
    })
}

fn historical_team(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let (user, _) = provision(session, admin, PLATFORM_USER, TEST_PASSWORD, &[], &[])?;
    let (leader, _) = provision(
        session,
        admin,
        "erp-it-platform-leader",
        TEST_PASSWORD,
        &["approval_instance:read", "approval_instance:decide"],
        &[],
    )?;
    let department = organization::create_unit(
        session,
        admin,
        "it-platform-department",
        "有效测试部门",
        "department",
        None,
    )?;
    let dep = text(&department, "id")?;
    let team =
        organization::create_unit(session, admin, "it-platform-team", "当前测试团队", "team", Some(dep))?;
    let id = text(&team, "id")?;
    organization::change(
        session,
        admin,
        "it-platform-team-member",
        "真实的测试团队关系",
        json!({"operation":"transfer_member","user_id":user,"org_unit_id":id}),
    )?;
    organization::change(
        session,
        admin,
        "it-platform-team-leader",
        "真实的测试团队负责人",
        json!({"operation":"set_leader","user_id":leader,"org_unit_id":id}),
    )?;
    let token = session.login(PLATFORM_USER, TEST_PASSWORD)?;
    let before = get_data(session, &token, &case.url)?;
    expect_field(&before, "organization_name", &json!("当前测试团队"))?;
    if case.id == "TC_1674" {
        fixture(session, json!({"operation":"disabled_organization","id":dep}))?;
    } else {
        fixture(session, json!({"operation":"future_leader","id":id,"leader":leader}))?;
    }
    let response = exercise(case, session, Some(&token), &[])?;
    failed(&response, "INVALID_REQUEST")?;
    expect_field(&response, "data", &Value::Null)?;
    let hint = if case.id == "TC_1674" { "所属组织" } else { "负责人" };
    ensure(text(&response, "errorMessage")?.contains(hint), "wrong historical organization error")
}

fn create_with_disabled_role(case: &Case, session: &TestSession) -> Result<()> {
    let root = session.login_admin()?;
    let role = create_role(session, &root, "可分配的普通角色", &["admin:list"], &[])?;
    let disabled = create_role(session, &root, "当前停用的角色", &[], &[])?;
    disable_role(session, &disabled)?;
    let available = get_array(session, &root, ASSIGNABLE)?;
    find(&available, "id", &role)?;
    ensure(available.iter().all(|row| row["id"] != disabled), "fixture role is still assignable")?;
    let before = get_array(session, &root, "/admin/admins")?;
    let audit = audit_items(session, &root, "resource_type=account&action=admin.create&success=true")?;
    let response = exercise(
        case,
        session,
        Some(&root),
        &[
            ("new_admin_account", PLATFORM_USER),
            ("assignable_role_id", &role),
            ("disabled_role_id", &disabled),
        ],
    )?;
    failed(&response, "BUSINESS_RULE_BLOCKED")?;
    expect_field(&response, "data", &Value::Null)?;
    ensure(
        get_array(session, &root, "/admin/admins")? == before,
        "rejected creation changed the administrator directory or bindings",
    )?;
    ensure(
        audit_items(session, &root, "resource_type=account&action=admin.create&success=true")? == audit,
        "rejected administrator creation emitted a successful audit entry",
    )
}

fn roles(case: &Case, session: &TestSession) -> Result<()> {
    let root = session.login_admin()?;
    if case.id == "TC_2859" {
        return regenerate_disabled_template(case, session, &root);
    }
    let child = create_role(session, &root, "当前启用的普通角色", &["admin:list"], &[])?;
    if case.id == "TC_1052" {
        let disabled = create_role(session, &root, "当前停用的普通角色", &["admin:list"], &[])?;
        disable_role(session, &disabled)?;
        let response = exercise(case, session, Some(&root), &[])?;
        ok(&response)?;
        let rows = array(&response, "data")?;
        expect_field(find(rows, "id", &child)?, "system", &json!(false))?;
        return ensure(
            rows.iter().all(|row| row["id"] != "role-root" && row["id"] != disabled),
            "system or disabled role was presented as assignable",
        );
    }
    let parent = create_role(session, &root, "覆盖的继承角色", &["customer:list"], &[])?;
    let excluded = create_role(session, &root, "直接权限被覆盖的额外角色", &["admin:list"], &[])?;
    let outside = create_role(session, &root, "超出操作者范围的继承角色", &["supplier:list"], &[])?;
    let target = create_account(session, &root, "erp-it-platform-outside", TEST_PASSWORD, &excluded)?;
    fixture(session, json!({"operation":"role_inheritance","child":child,"parent":parent}))?;
    fixture(session, json!({"operation":"role_inheritance","child":excluded,"parent":outside}))?;
    provision(
        session,
        &root,
        PLATFORM_USER,
        TEST_PASSWORD,
        &["role:list", "role:delete", "role:assignable_list", "admin:list", "customer:list"],
        &[],
    )?;
    if case.id == "TC_2849" {
        let response = exercise(case, session, Some(&root), &[])?;
        ok(&response)?;
        let rows = array(&response, "data")?;
        expect_field(find(rows, "id", "role-root")?, "system", &json!(true))?;
        let item = find(rows, "id", &child)?;
        expect_field(item, "system", &json!(false))?;
        return expect_field(item, "permissions", &json!(["admin:list"]));
    }
    let token = session.login(PLATFORM_USER, TEST_PASSWORD)?;
    let target_token = session.login("erp-it-platform-outside", TEST_PASSWORD)?;
    let target_profile = get_data(session, &target_token, "/account/profile")?;
    ensure(
        array(&target_profile, "permissions")?.contains(&json!("supplier:list")),
        "fixture did not load the target's inherited permission",
    )?;
    if case.id == "TC_2850" {
        let response = exercise(case, session, Some(&token), &[])?;
        ok(&response)?;
        let rows = array(&response, "data")?;
        expect_field(find(rows, "id", &child)?, "permissions", &json!(["admin:list"]))?;
        return ensure(
            rows.iter().all(|row| row["id"] != excluded),
            "role with uncovered inherited permission remained assignable",
        );
    }
    let before = get_array(session, &root, ROLES)?;
    let response = exercise(case, session, Some(&token), &[("custom_role_id", &excluded)])?;
    failed(&response, "PERMISSION_DENIED")?;
    ensure(
        text(&response, "errorMessage")?.contains("权限范围高于自身"),
        "missing inherited permission guidance",
    )?;
    let after = get_array(session, &root, ROLES)?;
    ensure(
        find(&before, "id", &excluded)? == find(&after, "id", &excluded)?,
        "rejected deletion modified the role",
    )?;
    let accounts = get_array(session, &root, "/admin/admins")?;
    expect_field(find(&accounts, "id", &target)?, "role_ids", &json!([excluded]))
}

fn regenerate_disabled_template(case: &Case, session: &TestSession, root: &str) -> Result<()> {
    let first = get_data(session, root, "/admin/role-templates")?;
    let generate = |version: &Value| {
        session.request(
            "POST",
            &case.url,
            Some(root),
            Some(&json!({"template_ids":["role-sales"],"expected_policy_version":version})),
            case.expected_status,
        )
    };
    let created = generate(&first["policy_version"])?;
    expect_field(find(array(&created, "data")?, "id", "role-sales")?, "created", &json!(true))?;
    let before_list = get_array(session, root, ROLES)?;
    let before = find(&before_list, "id", "role-sales")?;
    disable_role(session, "role-sales")?;
    let disabled = get_data(session, root, "/admin/role-templates")?;
    expect_field(find(array(&disabled, "templates")?, "id", "role-sales")?, "state", &json!("disabled"))?;
    let result = generate(&disabled["policy_version"])?;
    ok(&result)?;
    let row = find(array(&result, "data")?, "id", "role-sales")?;
    expect_field(row, "created", &json!(false))?;
    expect_field(row, "state", &json!("disabled"))?;
    let after_list = get_array(session, root, ROLES)?;
    ensure(find(&after_list, "id", "role-sales")? == before, "role generation modified the disabled role")?;
    let after = get_data(session, root, "/admin/role-templates")?;
    expect_field(find(array(&after, "templates")?, "id", "role-sales")?, "state", &json!("disabled"))
}

fn authentication(case: &Case, session: &TestSession) -> Result<()> {
    if case.id == "TC_1810" {
        return concurrent_password_change(case, session);
    }
    if case.id == "TC_1795" {
        return recovered_login_window(case, session);
    }
    if matches!(case.id.as_str(), "TC_1796" | "TC_1797") {
        return process_login_limit(case, session);
    }
    let root = session.login_admin()?;
    if case.id == "TC_187" {
        get_array(session, &root, "/admin/admins")?;
        let expired = fixture(session, json!({"operation":"expired_token","token":root}))?;
        let expired = expired.as_str().ok_or("expired fixture token was not returned")?;
        let response = exercise(case, session, Some(expired), &[])?;
        failed(&response, "UNAUTHENTICATED")?;
        expect_field(&response, "errorMessage", &json!("登录状态已失效，请重新登录"))?;
        return expect_field(&response, "data", &Value::Null);
    }
    let (id, _) = provision(session, &root, PLATFORM_USER, TEST_PASSWORD, &[], &[])?;
    let token = session.login(PLATFORM_USER, TEST_PASSWORD)?;
    expect_field(&get_data(session, &token, "/account/profile")?, "userid", &json!(id))?;
    fixture(session, json!({"operation":"malformed_account_read","id":id}))?;
    let vars = [("admin_account", PLATFORM_USER), ("admin_password", TEST_PASSWORD)];
    let response = exercise(case, session, (case.id == "TC_1804").then_some(token.as_str()), &vars)?;
    failed(&response, "INTERNAL_ERROR")?;
    expect_field(&response, "retryable", &json!(true))?;
    expect_field(&response, "data", &Value::Null)?;
    ensure(
        text(&response, "errorMessage")?.contains("系统暂时无法"),
        "internal account error was not mapped to the generic message",
    )
}

fn concurrent_password_change(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let (id, _) = provision(session, &admin, PLATFORM_USER, TEST_PASSWORD, &[], &[])?;
    let token = session.login(PLATFORM_USER, TEST_PASSWORD)?;
    let authorization = format!("Bearer {token}");
    let first_key = "password-first-write";
    let second_key = "password-second-write";
    let first_password = "NewWinner-2026";
    let second_password = "NewLoser-2026";
    let payload = |new_password: &str| {
        bind_template(
            &case.payload,
            &[("admin_password", TEST_PASSWORD), ("new_admin_password", new_password)],
        )
    };
    let first_payload = payload(first_password)?;
    let second_payload = payload(second_password)?;
    gate(session, "arm", first_key, Some("password_secret_prepared"))?;
    gate(session, "arm", second_key, Some("password_secret_prepared"))?;
    let send = |key, body: &str| {
        session.send(
            &case.method,
            &case.url,
            &[("Authorization", &authorization), ("Content-Type", "application/json"), (IDENTITY_GATE, key)],
            Some(body.as_bytes()),
        )
    };
    thread::scope(|scope| -> Result<()> {
        let first = scope.spawn(|| send(first_key, &first_payload));
        let second = scope.spawn(|| send(second_key, &second_payload));
        let reached =
            gate(session, "wait", first_key, None).and_then(|()| gate(session, "wait", second_key, None));
        let first_released = gate(session, "release", first_key, None);
        let first_result = first.join().map_err(|_| "first password request panicked");
        let second_released = gate(session, "release", second_key, None);
        let second_result = second.join().map_err(|_| "second password request panicked");
        reached?;
        first_released?;
        second_released?;
        let first = first_result??;
        first.expect_status(&case.method, &case.url, case.expected_status)?;
        ok(&first.json()?)?;
        let second = second_result??;
        second.expect_status(&case.method, &case.url, 401)?;
        failed(&second.json()?, "UNAUTHENTICATED")?;
        Ok(())
    })?;
    let profile = session.request("GET", "/account/profile", Some(&token), None, 401)?;
    failed(&profile, "UNAUTHENTICATED")?;
    for password in [TEST_PASSWORD, second_password] {
        let response = session.request(
            "POST",
            "/login",
            None,
            Some(&json!({
                "account":PLATFORM_USER,"password":password,"account_kind":"admin",
            })),
            401,
        )?;
        failed(&response, "UNAUTHENTICATED")?;
    }
    let winner = session.login(PLATFORM_USER, first_password)?;
    expect_field(&get_data(session, &winner, "/account/profile")?, "userid", &json!(id))?;
    let audits = audit_items(
        session,
        &admin,
        &format!("actor_account={PLATFORM_USER}&action=auth.change_password&success=true"),
    )?;
    let [audit] = audits.as_slice() else {
        return Err("expected exactly one successful password-change audit".into());
    };
    expect_field(audit, "actor_id", &json!(id))
}

fn process_login_limit(case: &Case, session: &TestSession) -> Result<()> {
    let vars = [("admin_account", "admin"), ("admin_password", session.admin_password())];
    let command = bind_template(&case.payload, &vars)?;
    let login = || {
        session.send(
            &case.method,
            &case.url,
            &[("content-type", "application/json")],
            Some(command.as_bytes()),
        )
    };
    let check_rate_limit = |response: crate::client::HttpResponse, exact: Option<u64>| -> Result<()> {
        response.expect_status(&case.method, &case.url, case.expected_status)?;
        let body = response.json()?;
        failed(&body, "RATE_LIMITED")?;
        expect_field(&body, "retryable", &json!(true))?;
        let seconds = response
            .headers
            .get("Retry-After")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok())
            .ok_or("missing login Retry-After seconds")?;
        ensure(
            seconds > 0 && exact.is_none_or(|value| seconds == value),
            "wrong Retry-After for login admission",
        )
    };
    if case.id == "TC_1797" {
        fixture(session, json!({"operation":"fill_global_login_window"}))?;
        return check_rate_limit(login()?, None);
    }
    fixture(session, json!({"operation":"hold_admitted_logins"}))?;
    thread::scope(|scope| {
        let requests: Vec<_> = (0..4).map(|_| scope.spawn(login)).collect();
        let observed = (|| {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            loop {
                let arrived = fixture(session, json!({"operation":"login_arrived"}))?;
                if arrived == 4 {
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    return Err(format!(
                        "CSV_BLOCKED only {arrived} requests reached the authenticated dependency gate"
                    )
                    .into());
                }
                thread::sleep(Duration::from_millis(25));
            }
            check_rate_limit(login()?, Some(1))
        })();
        let release = fixture(session, json!({"operation":"release_admitted_logins"}));
        let completed = requests.into_iter().map(|request| request.join()).collect::<Vec<_>>();
        observed?;
        release?;
        for result in completed {
            let response = result.map_err(|_| "login thread unexpectedly panicked")??;
            response.expect_status("POST", "/login", 200)?;
            let body = response.json()?;
            ok(&body)?;
            text(&body["data"], "token")?;
        }
        Ok(())
    })
}

fn recovered_login_window(case: &Case, session: &TestSession) -> Result<()> {
    fixture(session, json!({"operation":"track_login_window"}))?;
    let invalid = json!({"account":"admin","password":"invalid-case-password","account_kind":"admin"});
    for _ in 0..20 {
        let response = session.request("POST", "/login", None, Some(&invalid), 401)?;
        failed(&response, "UNAUTHENTICATED")?;
    }
    let blocked = session.request("POST", "/login", None, Some(&invalid), 429)?;
    failed(&blocked, "RATE_LIMITED")?;
    fixture(session, json!({"operation":"advance_login_window"}))?;
    let vars = [("admin_account", "admin"), ("admin_password", session.admin_password())];
    let result = exercise(case, session, None, &vars)?;
    ok(&result)?;
    let token = text(&result["data"], "token")?;
    expect_field(&get_data(session, token, "/account/profile")?, "account", &json!("admin"))
}

const CONTRACTS: &[(&str, &str, &str)] = &[
    (
        "account_profile",
        "TC_1670",
        "预置账号 avatar 为两端有空白的模拟地址，data.avatar 等于去空白后的值。另用全空白 avatar 的账号核对 data.avatar=null",
    ),
    (
        "account_profile",
        "TC_1671",
        "当前账号绑定两个职责不同的角色，其中一个已停用。data.workbenches 按启用角色的工作台配置计算，data.userid 对应当前账号",
    ),
    (
        "account_profile",
        "TC_1672",
        "在记录第一次策略版本后、读取最终版本前提交测试策略变更。success=false，code=DATA_SCOPE_CHANGED，data=null",
    ),
    (
        "account_profile",
        "TC_1674",
        "配置仍有效的主属关系和已停用上级。success=false，code=INVALID_REQUEST，data=null，提示调整所属组织",
    ),
    (
        "account_profile",
        "TC_1676",
        "设置团队负责人的 assigned_at 晚于当前测试时间。success=false，code=INVALID_REQUEST，data=null，提示负责人未设置或不满足当前时点",
    ),
    (
        "admin_accounts",
        "TC_1687",
        "success=false，code=BUSINESS_RULE_BLOCKED，两角色均存在但后一角色停用，整个操作拒绝，无账号或部分角色绑定",
    ),
    (
        "approval_process",
        "TC_159",
        "success=true，status=200，data.status=RETIRED，版本列表无该当前发布定义，原实例仍绑定其创建时的版本",
    ),
    (
        "authentication",
        "TC_187",
        "使用正常签发且已过有效期的测试 JWT，success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null",
    ),
    (
        "authentication",
        "TC_1795",
        "在隔离进程先用单一来源用完 20 次窗口配额，推进测试时钟到全部请求超出 60 秒窗口。正确凭证恢复登录且 data.token 非空",
    ),
    (
        "authentication",
        "TC_1796",
        "通过认证依赖替身保持 4 个同进程、格式合法且已准入的登录请求在处理，以独立配额发起第 5 个请求。code=RATE_LIMITED，retryable=true，Retry-After=1",
    ),
    (
        "authentication",
        "TC_1797",
        "在隔离进程通过测试夹具装入最近 60 秒内 600 条已准入记录，从仍有单来源配额的来源发起请求。code=RATE_LIMITED，retryable=true，Retry-After 为正数",
    ),
    (
        "authentication",
        "TC_1799",
        "隔离测试环境配置账号读取返回持久化错误。success=false，code=INTERNAL_ERROR，retryable=true，data=null，使用统一的对外失败提示",
    ),
    (
        "authentication",
        "TC_1804",
        "先正常取得令牌，再以依赖替身使中间件中的账号读取失败。success=false，code=INTERNAL_ERROR，retryable=true，data=null",
    ),
    (
        "authentication",
        "TC_1810",
        "用同一有效会话发两次合法改密请求且新密码不同。令两个请求均完成原密码校验，再让第一笔事务提交后放行第二笔事务。恰有一条 success=true，另一请求返回 401 UNAUTHENTICATED。只保留获胜密码和一次成功改密审计",
    ),
    ("roles", "TC_1052", "success=true，data 为角色数组，包含有权分配的启用普通角色，排除系统角色及停用角色"),
    (
        "roles",
        "TC_2849",
        "success=true，记录 role-root 的 system=true，普通角色 system=false，存在继承关系的普通角色 permissions 仅列直接权限",
    ),
    (
        "roles",
        "TC_2850",
        "success=true，预置已启用普通角色甲和乙，甲直接及继承权限均被操作者覆盖，乙拥有操作者未覆盖的继承权限，返回甲且其 permissions 不展开继承权限，排除乙",
    ),
    (
        "roles",
        "TC_2856",
        "success=false，code=PERMISSION_DENIED，操作者有 role:delete，已覆盖目标直接权限且缺少其继承的一项权限，提示不能管理权限范围高于自身的账号或角色，角色和绑定未删除",
    ),
    (
        "roles",
        "TC_2859",
        "success=true，预置 role-sales 停用并取得最新策略版本，返回 created=false、state=disabled，保留既有名称和权限，不恢复为启用",
    ),
];
