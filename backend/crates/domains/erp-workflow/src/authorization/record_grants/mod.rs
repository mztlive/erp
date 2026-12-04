//! 从已持久化的审批、分派和开票事实核对记录授权证据。
mod errors;
mod readiness;
mod rules;

use erp_identity::Result;
use erp_identity::entity::resource_access::event::{GrantEvent, GrantEventPayload};
use erp_identity::entity::resource_access::{GrantTarget, ResourceKind, SourceUpdate};
use mongodb::Database;
use persistence_core::Executor;
pub use readiness::{approval_readiness, invoice_pending};
use rules::{AssignmentEvidence, InvoiceEvidence};

use super::grant_facts::{
    find_approval_snapshot, find_assignment_snapshots, find_latest_invoice_approval_snapshot,
};
use crate::entity::work_item::WorkItemType;
use crate::ports::invoice_grants::InvoiceGrantFinance;
use crate::repository::{WorkItemCommandExt, WorkItemExt};

/// 按当前执行器重验正式分派、关联与版本，生成该来源的完整授权目标。
pub async fn compute_source(
    db: &Database,
    event: &GrantEvent,
    finance: &dyn InvoiceGrantFinance,
    ex: &mut dyn Executor,
) -> Result<SourceUpdate> {
    let (target, version) = target(db, event, finance, ex).await?;
    if event.source != event.evidence.payload.source(&event.evidence.recipient)?
        || version < event.evidence.fact_version
    {
        return Err(errors::grant_relationship_mismatch());
    }

    Ok(SourceUpdate {
        key: event.source.clone(),
        rule_version: 1,
        fact_version: version,
        targets: vec![target],
        reason: "正式业务分配自动读取授权".into(),
    })
}

async fn target(
    db: &Database,
    event: &GrantEvent,
    finance: &dyn InvoiceGrantFinance,
    ex: &mut dyn Executor,
) -> Result<(GrantTarget, u64)> {
    Ok(match &event.evidence.payload {
        GrantEventPayload::InvoiceTaskReassigned { work_item_id, command_receipt_id } => {
            reassignment(db, event, work_item_id, command_receipt_id, finance, ex).await?
        },
        GrantEventPayload::InvoiceApproved { invoice_request_id, approval_instance_id, work_item_id } => {
            invoice(db, event, invoice_request_id, approval_instance_id, work_item_id, finance, ex).await?
        },
        GrantEventPayload::SalesOrderApprovalAssigned {
            sales_order_id,
            approval_instance_id,
            node_id,
            assignment_id,
        } => {
            approval(
                db,
                event,
                GrantTarget { resource: ResourceKind::SalesOrder, id: sales_order_id.clone() },
                approval_instance_id,
                node_id,
                assignment_id,
                ex,
            )
            .await?
        },
        GrantEventPayload::PurchaseOrderApprovalAssigned {
            purchase_order_id,
            approval_instance_id,
            node_id,
            assignment_id,
        } => {
            approval(
                db,
                event,
                GrantTarget { resource: ResourceKind::PurchaseOrder, id: purchase_order_id.clone() },
                approval_instance_id,
                node_id,
                assignment_id,
                ex,
            )
            .await?
        },
    })
}

async fn reassignment(
    db: &Database,
    event: &GrantEvent,
    task_id: &str,
    receipt_id: &str,
    finance: &dyn InvoiceGrantFinance,
    ex: &mut dyn Executor,
) -> Result<(GrantTarget, u64)> {
    let task =
        db.work_items().find_by_id(task_id, ex).await?.ok_or_else(errors::grant_relationship_mismatch)?;
    let receipt = db
        .work_item_command_receipts()
        .find_by_id(receipt_id, ex)
        .await?
        .ok_or_else(errors::grant_relationship_mismatch)?;
    let expected = receipt
        .invoice_grant(&task)
        .map_err(|_| errors::grant_relationship_mismatch())?
        .ok_or_else(errors::grant_relationship_mismatch)?;
    if expected != event.evidence {
        return Err(errors::grant_relationship_mismatch());
    }

    let request_id = finance
        .request_id_for_task(db, task_id, ex)
        .await?
        .ok_or_else(errors::grant_relationship_mismatch)?;
    let approval = find_latest_invoice_approval_snapshot(db, &request_id, ex)
        .await?
        .ok_or_else(errors::grant_relationship_mismatch)?;

    let (target, _) = invoice(db, event, &request_id, &approval.id, task_id, finance, ex).await?;
    Ok((target, task.base.version))
}

async fn invoice(
    db: &Database,
    event: &GrantEvent,
    request_id: &str,
    approval_id: &str,
    task_id: &str,
    finance: &dyn InvoiceGrantFinance,
    ex: &mut dyn Executor,
) -> Result<(GrantTarget, u64)> {
    let request =
        finance.request(db, request_id, ex).await?.ok_or_else(errors::grant_relationship_mismatch)?;
    let approval =
        find_approval_snapshot(db, approval_id, ex).await?.ok_or_else(errors::grant_relationship_mismatch)?;
    let task =
        db.work_items().find_by_id(task_id, ex).await?.ok_or_else(errors::grant_relationship_mismatch)?;
    let (account_id, account_order) = finance
        .account_sales_order(db, &request.account_id, ex)
        .await?
        .ok_or_else(errors::grant_relationship_mismatch)?;

    InvoiceEvidence {
        approved: approval.approved,
        request_approved: request.approved,
        approval_kind: &approval.subject_kind,
        approval_request: &approval.subject_id,
        request_id,
        approval_version: approval.subject_version,
        request_version: request.approval_version,
        request_task: request.task_id.as_deref(),
        task_id,
        invoice_task: task.work_item_type == WorkItemType::SalesInvoiceExecution,
        task_kind: &task.business_object_type,
        task_account: &task.business_object_id,
        request_account: &request.account_id,
        account_id: &account_id,
        request_sales: &request.sales_order_id,
        account_sales: &account_order,
        historical_recipient: task.responsibility_actor_ids.contains(&event.evidence.recipient),
    }
    .validate()?;

    Ok((GrantTarget { resource: ResourceKind::SalesOrder, id: request.sales_order_id }, request.version))
}
async fn approval(
    db: &Database,
    event: &GrantEvent,
    target: GrantTarget,
    instance_id: &str,
    node: &str,
    assignment: &str,
    ex: &mut dyn Executor,
) -> Result<(GrantTarget, u64)> {
    let (instance, execution) =
        find_assignment_snapshots(db, instance_id, assignment, &event.evidence.recipient, ex)
            .await?
            .ok_or_else(errors::grant_relationship_mismatch)?;

    AssignmentEvidence {
        subject_kind: &instance.subject_kind,
        subject_id: &instance.subject_id,
        resource: target.resource,
        target_id: &target.id,
        instance_id,
        execution_instance: &execution.process_instance_id,
        node,
        execution_node: &execution.node_key,
        blocked: execution.blocked,
        participant: execution.has_recipient,
    }
    .validate()?;
    Ok((target, instance.version))
}
