use super::*;
use crate::cases::commerce::fixtures::{CommerceFixture, SALES_PATH, SalesFixture};
use crate::cases::inventory::Stock;

pub(super) fn managed(case: &Case, session: &TestSession) -> Result<()> {
    if case.module == "work_item" {
        return managed_open_work_items(case, session);
    }
    let sales = SalesFixture::new(session)?;
    let base = &sales.base;
    let root = &base.token;
    let (manager, token) = base.provision(
        "it-approval-organization-manager",
        &[
            "approval_instance:read",
            "sales_order:approval_runtime_admin",
            "sales_order:detail",
            "work_item:list",
            "work_item:manage",
        ],
    )?;
    let home = &base.org_id;
    organization::change(
        session,
        root,
        "it-approval-manager-member",
        "审批范围测试组织",
        json!({
            "operation":"transfer_member", "user_id":manager, "org_unit_id":home,
        }),
    )?;
    org_scope(session, root, &manager, "sales_order", "detail", home)?;
    org_scope(session, root, &manager, "work_item", "list", home)?;
    org_scope(session, root, &manager, "work_item", "manage", home)?;
    let first = submit_sale(&sales, "IT-APPROVAL-MANAGED-FIRST")?;
    let second = submit_sale(&sales, "IT-APPROVAL-MANAGED-SECOND")?;
    let outside = organization::create_unit(
        session,
        root,
        "it-approval-outside-org",
        "另一审批组织",
        "department",
        None,
    )?;
    let outside = text(&outside, "id")?;
    // Membership commands use whole seconds and require a strictly later end on transfer.
    std::thread::sleep(std::time::Duration::from_secs(1));
    organization::change(
        session,
        root,
        "it-approval-submitter-moves",
        "审批范围测试组织迁移",
        json!({
            "operation":"transfer_member", "user_id":base.account, "org_unit_id":outside,
        }),
    )?;
    let hidden = submit_sale(&sales, "IT-APPROVAL-MANAGED-OUTSIDE")?;
    let full = get_data(session, root, &case.url)?;
    let positive = exercise(case, session, Some(&token), &[])?;
    ok(&positive)?;
    let page = &positive["data"];
    let field = "instance_id";
    let ids = [first.as_str(), second.as_str(), hidden.as_str()];
    find(array(&full, "items")?, field, ids[2])?;
    expect_field(page, "total", &json!(2))?;
    let items = array(page, "items")?;
    for id in &ids[..2] {
        let row = find(items, field, id)?;
        expect_field(row, "status", &json!("RUNNING"))?;
    }
    ensure(items.len() == 2, "management view included unexpected records")?;
    expect_field(page, "next_cursor", &Value::Null)?;
    let first_page = get_data(session, &token, "/admin/approval-instances?view=managed&limit=1")?;
    let cursor = approvals::encode_query(text(&first_page, "next_cursor")?);
    let second_page = get_data(
        session,
        &token,
        &format!("/admin/approval-instances?view=managed&limit=1&cursor={cursor}"),
    )?;
    expect_field(&first_page, "total", &json!(2))?;
    expect_field(&second_page, "total", &json!(2))?;
    expect_field(&second_page, "next_cursor", &Value::Null)?;
    let mut found = [text(&first_page["items"][0], field)?, text(&second_page["items"][0], field)?];
    let mut expected = [ids[0], ids[1]];
    found.sort_unstable();
    expected.sort_unstable();
    ensure(found == expected, "approval cursor skipped or duplicated an authorized record")
}

fn submit_sale(sales: &SalesFixture<'_>, number: &str) -> Result<String> {
    let base = &sales.base;
    let draft = sales.create_draft(number, 2)?;
    let id = text(&draft, "id")?;
    base.request(
        "POST",
        &format!("{SALES_PATH}/{id}/submit"),
        Some(&json!({
            "version":draft["version"],"idempotency_key":format!("it-approval-organization-submit-{number}"),
            "draft":sales.editable_draft(2),"customer_id":base.customer_id,
        })),
    )?;
    base.drain_resource_grants()?;
    let approvals = base.request(
        "GET",
        "/admin/approval-instances?view=started&document_type=sales_order&limit=10",
        None,
    )?;
    let row = find(array(&approvals, "items")?, "document_id", id)?;
    Ok(text(row, "instance_id")?.to_owned())
}

fn managed_open_work_items(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let root = &base.token;
    let login = "it-work-org-manager";
    let (manager, _) = base.provision(login, &["work_item:list", "work_item:manage"])?;
    for action in ["list", "manage"] {
        org_scope(session, root, &manager, "work_item", action, &base.org_id)?;
    }
    let source = base.request(
        "POST",
        "/admin/source-systems",
        Some(&json!({
            "code":"IT-SCOPE-QUEUE-SOURCE","name":"集成测试组织任务来源","system_type":"ERP",
        })),
    )?;
    let source = text(&source, "id")?;
    let visible = integration_task(&base, source, "IT-SCOPE-QUEUE-VISIBLE", &base.org_id)?;
    let outside = organization::create_unit(
        session,
        root,
        "it-scope-queue-outside",
        "另一任务组织",
        "department",
        None,
    )?;
    std::thread::sleep(std::time::Duration::from_secs(1));
    organization::change(
        session,
        root,
        "it-scope-queue-transfer",
        "测试跨组织责任队列",
        json!({
            "operation":"transfer_member", "user_id":base.account,"org_unit_id":text(&outside,"id")?,
        }),
    )?;
    let hidden = integration_task(&base, source, "IT-SCOPE-QUEUE-OUTSIDE", text(&outside, "id")?)?;
    let token = session.login(login, session.admin_password())?;
    let response = exercise(case, session, Some(&token), &[])?;
    ok(&response)?;
    let data = &response["data"];
    let [task] = array(data, "items")? else {
        return Err(format!(
            "expected one OPEN work item in the managed organization, excluding {hidden}: {data}"
        )
        .into());
    };
    expect_field(task, "id", &json!(visible))?;
    expect_field(task, "status", &json!("OPEN"))?;
    expect_field(data, "total", &json!(1))
}

pub(super) fn integration_task(
    base: &CommerceFixture<'_>,
    source: &str,
    number: &str,
    expected_org: &str,
) -> Result<String> {
    let message = base.request("POST", "/admin/integration/inbox-messages", Some(&json!({
        "source_system_id":source,"source_event_id":number,"message_type":"PAYMENT_SUCCEEDED",
        "business_fact_key":number,"payload_schema_version":"v1","payload_reference":format!("it:work:{number}"),
    })))?;
    let task = base.request(
        "POST",
        "/admin/integration/error-tasks",
        Some(&json!({
            "message_id":message["id"],"error_class":"transient_failure","owner_user_id":base.account,
        })),
    )?;
    let detail =
        base.request("GET", &format!("/admin/integration/error-tasks/{}", text(&task, "id")?), None)?;
    let id = text(&detail, "work_item_id")?;
    let task = base.request("GET", &format!("/admin/work-items/{id}"), None)?;
    expect_field(&task, "status", &json!("OPEN"))?;
    expect_field(&task, "owner_organization_id", &json!(expected_org))?;
    Ok(id.to_owned())
}

fn org_scope(
    session: &TestSession,
    root: &str,
    owner: &str,
    resource: &str,
    action: &str,
    unit: &str,
) -> Result<()> {
    let path = format!("/admin/person-data-scopes/{owner}");
    let before = get_data(session, root, &path)?;
    ok(&session.request("PUT", &path, Some(root), Some(&json!({
        "expected_policy_version":before["policy_version"], "resource":resource,"actions":[action],
        "grants":[{"actions":[action],"terms":[{"scope_type":"organization","target_dimension":"internal_org",
            "target_mode":"explicit","scope_targets":[unit],"include_descendants":false}]}],
    })), 200)?)
}

pub(super) fn blocked(case: &Case, session: &TestSession) -> Result<()> {
    let stock = Stock::new(session)?;
    let root = &stock.admin;
    let (manager, _) = provision(
        session,
        root,
        "it-approval-blocked-manager",
        TEST_PASSWORD,
        &["approval_instance:read", "stock_adjustment:approval_runtime_admin", "stock_adjustment:detail"],
        &[],
    )?;
    stock.set_scope(&manager, "stock_adjustment", "detail", &[&stock.warehouse])?;
    let login = "it-approval-blocked-first";
    let first = definitions::create_approver(session, root, login)?;
    let second = definitions::create_approver(session, root, "it-approval-blocked-second")?;
    for user in [&first, &second] {
        stock.set_scope(user, "stock_adjustment", "detail", &[&stock.warehouse])?;
    }
    let draft = definitions::draft(session, root, "stock_adjustment", "it-approval-blocked-graph")?;
    let configured = definitions::save_nodes(
        session,
        root,
        &draft,
        "it-approval-blocked-nodes",
        json!([definitions::node("审批复核", 1, &first), definitions::node("次级审批", 2, &second),]),
        None,
    )?;
    definitions::publish(session, root, &configured, "it-approval-blocked-publish")?;
    let open = stock.submit(&stock.draft("IT-APPROVAL-STILL-RUNNING", 1)?, "it-approval-open-submit")?;
    let blocked = stock.submit(&stock.draft("IT-APPROVAL-TO-BLOCK", 1)?, "it-approval-blocked-submit")?;
    let first_token = session.login(login, TEST_PASSWORD)?;
    let status = session.request(
        "PUT",
        &format!("/admin/admins/{second}"),
        Some(root),
        Some(&json!({"status":"suspended"})),
        200,
    )?;
    ok(&status)?;
    let instance = &blocked["approval"]["instance"];
    let decided = session.request("POST", "/admin/approval-decisions", Some(&first_token), Some(&json!({
        "work_item_id":instance["current_task_id"],"expected_task_version":instance["current_task_version"],
        "decision":"APPROVE","idempotency_key":"it-approval-create-blocked-state",
    })), 200)?;
    ok(&decided)?;
    expect_field(&decided["data"], "instance_status", &json!("BLOCKED"))?;
    let token = session.login("it-approval-blocked-manager", TEST_PASSWORD)?;
    let open_id = text(&open["approval"]["instance"], "id")?;
    let baseline = get_data(session, &token, "/admin/approval-instances?view=managed&limit=10")?;
    expect_field(find(array(&baseline, "items")?, "instance_id", open_id)?, "status", &json!("RUNNING"))?;
    let response = exercise(case, session, Some(&token), &[])?;
    ok(&response)?;
    let page = &response["data"];
    let [row] = array(page, "items")? else {
        return Err("blocked view returned an unexpected approval count".into());
    };
    expect_field(row, "instance_id", &instance["id"])?;
    expect_field(row, "status", &json!("BLOCKED"))?;
    expect_field(page, "total", &json!(1))
}
