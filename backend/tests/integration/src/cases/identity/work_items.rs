use super::*;
use crate::cases::inventory::Stock;

const QUEUE: &str = "/admin/work-items";
const KEY: &str = "erp-it-abandon-stock-rework";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let stock = Stock::new(session)?;
    let login = "erp-it-work-item-approver";
    let approver_id = definitions::create_approver(session, &stock.admin, login)?;
    stock.set_scope(&approver_id, "stock_adjustment", "detail", &[&stock.warehouse])?;
    definitions::create_published(
        session,
        &stock.admin,
        "stock_adjustment",
        &approver_id,
        "erp-it-queue-definition",
    )?;
    let token = session.login(login, TEST_PASSWORD)?;
    let draft = stock.draft("ERP-IT-QUEUE-TASK-1", 1)?;
    let started = stock.submit(&draft, "erp-it-first-queue-task")?;
    let instance = &started["approval"]["instance"];
    let task = text(instance, "current_task_id")?;
    let version = text(instance, "current_task_version")?;
    let fields = [("work_item_id", task), ("approval_work_item_id", task)];
    match case.id.as_str() {
        "TC_1528" | "TC_3390" => queue_page(case, &stock, &token, task),
        "TC_1536" | "TC_1537" => {
            let body = exercise(case, session, Some(&token), &fields)?;
            ok(&body)?;
            expect_field(&body["data"], "id", &json!(task))?;
            expect_field(&body["data"], "task_version", &json!(version))?;
            expect_field(&body["data"], "responsibility_kind", &json!("PERSONAL_APPROVAL"))
        },
        "TC_1542" => {
            let before = stock.get(&format!("{QUEUE}/{task}"))?;
            let body = exercise(case, session, Some(&stock.admin), &fields)?;
            failed(&body, "APPROVAL_GENERIC_WORK_ITEM_MUTATION_FORBIDDEN")?;
            ensure(
                stock.get(&format!("{QUEUE}/{task}"))? == before,
                "candidate lookup modified approval task",
            )
        },
        "TC_1549" | "TC_1550" | "TC_3401" | "TC_3402" | "TC_3403" => abandon(case, &stock, &token, &started),
        _ => unreachable!(),
    }
}

fn queue_page(case: &Case, stock: &Stock<'_>, token: &str, first_task: &str) -> Result<()> {
    let mut ids = vec![first_task.to_owned()];
    if case.id == "TC_1528" {
        for number in 2..=11 {
            let draft = stock.draft(&format!("ERP-IT-QUEUE-TASK-{number}"), 1)?;
            let instance = stock.submit(&draft, &format!("erp-it-queue-task-{number}"))?;
            ids.push(text(&instance["approval"]["instance"], "current_task_id")?.to_owned());
        }
    }
    let first = get_data(stock.session, token, &format!("{QUEUE}?scope=mine&page=1&page_size=10"))?;
    let previous = array(&first, "items")?;
    ensure(previous.len() == ids.len().min(10), "first page did not see all the seeded approvals")?;
    let context = text(&first, "queue_context_id")?;
    let version = text(&first, "scope_version")?;
    let body = exercise(
        case,
        stock.session,
        Some(token),
        &[
            ("queue_context_id", context),
            ("scope_version", version),
            ("previous_queue_context_id", context),
            ("previous_scope_version", version),
            ("new_filter", "erp-it-new-filter"),
        ],
    )?;
    if case.id == "TC_3390" {
        failed(&body, "DATA_SCOPE_CHANGED")?;
        return ensure(
            text(&body, "errorMessage")?.contains("第一页"),
            "missing refresh hint for stale queue",
        );
    }
    ok(&body)?;
    expect_field(&body["data"], "page", &json!(2))?;
    expect_field(&body["data"], "total", &json!(ids.len()))?;
    let [next] = array(&body["data"], "items")? else {
        return Err("expected exactly one task on page 2".into());
    };
    let id = text(next, "id")?;
    ensure(
        ids.iter().any(|candidate| candidate == id) && previous.iter().all(|old| old["id"] != id),
        "later page returned an unexpected or duplicate task",
    )
}

fn abandon(case: &Case, stock: &Stock<'_>, approver: &str, started: &Value) -> Result<()> {
    stock.decide(approver, started, "REJECT", "测试驳回后保留原稿", "erp-it-queue-reject")?;
    let instance_id = text(&started["approval"]["instance"], "id")?;
    let detail = stock.get(&format!("/admin/approval-instances/{instance_id}"))?;
    let task = text(&detail, "rework_task_id")?;
    let path = format!("{QUEUE}/{task}");
    let before = stock.get(&path)?;
    expect_field(&before, "status", &json!("OPEN"))?;
    let version = text(&before, "task_version")?;
    let fields = [("work_item_id", task), ("task_version", version), ("request_key", KEY)];
    if case.id == "TC_3401" {
        let advance = stock.session.request("POST", &format!("{path}/abandon-rework"), Some(&stock.admin), Some(&json!({
            "expected_task_version":version, "reason":"先确认结束原有驳回任务", "idempotency_key":"it-initial-abandon-version",
        })), 200)?;
        ok(&advance)?;
        let changed = stock.get(&path)?;
        expect_field(&changed, "status", &json!("CLOSED"))?;
        ensure(
            changed["task_version"] != version,
            "initial abandonment did not update the rework task version",
        )?;
        let audit = audit_items(stock.session, &stock.admin, "resource_type=work_item&success=true")?;
        let response = exercise(
            case,
            stock.session,
            Some(&stock.admin),
            &[("work_item_id", task), ("stale_task_version", version), ("request_key", KEY)],
        )?;
        failed(&response, "CONFLICT")?;
        ensure(stock.get(&path)? == changed, "stale abandonment changed rework state")?;
        return ensure(
            audit_items(stock.session, &stock.admin, "resource_type=work_item&success=true")? == audit,
            "stale abandonment wrote a success audit",
        );
    }
    let original = if matches!(case.id.as_str(), "TC_3402" | "TC_3403") {
        let body = stock.session.request("POST",&format!("{path}/abandon-rework"),Some(&stock.admin),
            Some(&json!({"expected_task_version":version,"reason":"暂不继续处理此轮驳回","idempotency_key":KEY})),200)?;
        ok(&body)?;
        Some(body["data"].clone())
    } else {
        None
    };
    let audited = if original.is_some() {
        Some(audit_items(stock.session, &stock.admin, "resource_type=work_item&success=true")?)
    } else {
        None
    };
    let response = exercise(case, stock.session, Some(&stock.admin), &fields)?;
    let persisted = stock.get(&path)?;
    if case.id == "TC_1550" {
        failed(&response, "INVALID_REQUEST")?;
        return ensure(persisted == before, "invalid abandonment closed or changed a rework task");
    }
    if case.id == "TC_3403" {
        failed(&response, "CONFLICT")?;
    } else {
        ok(&response)?;
        expect_field(&response["data"], "id", &json!(task))?;
        expect_field(&response["data"], "task_version", &persisted["task_version"])?;
        if let Some(original) = original {
            expect_field(&response, "data", &original)?;
        }
    }
    expect_field(&persisted, "status", &json!("CLOSED"))?;
    let rejected = stock.detail(text(&started["adjustment"], "id")?)?;
    expect_field(&rejected["adjustment"], "status", &json!("REJECTED"))?;
    ensure(
        rejected["approval"]["submit_command"].is_object(),
        "abandonment removed the draft resubmit command",
    )?;
    if let Some(audited) = audited {
        ensure(
            audit_items(stock.session, &stock.admin, "resource_type=work_item&success=true")? == audited,
            "abandonment replay or conflict added a duplicate audit",
        )?;
    }
    Ok(())
}
