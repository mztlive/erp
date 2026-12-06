use super::*;
use crate::cases::commerce::fixtures::SalesFixture;
use crate::cases::finance::assign_home_department;

const QUEUE: &str = "/admin/work-items";
const REQUEST: &str = "it-work-item-reassign";
const BUYER_PERMISSIONS: &[&str] = &["purchase_order:create", "work_item:list", "work_item:detail"];

struct Assignment<'a> {
    sales: SalesFixture<'a>,
    sale: String,
    task: String,
}

impl<'a> Assignment<'a> {
    fn new(session: &'a TestSession, assigned: Option<&str>) -> Result<Self> {
        let sales = SalesFixture::new(session)?;
        sales.configure_approval()?;
        if let Some(assigned) = assigned {
            sales.base.request(
                "POST",
                "/admin/procurement-responsibility-rules",
                Some(&json!({
                    "rule_type":"SKU", "sku_id":sales.sku["id"], "owner_user_ids":[assigned],
                    "strategy":"ROUND_ROBIN", "status":"active",
                })),
            )?;
        }
        let sale = sales.create_effective("IT-WORKFLOW-REAL-SALES-SOURCE", 10)?;
        let sale = text(&sale, "id")?.to_owned();
        let scope = if assigned.is_some() { "managed" } else { "mine" };
        let page = sales.base.request("GET", &format!("{QUEUE}?scope={scope}&work_item_type=PROCUREMENT_ORDER_CREATION&sales_order_ids={sale}&page_size=20"), None)?;
        let [task] = array(&page, "items")? else {
            return Err(format!("expected one effective sale's procurement task, got {page}").into());
        };
        let task_id = text(task, "id")?.to_owned();
        expect_field(task, "status", &json!("OPEN"))?;
        expect_field(task, "business_object_id", &json!(sale))?;
        expect_field(task, "owner_user_id", &json!(assigned.unwrap_or(&sales.base.account)))?;
        Ok(Self { sales, sale, task: task_id })
    }

    fn detail(&self) -> Result<Value> {
        self.sales.base.request("GET", &format!("{QUEUE}/{}", self.task), None)
    }

    fn reassign(&self, current: &Value, owner: &str, key: &str) -> Result<Value> {
        self.sales.base.request(
            "POST",
            &format!("{QUEUE}/{}/reassign", self.task),
            Some(&json!({
                "expected_task_version":current["task_version"], "target_user_id":owner,
                "reason":"业务分工调整", "idempotency_key":key,
            })),
        )
    }

    fn candidates(&self) -> Result<Vec<Value>> {
        get_array(
            self.sales.base.session,
            &self.sales.base.token,
            &format!("{QUEUE}/{}/reassign-candidates", self.task),
        )
    }

    fn audits(&self) -> Result<Vec<Value>> {
        audit_items(
            self.sales.base.session,
            &self.sales.base.token,
            &format!("object_id={}&resource_type=work_item&success=true&page_size=50", self.task),
        )
    }
}

pub(super) fn mutations(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = Assignment::new(session, None)?;
    let root = &fixture.sales.base.token;
    let before = fixture.detail()?;
    if case.id == "TC_3398" {
        let vars = [
            ("work_item_id", fixture.task.as_str()),
            ("task_version", text(&before, "task_version")?),
            ("request_key", REQUEST),
        ];
        let response = exercise(case, session, Some(root), &vars)?;
        failed(&response, "BUSINESS_RULE_BLOCKED")?;
        return ensure(
            fixture.detail()? == before,
            "ordinary procurement task changed when W29 close was rejected",
        );
    }
    let target = qualified(session, root, "it-work-assignment-target", true)?;
    let alternate = qualified(session, root, "it-work-assignment-alternate", true)?;
    let (unqualified, _) =
        provision(session, root, "it-work-assignment-unqualified", TEST_PASSWORD, &["work_item:list"], &[])?;
    grant_sale_source(session, root, &target, &fixture.sale, "it-grant-source-target")?;
    grant_sale_source(session, root, &alternate, &fixture.sale, "it-grant-source-alternate")?;
    let candidates = fixture.candidates()?;
    for (id, login) in [(&target, "it-work-assignment-target"), (&alternate, "it-work-assignment-alternate")]
    {
        let valid = find(&candidates, "user_id", id)?;
        expect_field(valid, "account", &json!(login))?;
        text(valid, "display_name")?;
    }
    ensure(
        candidates
            .iter()
            .all(|row| row["user_id"] != unqualified && row["user_id"] != before["owner_user_id"]),
        "candidate list included the current owner or a buyer missing the execution qualification",
    )?;
    if case.id == "TC_1541" {
        let response = exercise(case, session, Some(root), &[("work_item_id", &fixture.task)])?;
        ok(&response)?;
        return expect_field(&response, "data", &json!(candidates));
    }
    if case.id == "TC_3394" {
        ok(&session.request(
            "PUT",
            &format!("/admin/admins/{target}"),
            Some(root),
            Some(&json!({"status":"suspended"})),
            200,
        )?)?;
    }
    let initial_version = text(&before, "task_version")?;
    let previous_result = if matches!(case.id.as_str(), "TC_1544" | "TC_3395" | "TC_3396") {
        Some(fixture.reassign(
            &before,
            &target,
            if case.id == "TC_1544" { "it-advance-managed-task" } else { REQUEST },
        )?)
    } else {
        None
    };
    let preflight = fixture.detail()?;
    if case.id == "TC_1544" {
        ensure(
            text(&preflight, "task_version")?.parse::<u64>()? > 1,
            "first real reassignment did not advance task version",
        )?;
    }
    let audited = fixture.audits()?;
    let response = exercise(
        case,
        session,
        Some(root),
        &[
            ("work_item_id", &fixture.task),
            ("task_version", initial_version),
            ("new_owner_user_id", if case.id == "TC_1544" { &alternate } else { &target }),
            ("different_owner_user_id", &alternate),
            ("request_key", REQUEST),
        ],
    )?;
    let persisted = fixture.detail()?;
    match case.id.as_str() {
        "TC_1543" | "TC_3395" => {
            ok(&response)?;
            expect_field(&response["data"], "id", &json!(fixture.task))?;
            expect_field(&response["data"], "task_version", &persisted["task_version"])?;
            expect_field(&persisted, "owner_user_id", &json!(target))?;
            ensure(
                text(&persisted, "task_version")?.parse::<u64>()? > initial_version.parse::<u64>()?,
                "reassignment did not advance task version",
            )?;
            if let Some(previous_result) = previous_result {
                expect_field(&response, "data", &previous_result)?;
                ensure(
                    fixture.audits()? == audited,
                    "same-payload replay wrote a second reassignment audit",
                )?;
                ensure(
                    audited.len() == 1,
                    &format!("expected a unique recorded reassignment audit: {audited:?}"),
                )?;
            }
            Ok(())
        },
        "TC_1544" | "TC_3394" | "TC_3396" => {
            let expected = match case.id.as_str() {
                "TC_1544" => "WORK_ITEM_VERSION_CONFLICT",
                "TC_3394" => "PERMISSION_DENIED",
                _ => "CONFLICT",
            };
            failed(&response, expected)?;
            if case.id == "TC_1544" {
                expect_field(&response, "retryable", &json!(true))?;
            }
            ensure(persisted == preflight, "rejected change modified responsibility or task version")?;
            ensure(fixture.audits()? == audited, "rejected change wrote successful reassignment audit")
        },
        id => Err(format!("unrecognized work item mutation {id}").into()),
    }
}

fn qualified(session: &TestSession, root: &str, login: &str, sale_read: bool) -> Result<String> {
    let mut permissions = BUYER_PERMISSIONS.to_vec();
    if sale_read {
        permissions.push("sales_order:detail");
    }
    let (id, _) = provision(session, root, login, TEST_PASSWORD, &permissions, &[])?;
    assign_home_department(session, root, &id)?;
    Ok(id)
}

pub(super) fn ownership(case: &Case, session: &TestSession) -> Result<()> {
    let root = session.login_admin()?;
    let restricted_list = matches!(case.id.as_str(), "TC_3490" | "TC_3491");
    let buyer = qualified(session, &root, TEST_ACCOUNT, restricted_list || case.id == "TC_1539")?;
    let buyer_session = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
    let fixture = Assignment::new(session, Some(&buyer))?;
    let org = get_data(session, &root, "/admin/org-units")?;
    let membership = find(array(&org, "memberships")?, "user_id", &buyer)?;
    let buyer_org = text(membership, "org_unit_id")?;
    let outside = if restricted_list {
        Some(organization::create_unit(
            session,
            &root,
            "it-unrelated-task-scope",
            "独立待办范围夹具",
            "department",
            None,
        )?)
    } else {
        None
    };
    let selected_org = match &outside {
        Some(unit) => text(unit, "id")?,
        None => buyer_org,
    };
    scoped_work_item(session, &root, &buyer, "list", selected_org)?;
    if restricted_list || case.id == "TC_1539" {
        grant_sale_source(session, &root, &buyer, &fixture.sale, "it-source-sale-only")?;
        let source = get_data(session, &buyer_session, &format!("/admin/sales-orders/{}", fixture.sale))?;
        expect_field(&source, "id", &json!(fixture.sale))?;
    } else {
        let denied = session.request(
            "GET",
            &format!("/admin/sales-orders/{}", fixture.sale),
            Some(&buyer_session),
            None,
            403,
        )?;
        failed(&denied, "PERMISSION_DENIED")?;
    }
    if case.id == "TC_1539" {
        let response = exercise(case, session, Some(&buyer_session), &[("work_item_id", &fixture.task)])?;
        ok(&response)?;
        let timeline = array(&response["data"]["timeline"], "items")?;
        ensure(!timeline.is_empty(), "real task creation left no timeline events")?;
        for pair in timeline.windows(2) {
            let a = pair[0]["occurred_at"].as_i64().ok_or("missing newest timeline event timestamp")?;
            let b = pair[1]["occurred_at"].as_i64().ok_or("missing older timeline event timestamp")?;
            ensure(a >= b, "task timeline ordered an earlier event before a later one")?;
        }
        let [sale] = array(&response["data"], "sales_orders")? else {
            return Err("expected only the independently visible sale".into());
        };
        return expect_field(sale, "id", &json!(fixture.sale));
    }
    let response = exercise(case, session, Some(&buyer_session), &[])?;
    ok(&response)?;
    let expected = if restricted_list { 0 } else { 1 };
    let received = &response["data"];
    if matches!(case.id.as_str(), "TC_1534" | "TC_3491") {
        expect_field(received, "total", &json!(expected))?;
        expect_field(received, "assigned", &json!(expected))?;
        for field in ["due_today", "overdue", "family_counts", "as_of"] {
            ensure(received.get(field).is_some(), &format!("work item statistics omitted {field}"))?;
        }
    }
    let page = if matches!(case.id.as_str(), "TC_1534" | "TC_3491") {
        get_data(session, &buyer_session, &format!("{QUEUE}?scope=mine&page=1&page_size=10"))?
    } else {
        received.clone()
    };
    expect_field(&page, "total", &json!(expected))?;
    if restricted_list {
        return expect_field(&page, "items", &json!([]));
    }
    let [task] = array(&page, "items")? else {
        return Err("expected one assigned work item".into());
    };
    expect_field(task, "id", &json!(fixture.task))?;
    expect_field(task, "responsibility_kind", &json!("PERSONAL_BUSINESS_TASK"))?;
    text(&page, "queue_context_id")?;
    text(&page, "scope_version")?;
    Ok(())
}

fn scoped_work_item(session: &TestSession, root: &str, person: &str, action: &str, org: &str) -> Result<()> {
    let path = format!("/admin/person-data-scopes/{person}");
    let data = get_data(session, root, &path)?;
    ok(&session.request("PUT", &path, Some(root), Some(&json!({
        "resource":"work_item", "actions":[action], "expected_policy_version":data["policy_version"],
        "grants":[{"actions":[action],"terms":[{"scope_type":"organization", "target_dimension":"internal_org",
            "target_mode":"explicit", "scope_targets":[org], "include_descendants":false}]}],
    })), 200)?)
}

fn grant_sale_source(session: &TestSession, root: &str, user: &str, sale: &str, key: &str) -> Result<()> {
    ok(&session.request(
        "POST",
        "/admin/resource-grants",
        Some(root),
        Some(&json!({
            "command_id":key, "recipient":user, "targets":[{"resource":"sales_order", "id":sale}],
            "reason":"配置测试销售来源独立读取权限",
        })),
        200,
    )?)
}
