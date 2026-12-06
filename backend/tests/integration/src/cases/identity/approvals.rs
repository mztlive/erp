use super::*;
use crate::cases::commerce::fixtures::SalesFixture;
use crate::cases::finance::receipt_fixtures::ReceiptFixture;
use crate::cases::inventory::Stock;
use crate::spec::ABSENT_FIXTURE_ID;

const APPROVALS: &str = "/admin/approval-instances";
const STOCK_ADJUST: &str = "IT-APPROVAL-STOCK-01";
const DECISION: &str = "/admin/approval-decisions";
const DECISION_KEY: &str = "erp-it-first-decision";

pub(super) fn simple(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    match case.id.as_str() {
        "TC_094" => {
            let body =
                exercise(case, session, Some(&admin), &[("unmatched_query", "erp-it-no-such-approval")])?;
            ok(&body)?;
            expect_field(&body["data"], "items", &json!([]))?;
            expect_field(&body["data"], "total", &json!(0))
        },
        "TC_107" => {
            let body = private_response(case, session, &admin, &[])?;
            expect_field(&body, "data", &json!([]))
        },
        "TC_108" => {
            let body = exercise(case, session, Some(&admin), &[])?;
            failed(&body, "INVALID_REQUEST")?;
            ensure(text(&body, "errorMessage")?.contains("50"), "missing 50-reference limit hint")
        },
        _ => unreachable!(),
    }
}

struct ApprovalStock<'a> {
    stock: Stock<'a>,
    approver: String,
    before: Value,
    started: Value,
}

impl<'a> ApprovalStock<'a> {
    fn new(session: &'a TestSession) -> Result<Self> {
        let stock = Stock::new(session)?;
        let name = stock.configure_approval()?;
        let approver = session.login(&name, session.admin_password())?;
        let draft = stock.draft(STOCK_ADJUST, 1)?;
        let before = stock.detail(text(&draft["adjustment"], "id")?)?;
        let started = stock.submit(&before, "erp-it-first-stock-approval")?;
        expect_field(&started["adjustment"], "status", &json!("IN_APPROVAL"))?;
        Ok(Self { stock, approver, before, started })
    }

    fn instance(&self) -> Result<&str> {
        text(&self.started["approval"]["instance"], "id")
    }

    fn adjustment(&self) -> Result<&str> {
        text(&self.started["adjustment"], "id")
    }

    fn task(&self) -> Result<&str> {
        text(&self.started["approval"]["instance"], "current_task_id")
    }

    fn task_version(&self) -> Result<&str> {
        text(&self.started["approval"]["instance"], "current_task_version")
    }

    fn instance_detail(&self) -> Result<Value> {
        self.stock.get(&format!("{APPROVALS}/{}", self.instance()?))
    }

    fn history(&self) -> Result<Value> {
        self.stock.get(&format!("{APPROVALS}/{}/history?limit=50", self.instance()?))
    }

    fn fields(&self) -> Result<Vec<(&str, &str)>> {
        Ok(vec![
            ("instance_id", self.instance()?),
            ("adjustment_id", self.adjustment()?),
            ("approval_work_item_id", self.task()?),
            ("task_version", self.task_version()?),
            (
                "subject_version",
                text(&self.before["approval"]["submit_command"], "expected_subject_version")?,
            ),
            ("unlisted_file_asset_id", ABSENT_FIXTURE_ID),
            ("inaccessible_instance_id", ABSENT_FIXTURE_ID),
            ("request_key", DECISION_KEY),
            ("new_request_key", "erp-it-next-decision"),
        ])
    }

    fn confirm(&self) -> Result<()> {
        self.stock.decide(&self.approver, &self.started, "APPROVE", "测试通过依据", DECISION_KEY)
    }

    fn approve_without_reason(&self) -> Result<Value> {
        let response = self.stock.session.request(
            "POST",
            DECISION,
            Some(&self.approver),
            Some(&json!({
                "work_item_id": self.task()?, "expected_task_version":self.task_version()?,
                "decision":"APPROVE","idempotency_key":DECISION_KEY,
            })),
            200,
        )?;
        ok(&response)?;
        Ok(response["data"].clone())
    }
}

pub(super) fn retire_definition(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = ApprovalStock::new(session)?;
    let admin = &fixture.stock.admin;
    let definition = &fixture.started["approval"]["definition"];
    let definition_id = text(definition, "id")?;
    let stored = get_data(session, admin, &format!("/admin/approval-process-definitions/{definition_id}"))?;
    expect_field(&stored, "status", &json!("PUBLISHED"))?;
    let version =
        stored["definition_lock_version"].as_u64().ok_or("missing published definition lock")?.to_string();
    let path = "/admin/approval-processes/stock_adjustment/versions";
    let current = get_array(session, admin, path)?;
    expect_field(find(&current, "definition_id", definition_id)?, "status", &json!("PUBLISHED"))?;
    let response = exercise(
        case,
        session,
        Some(admin),
        &[
            ("definition_id", definition_id),
            ("definition_lock_version", &version),
            ("request_key", "it-retire-active-stock-approval-definition"),
        ],
    )?;
    ok(&response)?;
    expect_field(&response, "status", &json!(200))?;
    expect_field(&response["data"], "definition_id", &json!(definition_id))?;
    expect_field(&response["data"], "status", &json!("RETIRED"))?;
    let versions = get_array(session, admin, path)?;
    ensure(
        versions.iter().all(|row| row["definition_id"] != definition_id || row["status"] != "PUBLISHED"),
        "retired definition is still listed as published",
    )?;
    let adjustment = fixture.stock.detail(fixture.adjustment()?)?;
    expect_field(&adjustment["approval"]["definition"], "id", &json!(definition_id))?;
    expect_field(&adjustment["approval"]["definition"], "version", &definition["version"])?;
    expect_field(&adjustment["approval"]["instance"], "id", &json!(fixture.instance()?))
}

pub(super) fn instance(case: &Case, session: &TestSession) -> Result<()> {
    let f = ApprovalStock::new(session)?;
    match case.id.as_str() {
        "TC_091" | "TC_092" | "TC_093" => paging(case, &f),
        "TC_098" | "TC_102" | "TC_104" | "TC_106" | "TC_114" | "TC_122" | "TC_1724" | "TC_1726"
        | "TC_1728" => read(case, &f),
        "TC_126" | "TC_127" | "TC_128" | "TC_129" | "TC_1734" | "TC_1735" | "TC_1736" => decision(case, &f),
        "TC_118" | "TC_119" | "TC_1732" | "TC_1733" => progress(case, &f),
        _ => unreachable!(),
    }
}

fn paging(case: &Case, f: &ApprovalStock<'_>) -> Result<()> {
    let session = f.stock.session;
    let second_draft = f.stock.draft("IT-APPROVAL-STOCK-02", 1)?;
    let second = f.stock.submit(&second_draft, "erp-it-second-stock-approval")?;
    let second_id = text(&second["approval"]["instance"], "id")?;
    let first_id = f.instance()?;
    ensure(first_id != second_id, "two submissions returned one approval instance")?;
    if case.id == "TC_093" {
        f.confirm()?;
        let body = exercise(case, session, Some(&f.stock.admin), &[])?;
        ok(&body)?;
        let data = &body["data"];
        expect_field(data, "total", &json!(1))?;
        let [item] = array(data, "items")? else { return Err("expected only one approved instance".into()) };
        expect_field(item, "instance_id", &json!(first_id))?;
        expect_field(item, "status", &json!("APPROVED"))?;
        return expect_field(item, "document_type", &json!("stock_adjustment"));
    }
    let path = format!("{APPROVALS}?view=mine&limit=1");
    let first = get_data(session, &f.approver, &path)?;
    let [top] = array(&first, "items")? else {
        return Err("expected one item in first approvals page".into());
    };
    let top_id = text(top, "instance_id")?;
    let token = encode_query(text(&first, "next_cursor")?);
    let response = exercise(case, session, Some(&f.approver), &[("next_cursor", &token)])?;
    ok(&response)?;
    let data = &response["data"];
    let [item] = array(data, "items")? else { return Err("expected at most one item per page".into()) };
    let id = text(item, "instance_id")?;
    ensure([first_id, second_id].contains(&id), "page returned an unexpected approval instance")?;
    if case.id == "TC_091" {
        text(data, "next_cursor")?;
        expect_field(item, "instance_id", &json!(top_id))
    } else {
        ensure(top_id != id, "approval instance appeared on both cursor pages")
    }
}

fn read(case: &Case, f: &ApprovalStock<'_>) -> Result<()> {
    let session = f.stock.session;
    let fields = f.fields()?;
    let token = if case.id == "TC_1724" {
        provision(session, &f.stock.admin, TEST_ACCOUNT, TEST_PASSWORD, &["approval_instance:read"], &[])?;
        session.login(TEST_ACCOUNT, TEST_PASSWORD)?
    } else {
        f.stock.admin.clone()
    };
    if matches!(case.id.as_str(), "TC_104" | "TC_106") {
        let body = private_response(case, session, &token, &fields)?;
        let data = &body["data"];
        return if case.id == "TC_104" {
            let text = data.to_string();
            ensure(
                text.contains(STOCK_ADJUST) && text.contains("复核确认多出三件"),
                "frozen materials do not contain the actual submitted adjustment and note",
            )
        } else {
            let [valid, mismatch] = array(&body, "data")? else {
                return Err("expected two results in request order".into());
            };
            expect_field(valid, "status", &json!("available"))?;
            expect_field(mismatch, "status", &json!("reference_mismatch"))
        };
    }
    let body = exercise(case, session, Some(&token), &fields)?;
    let data = &body["data"];
    match case.id.as_str() {
        "TC_098" => {
            ok(&body)?;
            let current = &f.started["approval"]["instance"];
            let item = data;
            expect_field(item, "instance_id", &json!(f.instance()?))?;
            expect_field(item, "status", &json!("RUNNING"))?;
            expect_field(item, "document_id", &json!(f.adjustment()?))?;
            expect_field(item, "current_node_name", &current["current_node_name"])?;
            text(item, "current_assignee_name")?;
            ensure(array(data, "history")?.len() <= 20, "detail returned more than 20 history entries")?;
            ensure(data.get("history_next_cursor").is_some(), "detail lacks cursor metadata")
        },
        "TC_102" => {
            ok(&body)?;
            let timeline = &data["timeline"];
            let items = array(timeline, "items")?;
            ensure(!items.is_empty(), "submitted stock approval has no timeline events")?;
            for pair in items.windows(2) {
                let left = pair[0]["occurred_at"].as_i64().ok_or("timeline event missing occurrence time")?;
                let right =
                    pair[1]["occurred_at"].as_i64().ok_or("timeline event missing occurrence time")?;
                ensure(left >= right, "approval timeline is not sorted newest first")?;
            }
            expect_field(data, "sales_orders", &json!([]))
        },
        "TC_122" => {
            ok(&body)?;
            expect_field(data, "actions", &json!([]))
        },
        "TC_114" | "TC_1724" | "TC_1726" | "TC_1728" => {
            let code = if case.expected_status == 404 { "NOT_FOUND" } else { "INVALID_REQUEST" };
            failed(&body, code)?;
            expect_field(&body, "data", &Value::Null)?;
            if case.id == "TC_1724" {
                let missing = session.request(
                    "GET",
                    &format!("{APPROVALS}/{ABSENT_FIXTURE_ID}"),
                    Some(&token),
                    None,
                    404,
                )?;
                for field in ["status", "code", "errorMessage", "data"] {
                    expect_field(&body, field, &missing[field])?;
                }
            }
            Ok(())
        },
        _ => unreachable!(),
    }
}

fn decision(case: &Case, f: &ApprovalStock<'_>) -> Result<()> {
    let session = f.stock.session;
    let task_path = format!("/admin/work-items/{}", f.task()?);
    let current = if case.id == "TC_128" {
        let profile = get_data(session, &f.approver, "/account/profile")?;
        expect_field(&f.stock.get(&task_path)?, "task_version", &json!("1"))?;
        session.change_approval_history_fixture(
            "advance_open_approval_task",
            f.task()?,
            text(&profile, "userid")?,
        )?;
        let current = f.stock.get(&task_path)?;
        expect_field(&current, "task_version", &json!("2"))?;
        expect_field(&current, "status", &json!("OPEN"))?;
        Some(current)
    } else {
        None
    };
    let before = if matches!(case.id.as_str(), "TC_129" | "TC_1735" | "TC_1736") {
        f.approve_without_reason()?;
        Some(f.history()?)
    } else {
        None
    };
    let token = if case.id == "TC_1734" { &f.stock.admin } else { &f.approver };
    let body = exercise(case, session, Some(token), &f.fields()?)?;
    let data = &body["data"];
    match case.id.as_str() {
        "TC_126" => {
            ok(&body)?;
            expect_field(data, "instance_status", &json!("REJECTED"))?;
            expect_field(data, "latest_rejection_reason", &json!("请补齐库存调整依据"))?;
            let rejected = f.stock.detail(f.adjustment()?)?;
            expect_field(&rejected["adjustment"], "status", &json!("REJECTED"))
        },
        "TC_127" | "TC_1734" => {
            let code =
                if case.id == "TC_127" { "APPROVAL_REJECT_REASON_REQUIRED" } else { "PERMISSION_DENIED" };
            failed(&body, code)?;
            let persisted = f.stock.detail(f.adjustment()?)?;
            expect_field(&persisted["approval"]["instance"], "status", &json!("RUNNING"))?;
            expect_field(&persisted["approval"]["instance"], "current_task_id", &json!(f.task()?))
        },
        "TC_128" => {
            failed(&body, "CONFLICT")?;
            expect_field(&body, "retryable", &json!(false))?;
            text(data, "correlation_id")?;
            ensure(
                f.stock.get(&task_path)? == current.ok_or("missing updated open task")?,
                "stale decision changed the open task",
            )
        },
        "TC_129" | "TC_1735" | "TC_1736" => {
            match case.id.as_str() {
                "TC_129" => {
                    ok(&body)?;
                    expect_field(data, "outcome", &json!("IDEMPOTENT_REPLAY"))?;
                },
                "TC_1735" => failed(&body, "APPROVAL_TASK_NOT_OPEN")?,
                _ => failed(&body, "APPROVAL_IDEMPOTENCY_PAYLOAD_CONFLICT")?,
            }
            let persisted = f.instance_detail()?;
            expect_field(&persisted, "status", &json!("APPROVED"))?;
            ensure(
                f.history()? == before.ok_or("missing approval history before retry")?,
                "duplicate decision changed approval history",
            )
        },
        _ => unreachable!(),
    }
}

fn progress(case: &Case, f: &ApprovalStock<'_>) -> Result<()> {
    let session = f.stock.session;
    let previous = f.stock.detail(f.adjustment()?)?;
    let older = text(&previous["approval"]["instance"], "instance_version")?;
    f.confirm()?;
    let count_path = format!("{APPROVALS}/started-unread-count");
    let before = f.stock.get(&count_path)?;
    ensure(
        before["unread_count"].as_u64().is_some_and(|count| count > 0),
        "test needs an unread approval progress event",
    )?;
    let persisted = f.stock.detail(f.adjustment()?)?;
    let current = &persisted["approval"]["instance"];
    let version = current["instance_version"].as_str().ok_or("missing approval instance version")?;
    let future = (version.parse::<u64>()? + 100).to_string();
    let token = if case.id == "TC_1733" {
        // Approver can view the instance through the assignment but does not own its submitter progress.
        get_data(session, &f.approver, &format!("{APPROVALS}?view=started&page=1&page_size=20"))?;
        &f.approver
    } else {
        &f.stock.admin
    };
    let mut vars = f.fields()?;
    vars.extend([
        ("instance_version", version),
        ("future_instance_version", &future),
        ("older_instance_version", older),
    ]);
    if case.id == "TC_119" {
        ensure(
            older.parse::<u64>()? < version.parse::<u64>()?,
            "approval progress did not advance before the older confirmation",
        )?;
    }
    let body = exercise(case, session, Some(token), &vars)?;
    let after = f.stock.get(&count_path)?;
    match case.id.as_str() {
        "TC_118" => {
            ok(&body)?;
            expect_field(&body, "data", &Value::Null)?;
            expect_field(
                &after,
                "unread_count",
                &json!(before["unread_count"].as_u64().ok_or("unread count is not numeric")? - 1),
            )
        },
        "TC_119" => {
            ok(&body)?;
            expect_field(&body, "data", &Value::Null)?;
            ensure(after == before, "older confirmation cleared the latest unread approval progress")
        },
        "TC_1732" | "TC_1733" => {
            let code = if case.id == "TC_1732" { "INVALID_REQUEST" } else { "NOT_FOUND" };
            failed(&body, code)?;
            ensure(after == before, "invalid progress confirmation changed starter unread count")
        },
        _ => unreachable!(),
    }
}

pub(super) fn private_response(
    case: &Case,
    session: &TestSession,
    token: &str,
    vars: &[(&str, &str)],
) -> Result<Value> {
    let path = bind_template(&case.url, vars)?;
    let payload = (!case.payload.is_empty()).then(|| bind_template(&case.payload, vars)).transpose()?;
    let auth = format!("Bearer {token}");
    let response = session.send(
        &case.method,
        &path,
        &[("Authorization", &auth), ("Content-Type", "application/json")],
        payload.as_deref().map(str::as_bytes),
    )?;
    response.expect_status(&case.method, &path, case.expected_status)?;
    let cache = response.headers.get("cache-control").and_then(|value| value.to_str().ok());
    ensure(cache == Some("private, no-store"), "approval material response is cacheable")?;
    let body = response.json()?;
    ok(&body)?;
    expect_field(&body, "status", &json!(case.expected_status))?;
    Ok(body)
}

pub(super) fn encode_query(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

pub(super) fn multiple_nodes(case: &Case, session: &TestSession) -> Result<()> {
    let stock = Stock::new(session)?;
    let first_login = "erp-it-stock-approval-first";
    let second_login = "erp-it-stock-approval-second";
    let first = definitions::create_approver(session, &stock.admin, first_login)?;
    let second = definitions::create_approver(session, &stock.admin, second_login)?;
    for id in [&first, &second] {
        stock.set_scope(id, "stock_adjustment", "detail", &[&stock.warehouse])?;
    }
    let draft =
        definitions::draft(session, &stock.admin, "stock_adjustment", "erp-it-multiple-node-definition")?;
    let mut nodes = vec![definitions::node("库存复核", 1, &first), definitions::node("独立终审", 2, &second)];
    if case.id == "TC_100" {
        let third = definitions::create_approver(session, &stock.admin, "erp-it-stock-approval-third")?;
        stock.set_scope(&third, "stock_adjustment", "detail", &[&stock.warehouse])?;
        nodes.push(definitions::node("财务确认", 3, &third));
    }
    let definition = definitions::save_nodes(
        session,
        &stock.admin,
        &draft,
        "erp-it-approval-three-nodes",
        json!(nodes),
        None,
    )?;
    definitions::publish(session, &stock.admin, &definition, "erp-it-publish-multiple-nodes")?;
    let before = stock.draft(STOCK_ADJUST, 1)?;
    let started = stock.submit(&before, "erp-it-stock-approve-multiple")?;
    let approver = session.login(first_login, TEST_PASSWORD)?;
    let f = ApprovalStock { stock, approver, before, started };

    if matches!(
        case.id.as_str(),
        "TC_121" | "TC_125" | "TC_131" | "TC_132" | "TC_133" | "TC_135" | "TC_1738" | "TC_1739" | "TC_1740"
    ) {
        change_state(session, &f.stock.admin, &second, "suspended")?;
    }

    if matches!(case.id.as_str(), "TC_124" | "TC_125") {
        let response = exercise(case, session, Some(&f.approver), &f.fields()?)?;
        ok(&response)?;
        let current = &response["data"];
        if case.id == "TC_124" {
            expect_field(current, "instance_status", &json!("RUNNING"))?;
            let next = &current["next_open_task"];
            text(next, "work_item_id")?;
            text(next, "task_version")?;
            expect_field(next, "owner_user_id", &json!(second))?;
        } else {
            expect_field(current, "instance_status", &json!("BLOCKED"))?;
            expect_field(current, "outcome", &json!("BLOCKED"))?;
            expect_field(current, "next_open_task", &Value::Null)?;
        }
        let history = f.history()?;
        let rows = array(&history, "items")?;
        let first = find(rows, "node_name", "库存复核")?;
        expect_field(first, "result", &json!("APPROVED"))?;
        let next = find(rows, "node_name", "独立终审")?;
        expect_field(next, "result", &json!(if case.id == "TC_124" { "ACTIVE" } else { "BLOCKED" }))?;
        if case.id == "TC_125" {
            let queue = f.stock.get(&format!("/admin/work-items/{}", f.task()?))?;
            expect_field(&queue, "status", &json!("COMPLETED"))?;
        }
        return Ok(());
    }

    if matches!(case.id.as_str(), "TC_133" | "TC_1740") {
        return structural_cancel(case, &f);
    }
    let first = f.approve_without_reason()?;
    if case.id == "TC_100" {
        let next = &first["next_open_task"];
        let second_token = session.login(second_login, TEST_PASSWORD)?;
        let response = session.request(
            "POST",
            DECISION,
            Some(&second_token),
            Some(&json!({
                "work_item_id":next["work_item_id"],"expected_task_version":next["task_version"],
                "decision":"APPROVE","idempotency_key":"erp-it-next-node",
            })),
            200,
        )?;
        ok(&response)?;
        let body = exercise(case, session, Some(&f.stock.admin), &f.fields()?)?;
        ok(&body)?;
        let page = &body["data"];
        let [latest, older] = array(page, "items")? else {
            return Err("expected two execution history rows".into());
        };
        expect_field(latest, "execution_no", &json!(3))?;
        expect_field(older, "execution_no", &json!(2))?;
        text(page, "next_cursor")?;
        return Ok(());
    }

    expect_field(&first, "instance_status", &json!("BLOCKED"))?;
    let id = f.instance()?;
    let options_path = format!("{APPROVALS}/{id}/recovery-options");
    let mut options = f.stock.get(&options_path)?;
    let stale_execution = text(&options, "expected_execution_version")?.to_owned();
    if case.id == "TC_1738" {
        let account = f.stock.get("/account/profile")?;
        session.change_approval_history_fixture(
            "advance_blocked_execution",
            id,
            text(&account, "userid")?,
        )?;
        let current = f.stock.get(&options_path)?;
        for field in ["expected_instance_version", "expected_assignment_version"] {
            expect_field(&current, field, &options[field])?;
        }
        ensure(
            current["expected_execution_version"] != stale_execution,
            "blocked execution version did not advance",
        )?;
        options = current;
    }
    let before_history = f.history()?;
    let instance_version = text(&options, "expected_instance_version")?;
    let execution_version = text(&options, "expected_execution_version")?;
    let assignment_version = text(&options, "expected_assignment_version")?;
    if matches!(case.id.as_str(), "TC_131" | "TC_1738" | "TC_1739") {
        change_state(session, &f.stock.admin, &second, "active")?;
    }
    let key = "erp-it-approve-recovery";
    let fields = [
        ("instance_id", id),
        ("instance_version", instance_version),
        ("execution_version", execution_version),
        ("assignment_version", assignment_version),
        ("request_key", key),
        ("stale_execution_version", &stale_execution),
    ];
    let first_resume = if case.id == "TC_1739" {
        let body = session.request(
            "POST",
            &format!("{APPROVALS}/{id}/resume-current-approver"),
            Some(&f.stock.admin),
            Some(&json!({
                "expected_instance_version":instance_version,"expected_execution_version":execution_version,
                "expected_assignment_version":assignment_version,"idempotency_key":key,
            })),
            200,
        )?;
        ok(&body)?;
        Some(body["data"].clone())
    } else {
        None
    };
    let stable = if first_resume.is_some() { f.history()? } else { before_history };
    let task_path = "/admin/work-items?scope=managed&work_item_type=DOCUMENT_APPROVAL&page_size=20";
    let tasks = if case.id == "TC_1738" { Some(f.stock.get(task_path)?) } else { None };
    let body = exercise(case, session, Some(&f.stock.admin), &fields)?;
    let data = &body["data"];
    match case.id.as_str() {
        "TC_121" => {
            ok(&body)?;
            ensure(
                array(data, "actions")?.iter().any(|value| value == "RESUME_CURRENT_APPROVER"),
                "eligible recovery action not advertised",
            )?;
            for field in
                ["expected_instance_version", "expected_execution_version", "expected_assignment_version"]
            {
                text(data, field)?;
            }
            Ok(())
        },
        "TC_131" | "TC_1739" => {
            ok(&body)?;
            expect_field(data, "instance_status", &json!("RUNNING"))?;
            expect_field(&data["next_open_task"], "owner_user_id", &json!(second))?;
            let new = text(&data["next_open_task"], "work_item_id")?;
            ensure(new != f.task()?, "recovery returned the closed task identity")?;
            if let Some(prior) = first_resume {
                expect_field(data, "outcome", &json!("IDEMPOTENT_REPLAY"))?;
                expect_field(data, "next_open_task", &prior["next_open_task"])?;
                ensure(f.history()? == stable, "recover replay created an execution")?;
            }
            Ok(())
        },
        "TC_132" | "TC_135" | "TC_1738" => {
            failed(
                &body,
                if case.id == "TC_132" { "APPROVAL_CURRENT_APPROVER_NOT_RECOVERED" } else { "CONFLICT" },
            )?;
            expect_field(&f.instance_detail()?, "status", &json!("BLOCKED"))?;
            if let Some(tasks) = tasks {
                expect_field(&f.stock.get(task_path)?, "items", &tasks["items"])?;
            }
            ensure(f.history()? == stable, "failed recovery changed the approval execution")
        },
        _ => unreachable!(),
    }
}

fn change_state(session: &TestSession, admin: &str, user: &str, status: &str) -> Result<()> {
    let response = session.request(
        "PUT",
        &format!("/admin/admins/{user}"),
        Some(admin),
        Some(&json!({
            "status":status,
        })),
        200,
    )?;
    ok(&response)
}

pub(super) fn post_once(case: &Case, session: &TestSession) -> Result<()> {
    let stock = Stock::new(session)?;
    let login = stock.configure_approval()?;
    let approver = session.login(&login, session.admin_password())?;
    let before = stock.draft(STOCK_ADJUST, 1)?;
    let id = text(&before["adjustment"], "id")?;
    let cmd = &before["approval"]["submit_command"];
    let [line] = array(&before, "lines")? else {
        return Err("stock adjustment fixture needs one line".into());
    };
    let path = format!("/admin/stock-adjustments/{id}/submit");
    let response = session.request("POST", &path, Some(&stock.admin), Some(&json!({
        "expected_version":cmd["expected_version"],"expected_subject_version":cmd["expected_subject_version"],
        "reason_type":"STOCK_GAIN","lines":[{"line_id":line["id"],"quantity":"2","direction":"INCREASE"}],
        "balances":[{"balance_id":stock.balance,"expected_version":stock.balance_version}],
        "note":"集成测试盘盈两件","occurred_at":1796000000,"idempotency_key":"erp-it-two-stock-approval",
    })),200)?;
    ok(&response)?;
    let f = ApprovalStock { stock, approver, before, started: response["data"].clone() };
    let body = exercise(case, session, Some(&f.approver), &f.fields()?)?;
    ok(&body)?;
    expect_field(&body["data"], "instance_status", &json!("APPROVED"))?;
    let posted = f.stock.detail(f.adjustment()?)?;
    expect_field(&posted["adjustment"], "status", &json!("POSTED"))?;
    let [movement] = array(&posted, "posted_movements")? else {
        return Err("expected one posted movement".into());
    };
    expect_field(movement, "movement_type", &json!("STOCK_GAIN"))?;
    expect_field(movement, "quantity", &json!("2"))?;
    let balance_path = format!("/admin/stock-balances/{}", f.stock.balance);
    let balance = f.stock.get(&balance_path)?;
    expect_field(&balance["balance"], "on_hand_quantity", &json!("7"))?;
    let replay = exercise(case, session, Some(&f.approver), &f.fields()?)?;
    ok(&replay)?;
    expect_field(&replay["data"], "outcome", &json!("IDEMPOTENT_REPLAY"))?;
    let stored = f.stock.detail(f.adjustment()?)?;
    expect_field(&stored, "posted_movements", &posted["posted_movements"])?;
    expect_field(&f.stock.get(&balance_path)?["balance"], "on_hand_quantity", &json!("7"))
}

pub(super) fn finance_decision(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let starter = &sales.base.account;
    let admin = &sales.base.token;
    let order = sales.create_effective("IT-FINAL-APPROVAL-FINANCE-SALE", 10)?;
    let receipt = ReceiptFixture::for_sale(session, admin, &order)?;
    let submitted = receipt.commit("IT-FINAL-APPROVAL-RECEIPT", "35.00", "it-submit-financial-receipt")?;
    let receipt_id = text(&submitted, "id")?;
    let task = receipt.task(receipt_id)?;
    let task_id = text(&task, "id")?;
    let task_version =
        task["task_version"].as_str().map(str::to_owned).unwrap_or_else(|| task["task_version"].to_string());
    ensure(task_version.parse::<u64>().is_ok(), "financial approval task has no authoritative version")?;
    let approver_profile = get_data(session, &receipt.approver, "/account/profile")?;
    let approver = text(&approver_profile, "userid")?;
    ensure(approver != starter, "financial approver and submitter must be independent")?;
    let response = exercise(
        case,
        session,
        Some(&receipt.approver),
        &[
            ("approval_work_item_id", task_id),
            ("task_version", &task_version),
            ("request_key", "it-approve-financial-receipt"),
        ],
    )?;
    ok(&response)?;
    let applied = &response["data"];
    expect_field(applied, "instance_status", &json!("APPROVED"))?;
    expect_field(applied, "outcome", &json!("APPLIED"))?;
    expect_field(applied, "next_open_task", &Value::Null)?;
    let instance_id = text(applied, "instance_id")?;
    let detail = get_data(session, admin, &format!("{APPROVALS}/{instance_id}"))?;
    expect_field(&detail, "status", &json!("APPROVED"))?;
    let started_path = format!("{APPROVALS}?view=started&document_type=customer_receipt&limit=20");
    let submitted_by_starter = get_data(session, admin, &started_path)?;
    find(array(&submitted_by_starter, "items")?, "instance_id", instance_id)?;
    let submitted_by_approver = get_data(session, &receipt.approver, &started_path)?;
    ensure(
        array(&submitted_by_approver, "items")?.iter().all(|item| item["instance_id"] != instance_id),
        "approving the finance receipt changed the instance submitter",
    )?;
    let history = get_data(session, admin, &format!("{APPROVALS}/{instance_id}/history?limit=20"))?;
    let [decision] = array(&history, "items")? else {
        return Err("expected one financial node decision in approval history".into());
    };
    expect_field(decision, "result", &json!("APPROVED"))?;
    expect_field(decision, "decided_by", &json!(approver))?;
    expect_field(&receipt.receipt(receipt_id)?, "status", &json!("posted"))
}

pub(super) fn upgrade_binding(case: &Case, session: &TestSession) -> Result<()> {
    let stock = Stock::new(session)?;
    let admin = &stock.admin;
    let approver_login = stock.configure_approval()?;
    let approver = session.login(&approver_login, session.admin_password())?;
    let approver = get_data(session, &approver, "/account/profile")?;
    let draft = stock.draft("IT-UPGRADE-SAVED-ADJUSTMENT", 1)?;
    let id = text(&draft["adjustment"], "id")?;
    let before = stock.detail(id)?;
    expect_field(&before["approval"], "instance", &Value::Null)?;
    let old_definition = &before["approval"]["definition"];
    let document_version = text(&before["approval"]["submit_command"], "expected_version")?;
    let published = if case.id == "TC_136" {
        let updated = definitions::create_published(
            session,
            admin,
            "stock_adjustment",
            text(&approver, "userid")?,
            "it-upgrade-stock-definition",
        )?;
        ensure(
            text(&updated, "definition_id")? != text(old_definition, "id")?,
            "publishing a replacement preserved the old definition ID",
        )?;
        expect_field(&stock.detail(id)?["approval"], "definition", old_definition)?;
        Some(updated)
    } else {
        None
    };
    let response = exercise(
        case,
        session,
        Some(admin),
        &[
            ("adjustment_id", id),
            ("document_version", document_version),
            ("approval_binding_version", "1"),
            ("request_key", "it-upgrade-stock-binding"),
        ],
    )?;
    let after = stock.detail(id)?;
    let Some(published) = published else {
        failed(&response, "CONFLICT")?;
        ensure(
            text(&response, "errorMessage")?.contains("最新"),
            "already-current binding conflict lacks the latest-definition wording",
        )?;
        return ensure(after == before, "rejected binding upgrade updated the persisted stock draft");
    };
    ok(&response)?;
    let binding = &response["data"]["new_binding"];
    expect_field(binding, "approval_process_definition_id", &published["definition_id"])?;
    expect_field(binding, "approval_binding_version", &json!("2"))?;
    expect_field(&after["approval"]["definition"], "id", &published["definition_id"])?;
    expect_field(&after["approval"]["definition"], "version", &binding["approval_definition_version"])?;
    expect_field(&after["approval"], "instance", &Value::Null)
}

pub(super) fn restricted_batch(case: &Case, session: &TestSession) -> Result<()> {
    let visible = ApprovalStock::new(session)?;
    let root = &visible.stock.admin;
    let other = definitions::create_approver(session, root, "it-private-material-second-owner")?;
    visible.stock.set_scope(&other, "stock_adjustment", "detail", &[&visible.stock.warehouse])?;
    definitions::create_published(
        session,
        root,
        "stock_adjustment",
        &other,
        "it-private-material-second-definition",
    )?;
    let draft = visible.stock.draft("IT-PRIVATE-MATERIAL-SECOND-ADJUSTMENT", 1)?;
    let private = visible.stock.submit(&draft, "it-private-material-inaccessible-instance")?;
    let private_id = text(&private["approval"]["instance"], "id")?;
    let root_view = get_data(session, root, &format!("{APPROVALS}/{private_id}/materials"))?;
    ensure(root_view.is_object(), "control approval has no persisted frozen materials")?;
    let denied = session.request(
        "GET",
        &format!("{APPROVALS}/{private_id}/materials"),
        Some(&visible.approver),
        None,
        404,
    )?;
    failed(&denied, "NOT_FOUND")?;
    let fields = [
        ("inaccessible_instance_id", private_id),
        ("instance_id", visible.instance()?),
        ("adjustment_id", visible.adjustment()?),
        ("subject_version", text(&visible.before["approval"]["submit_command"], "expected_subject_version")?),
    ];
    let body = private_response(case, session, &visible.approver, &fields)?;
    let [inaccessible, allowed] = array(&body, "data")? else {
        return Err("approved material batch must preserve two requested results".into());
    };
    expect_field(inaccessible, "status", &json!("unavailable"))?;
    expect_field(allowed, "status", &json!("available"))?;
    expect_field(&allowed["materials"], "document_id", &json!(visible.adjustment()?))
}

pub(super) fn any_one_approves(case: &Case, session: &TestSession) -> Result<()> {
    let stock = Stock::new(session)?;
    let admin = &stock.admin;
    let accounts = ["it-or-sign-first", "it-or-sign-alternate", "it-or-sign-next"];
    let mut ids = Vec::new();
    let mut actors = Vec::new();
    for login in accounts {
        let actor = definitions::create_approver(session, admin, login)?;
        stock.set_scope(&actor, "stock_adjustment", "detail", &[&stock.warehouse])?;
        ids.push(actor);
        actors.push(session.login(login, TEST_PASSWORD)?);
    }
    let draft = definitions::draft(session, admin, "stock_adjustment", "it-or-sign-definition")?;
    let mut first = definitions::node("任一库存复核人", 1, &ids[0]);
    first["additional_assignee_user_ids"] = json!([ids[1]]);
    let configured = definitions::save_nodes(
        session,
        admin,
        &draft,
        "it-or-sign-nodes",
        json!([first, definitions::node("独立终审", 2, &ids[2])]),
        None,
    )?;
    definitions::publish(session, admin, &configured, "it-or-sign-publish")?;
    let pending = stock.draft("IT-OR-SIGN-STOCK-ADJUSTMENT", 1)?;
    let started = stock.submit(&pending, "it-or-sign-submit")?;
    let instance_id = text(&started["approval"]["instance"], "id")?;
    let open = |auth: &str| -> Result<Value> {
        let page = get_data(
            session,
            auth,
            "/admin/work-items?scope=mine&work_item_type=DOCUMENT_APPROVAL&page_size=20",
        )?;
        let [entry] = array(&page, "items")? else {
            return Err(format!("expected one actual open task: {page}").into());
        };
        expect_field(entry, "status", &json!("OPEN"))?;
        Ok(entry.clone())
    };
    let first = open(&actors[0])?;
    let alternate = open(&actors[1])?;
    let alternate_id = text(&alternate, "id")?;
    ensure(first["id"] != alternate_id, "or-sign members unexpectedly share a task ID")?;
    let applied = session.request(
        "POST",
        DECISION,
        Some(&actors[0]),
        Some(&json!({
            "work_item_id":first["id"], "expected_task_version":first["task_version"],
            "decision":"APPROVE", "idempotency_key":"it-or-sign-winning-decision",
        })),
        200,
    )?;
    ok(&applied)?;
    expect_field(&applied["data"], "instance_status", &json!("RUNNING"))?;
    let next = open(&actors[2])?;
    expect_field(&applied["data"]["next_open_task"], "work_item_id", &next["id"])?;
    let closed = get_data(session, admin, &format!("/admin/work-items/{alternate_id}"))?;
    expect_field(&closed, "status", &json!("CLOSED"))?;
    let before = get_data(session, admin, &format!("{APPROVALS}/{instance_id}/history?limit=20"))?;
    let result = exercise(
        case,
        session,
        Some(&actors[1]),
        &[
            ("other_approver_work_item_id", alternate_id),
            ("task_version", text(&closed, "task_version")?),
            ("request_key", "it-or-sign-late-decision"),
        ],
    )?;
    failed(&result, "APPROVAL_TASK_NOT_OPEN")?;
    ensure(open(&actors[2])? == next, "alternate approval created or changed the independent next task")?;
    ensure(
        get_data(session, admin, &format!("{APPROVALS}/{instance_id}/history?limit=20"))? == before,
        "alternate approval changed execution history",
    )
}

pub(super) fn started_unread_owner(case: &Case, session: &TestSession) -> Result<()> {
    let first = ApprovalStock::new(session)?;
    let root = &first.stock.admin;
    let (other, _) = provision(session, root, "it-approval-other-submitter", TEST_PASSWORD, &["*:*"], &[])?;
    crate::cases::finance::assign_home_department(session, root, &other)?;
    for action in ["create", "detail", "submit"] {
        first.stock.set_scope(&other, "stock_adjustment", action, &[&first.stock.warehouse])?;
    }
    let other_token = session.login("it-approval-other-submitter", TEST_PASSWORD)?;
    let baseline = get_data(session, &other_token, &case.url)?;
    expect_field(&baseline, "unread_count", &json!(0))?;
    first.confirm()?;
    let before = get_data(session, root, &case.url)?;
    expect_field(&before, "unread_count", &json!(1))?;
    let balance = first.stock.get(&format!("/admin/stock-balances/{}", first.stock.balance))?;
    let balance = &balance["balance"];
    let draft = session.request("POST", "/admin/stock-adjustments", Some(&other_token), Some(&json!({
        "adjustment_no":"IT-APPROVAL-OTHER-SUBMITTER", "balance_id":first.stock.balance,
        "expected_balance_version":balance["version"], "warehouse_id":first.stock.warehouse,
        "reason_type":"STOCK_GAIN", "lines":[{"sku_id":balance["sku_id"],"quantity":"2","direction":"INCREASE"}],
        "note":"另一个发起人的盘点结果", "occurred_at":1796000000,
    })), 200)?;
    ok(&draft)?;
    let id = text(&draft["data"]["adjustment"], "id")?;
    let path = format!("/admin/stock-adjustments/{id}");
    let detail = get_data(session, &other_token, &path)?;
    let command = &detail["approval"]["submit_command"];
    let submitted = session.request("POST", &format!("{path}/submit"), Some(&other_token), Some(&json!({
        "expected_version":command["expected_version"], "expected_subject_version":command["expected_subject_version"],
        "reason_type":"STOCK_GAIN", "lines":[{"line_id":detail["lines"][0]["id"],"quantity":"2","direction":"INCREASE"}],
        "balances":[{"balance_id":first.stock.balance,"expected_version":balance["version"]}],
        "note":"另一个发起人的盘点结果", "occurred_at":1796000000,"idempotency_key":"it-approval-other-submit",
    })), 200)?;
    ok(&submitted)?;
    first.stock.decide(
        &first.approver,
        &submitted["data"],
        "APPROVE",
        "核对后批准",
        "it-approval-other-decision",
    )?;
    let response = exercise(case, session, Some(root), &[])?;
    ok(&response)?;
    expect_field(&response["data"], "unread_count", &before["unread_count"])?;
    let second = exercise(case, session, Some(&other_token), &[])?;
    ok(&second)?;
    expect_field(&second["data"], "unread_count", &json!(1))
}

fn structural_cancel(case: &Case, f: &ApprovalStock<'_>) -> Result<()> {
    let session = f.stock.session;
    let root = &f.stock.admin;
    let id = f.instance()?;
    let task_path = format!("/admin/work-items/{}", f.task()?);
    let (version, stale, execution, before, history, closed) = (|| -> Result<_> {
        let first = f.approve_without_reason()?;
        expect_field(&first, "instance_status", &json!("BLOCKED"))?;
        let owner = f.stock.get("/account/profile")?;
        let owner_id = text(&owner, "userid")?;
        session.change_approval_history_fixture("stamp_structural_blocker", id, owner_id)?;
        let options_path = format!("{APPROVALS}/{id}/recovery-options");
        let options = f.stock.get(&options_path)?;
        expect_field(&options, "actions", &json!(["CANCEL_BLOCKED"]))?;
        let stale = text(&options, "expected_instance_version")?.to_owned();
        if case.id == "TC_1740" {
            session.change_approval_history_fixture("advance_blocked_instance", id, owner_id)?;
        }
        let current = f.stock.get(&options_path)?;
        let version = text(&current, "expected_instance_version")?.to_owned();
        if case.id == "TC_1740" {
            ensure(stale != version, "the blocked approval fixture did not advance the instance token")?;
        }
        expect_field(&current, "expected_execution_version", &options["expected_execution_version"])?;
        let execution = text(&current, "expected_execution_version")?.to_owned();
        let before = f.instance_detail()?;
        expect_field(&before, "status", &json!("BLOCKED"))?;
        let history = f.history()?;
        let closed = f.stock.get(&task_path)?;
        ensure(closed["status"] != "OPEN", "the original approval task is still open")?;
        Ok((version, stale, execution, before, history, closed))
    })()
    .map_err(|error| {
        format!("CSV_BLOCKED cannot establish the historical structural approval blocker: {error}")
    })?;
    let fields = [
        ("instance_id", id),
        ("instance_version", version.as_str()),
        ("stale_instance_version", stale.as_str()),
        ("execution_version", execution.as_str()),
        ("request_key", "it-structural-approval-cancel"),
    ];
    let response = exercise(case, session, Some(root), &fields)?;
    if case.id == "TC_1740" {
        failed(&response, "CONFLICT")?;
        ensure(
            f.instance_detail()? == before && f.history()? == history,
            "stale cancel changed the instance or execution",
        )?;
    } else {
        ok(&response)?;
        expect_field(&response["data"], "instance_status", &json!("CANCELLED"))?;
        expect_field(&f.instance_detail()?, "status", &json!("CANCELLED"))?;
    }
    let after = f.stock.get(&task_path)?;
    for field in ["status", "task_version", "owner_user_id"] {
        expect_field(&after, field, &closed[field])?;
    }
    Ok(())
}
