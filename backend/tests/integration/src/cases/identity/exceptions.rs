use super::*;
use crate::cases::finance::assign_home_department;
use crate::cases::supplier::integration_tasks_for_work_items;

pub(super) fn close(case: &Case, session: &TestSession) -> Result<()> {
    let root = session.login_admin()?;
    let [exception, replacement] = integration_tasks_for_work_items(session)?;
    let id = text(&exception, "work_item_id")?;
    let replacement_id = text(&replacement, "work_item_id")?;
    let task = |id: &str| get_data(session, &root, &format!("/admin/work-items/{id}"));
    let original = task(id)?;
    let replacement_task = task(replacement_id)?;
    for item in [&original, &replacement_task] {
        expect_field(item, "business_object_type", &json!("integration_error_task"))?;
        expect_field(item, "status", &json!("OPEN"))?;
        expect_field(item, "work_item_type", &original["work_item_type"])?;
    }
    let version = text(&original, "task_version")?;
    let before = if case.id == "TC_3400" {
        let (owner, _) = provision(
            session,
            &root,
            "it-advanced-error-task-owner",
            TEST_PASSWORD,
            &["work_item:detail", "integration_error_task:detail"],
            &[],
        )?;
        assign_home_department(session, &root, &owner)?;
        let candidates = get_array(session, &root, &format!("/admin/work-items/{id}/reassign-candidates"))?;
        if !candidates.iter().any(|candidate| candidate["user_id"] == owner) {
            return Err(format!("CSV_BLOCKED real exception task had no valid secondary owner to advance its version: {candidates:?}").into());
        }
        let reassign = session.request(
            "POST",
            &format!("/admin/work-items/{id}/reassign"),
            Some(&root),
            Some(&json!({
                "expected_task_version":version, "target_user_id":owner, "reason":"测试真实异常转交后再关闭",
                "idempotency_key":"it-advance-w29-task",
            })),
            200,
        )?;
        ok(&reassign)?;
        let advanced = task(id)?;
        expect_field(&advanced, "owner_user_id", &json!(owner))?;
        ensure(
            text(&advanced, "task_version")?.parse::<u64>()? > version.parse::<u64>()?,
            "reassignment did not advance the genuine exception task",
        )?;
        advanced
    } else {
        original.clone()
    };
    let response = exercise(
        case,
        session,
        Some(&root),
        &[
            ("work_item_id", id),
            ("replacement_work_item_id", replacement_id),
            ("task_version", version),
            ("stale_task_version", version),
            ("request_key", "it-close-real-exception"),
        ],
    )?;
    let stored = task(id)?;
    if matches!(case.id.as_str(), "TC_1546" | "TC_1547") {
        ok(&response)?;
        expect_field(&response["data"], "id", &json!(id))?;
        expect_field(&response["data"], "task_version", &stored["task_version"])?;
        expect_field(&stored, "status", &json!("CLOSED"))?;
        ensure(stored["task_version"] != version, "closing the work item did not advance its version")?;
    } else if case.id == "TC_3400" {
        failed(&response, "WORK_ITEM_VERSION_CONFLICT")?;
        expect_field(&response, "retryable", &json!(true))?;
        ensure(stored == before, "stale close changed the updated open W29 task")?;
    } else {
        failed(&response, "INVALID_REQUEST")?;
        let message = text(&response, "errorMessage")?;
        let reason = if case.id == "TC_3399" { "自身" } else { "替代" };
        ensure(
            message.contains(reason) || response["fieldErrors"].to_string().contains(reason),
            &format!("wrong invalid replacement hint: {response}"),
        )?;
        ensure(stored == before, "invalid replacement closed or modified the original exception")?;
    }
    ensure(task(replacement_id)? == replacement_task, "original exception close changed its alternative")
}

pub(super) fn completed_history(case: &Case, session: &TestSession) -> Result<()> {
    use crate::cases::fulfillment::WarehouseShipment;

    let stock = WarehouseShipment::new(session, "1")?;
    let root = &stock.sales.base.token;
    let approver = stock.sales.configure_approval()?;
    let other_history = get_data(
        session,
        approver,
        "/admin/work-items?scope=history&status=COMPLETED&work_item_type=DOCUMENT_APPROVAL&page_size=20",
    )?;
    let [other] = array(&other_history, "items")? else {
        return Err("expected another participant's completed sales approval".into());
    };
    let other_id = text(other, "id")?;
    stock.allocate("1")?;
    let deliveries = stock.deliveries()?;
    let [shipment] = array(&deliveries, "items")? else {
        return Err("expected one outbound warehouse shipment".into());
    };
    let delivery = text(shipment, "id")?;
    stock.prepare_packing(delivery)?;
    let queue = get_data(session, root, "/admin/work-items/fulfillment-queue?page_size=20")?;
    let shipment_task = find(array(&queue, "items")?, "operation_id", delivery)?;
    let completed_id = text(shipment_task, "work_item_id")?;
    stock.post(delivery)?;
    let completed = get_data(session, root, &format!("/admin/work-items/{completed_id}"))?;
    expect_field(&completed, "status", &json!("COMPLETED"))?;
    let [closed, open] = integration_tasks_for_work_items(session)?;
    let closed_id = text(&closed, "work_item_id")?;
    let open_id = text(&open, "work_item_id")?;
    let initial = get_data(session, root, &format!("/admin/work-items/{closed_id}"))?;
    let close_path = format!("/admin/work-items/{closed_id}/close");
    let receipt = session.request("POST", &close_path, Some(root), Some(&json!({
        "expected_task_version":initial["task_version"], "reason_code":"MISROUTED", "comment":"准备已关闭的历史对照任务",
        "idempotency_key":"it-work-item-history-closed",
    })), 200)?;
    ok(&receipt)?;
    let closed = get_data(session, root, &format!("/admin/work-items/{closed_id}"))?;
    let open = get_data(session, root, &format!("/admin/work-items/{open_id}"))?;
    expect_field(&closed, "status", &json!("CLOSED"))?;
    expect_field(&open, "status", &json!("OPEN"))?;
    let response = exercise(case, session, Some(root), &[])?;
    ok(&response)?;
    let page = &response["data"];
    let rows = array(page, "items")?;
    find(rows, "id", completed_id)?;
    for item in rows {
        let id = text(item, "id")?;
        ensure(
            ![closed_id, open_id, other_id].contains(&id),
            "completed history included another participant or a non-completed task",
        )?;
        expect_field(item, "status", &json!("COMPLETED"))?;
    }
    Ok(())
}
