use super::*;
use crate::cases::commerce::fixtures::{CommerceFixture, SalesFixture};
use crate::cases::finance::invoice_workflow::Billing;
use crate::spec::{CaseHandler, ScenarioFn};

pub(super) fn cases() -> Vec<RegisteredCase> {
    let rows: [(&str, &str, &str, ScenarioFn); 5] = [
        (
            "access_control",
            "TC_054",
            "success=true，前置隔离库含匹配且有效的历史审批证据，首次追加应追加的授权事件，重复请求对相同证据无重复追加",
            invoice_grant,
        ),
        (
            "access_control",
            "TC_1574",
            "success=false，code=INVALID_REQUEST，前置策略版本 1，所选动作持有旧版完整数据范围，继续保留旧规则",
            legacy_scope,
        ),
        (
            "access_control",
            "TC_1642",
            "success=false，code=CONFLICT，前置版本 1、预置未结业务事实，停用失败且组织状态保持",
            organization_history,
        ),
        (
            "approval_instance",
            "TC_133",
            "success=true，status=200，前置为有取消资格、当前非人员一致性原因受阻且版本匹配，data.instance_status=CANCELLED，原任务关闭",
            approvals::multiple_nodes,
        ),
        (
            "approval_instance",
            "TC_1740",
            "前置为有运行管理取消权限且实例受阻类型可取消，code=CONFLICT，实例、执行和任务仍保持原状态",
            approvals::multiple_nodes,
        ),
    ];
    rows.into_iter()
        .map(|(module, id, expected_contract, scenario)| RegisteredCase {
            module,
            id,
            expected_contract,
            handler: CaseHandler::Scenario(scenario),
        })
        .collect()
}

pub(super) fn invoice_grant(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let root = &sales.base.token;
    let billing = Billing::new(session, root, &sales, 6)?;
    let request = billing.submit("106.00", "it-history-invoice-submit")?;
    let id = text(&request, "id")?;
    let task = billing.approval_task(id)?;
    let decision = session.request(
        "POST",
        "/admin/approval-decisions",
        Some(&billing.approver),
        Some(&json!({
            "work_item_id":task["id"], "expected_task_version":task["task_version"],"decision":"APPROVE",
            "idempotency_key":"it-history-invoice-approve",
        })),
        200,
    )?;
    ok(&decision)?;
    expect_field(&decision["data"], "instance_status", &json!("APPROVED"))?;
    let queue = get_data(
        session,
        root,
        "/admin/work-items?scope=managed&work_item_type=SALES_INVOICE_EXECUTION&page_size=20",
    )?;
    let work = find(array(&queue, "items")?, "business_object_id", &billing.account_id)?;
    expect_field(work, "status", &json!("OPEN"))?;
    let owner = text(work, "owner_user_id")?;
    session.change_access_history_fixture("omit_native_invoice_grant", id, owner)?;
    let first = exercise(case, session, Some(root), &[])?;
    ok(&first)?;
    for (field, count) in
        [("scanned", 1), ("eligible", 1), ("appended", 1), ("existing", 0), ("terminated", 0)]
    {
        expect_field(&first["data"], field, &json!(count))?;
    }
    expect_field(&first["data"], "invalid", &json!([]))?;
    let replay = exercise(case, session, Some(root), &[])?;
    ok(&replay)?;
    for (field, count) in
        [("scanned", 1), ("eligible", 0), ("appended", 0), ("existing", 1), ("terminated", 0)]
    {
        expect_field(&replay["data"], field, &json!(count))?;
    }
    expect_field(&replay["data"], "invalid", &json!([]))?;
    expect_field(&replay["data"], "next_cursor", &first["data"]["next_cursor"])?;
    let after = get_data(session, root, &format!("/admin/work-items/{}", text(work, "id")?))?;
    expect_field(&after, "task_version", &work["task_version"])?;
    expect_field(&after, "status", &work["status"])?;
    expect_field(&after, "owner_user_id", &work["owner_user_id"])
}

pub(super) fn legacy_scope(case: &Case, session: &TestSession) -> Result<()> {
    let root = session.login_admin()?;
    let profile = get_data(session, &root, "/account/profile")?;
    let (manager, _) =
        provision(session, &root, "it-legacy-scope-manager", TEST_PASSWORD, &["work_item:manage"], &[])?;
    let organizations = get_data(session, &root, "/admin/org-units")?;
    let home = find(array(&organizations, "units")?, "name", "总部")?;
    session.change_access_history_fixture(
        "install_legacy_work_item_scope",
        &manager,
        text(&profile, "userid")?,
    )?;
    let root = session.login_admin()?;
    let path = format!("/admin/person-data-scopes/{manager}");
    let previous = get_data(session, &root, &path)?;
    expect_field(&previous, "policy_version", &json!(1))?;
    let row = find(array(&previous, "items")?, "resource", "work_item")?;
    expect_field(row, "action", &json!("manage"))?;
    expect_field(&row["expression"], "additive", &json!(false))?;
    let response = exercise(
        case,
        session,
        Some(&root),
        &[("managed_account_id", &manager), ("organization_id", text(home, "id")?)],
    )?;
    failed(&response, "INVALID_REQUEST")?;
    ensure(
        text(&response, "errorMessage")?.contains("旧"),
        "scope rejection did not identify the old policy",
    )?;
    ensure(
        get_data(session, &root, &path)? == previous,
        "scope replacement rejection changed the original policy",
    )
}

pub(super) fn organization_history(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let root = &base.token;
    let old_org = &base.org_id;
    let org = organization::create_unit(
        session,
        root,
        "it-historical-empty-org",
        "有未结历史业务的空部门",
        "department",
        None,
    )?;
    let id = text(&org, "id")?;
    std::thread::sleep(std::time::Duration::from_secs(1));
    move_member(&base, id, "it-history-org-start")?;
    let source = base.request(
        "POST",
        "/admin/source-systems",
        Some(&json!({
            "code":"IT-EMPTY-ORG-PENDING","name":"空组织未结事项来源","system_type":"ERP",
        })),
    )?;
    let task =
        approval_scopes::integration_task(&base, text(&source, "id")?, "IT-EMPTY-ORG-PENDING-ERROR", id)?;
    let task_path = format!("/admin/work-items/{task}");
    let work = get_data(session, root, &task_path)?;
    std::thread::sleep(std::time::Duration::from_secs(1));
    move_member(&base, old_org, "it-history-org-end")?;
    session.change_access_history_fixture("prepare_initial_empty_organization", id, &base.account)?;
    let path = "/admin/org-units";
    let previous = get_data(session, root, path)?;
    expect_field(&previous, "version", &json!(1))?;
    ensure(
        array(&previous, "people")?.iter().all(|person| person["own_org_unit_id"] != id),
        "the historical organization still has a member",
    )?;
    let response = exercise(
        case,
        session,
        Some(root),
        &[("organization_with_open_work_id", id), ("run_id", "historical-empty-unit")],
    )?;
    failed(&response, "CONFLICT")?;
    let persisted = get_data(session, root, path)?;
    expect_field(&persisted, "version", &previous["version"])?;
    expect_field(&persisted, "units", &previous["units"])?;
    expect_field(&persisted, "memberships", &previous["memberships"])?;
    let unchanged = get_data(session, root, &task_path)?;
    expect_field(&unchanged, "owner_organization_id", &json!(id))?;
    expect_field(&unchanged, "status", &work["status"])
}

fn move_member(base: &CommerceFixture<'_>, unit: &str, key: &str) -> Result<()> {
    organization::change(
        base.session,
        &base.token,
        key,
        "重建空组织未结业务历史",
        json!({
            "operation":"transfer_member","user_id":base.account,"org_unit_id":unit,
        }),
    )?;
    Ok(())
}
