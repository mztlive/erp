//! 采购退货单提交启动：构造 `prepare_start` 输入并持久化运行事实、快照与入口任务。

use application_core::{AuditActor, CommandReceipt};
use bpm::model::SubjectRef;
use erp_approval_runtime::approval_start::{StartTaskContext, persist_start_runtime, persist_start_tasks};
use erp_audit::AuditActorLogs;
use erp_core::common::time::Instant;
use erp_returns::entity::returns::PurchaseReturnOrder;
use erp_returns::repository::ReturnsExt;
use erp_workflow::entity::approval_integration::ApprovalSubjectSnapshotPayload;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::service::approval::execution::apply_plan::PlannedWrites;
use erp_workflow::service::approval::execution::{PreparedExecution, StartExecutionInput};
use erp_workflow::service::approval::resubmission::complete_resubmission;
use mongodb::Database;
use persistence_core::Executor;

use super::super::adapter::purchase_return_object_readable;
use super::common::{ReverseStartContracts, ReverseStartInput, build_reverse_start_input};
use super::prepare::load_start_receipt_for_document_type;
use super::reversal_submit::{committed_reversal_submit, persist_start_guard, persist_submit_receipt};
use crate::{Result, ReverseFlowPorts};

pub async fn load_purchase_return_start_receipt(
    db: &Database,
    subject: &SubjectRef,
    subject_version: u32,
    idempotency_key: &str,
    executor: &mut dyn Executor,
) -> Result<Option<bpm::model::ApprovalCommandReceipt>> {
    load_start_receipt_for_document_type(
        db,
        DocumentType::PurchaseReturnOrder,
        subject,
        subject_version,
        idempotency_key,
        executor,
    )
    .await
}

pub fn build_purchase_return_start_input(input: ReverseStartInput<'_>) -> Result<StartExecutionInput> {
    build_reverse_start_input(
        input,
        &ReverseStartContracts {
            document_type: DocumentType::PurchaseReturnOrder,
            readable: purchase_return_object_readable,
            version_mismatch: "采购退货单的审批流程版本不一致，请联系管理员核对",
            empty_definition: "采购退货单审批流程没有配置审批步骤，请联系管理员补全",
        },
    )
}

pub struct PurchaseReturnStartPersistInput {
    pub command_receipt: Option<CommandReceipt>,
    pub resubmission_reason: Option<String>,
    pub order: PurchaseReturnOrder,
    pub actor: AuditActor,
    pub id: String,
    pub snapshot_payload: ApprovalSubjectSnapshotPayload,
    pub prepared: PreparedExecution,
    pub owner_role: &'static str,
    pub organization_id: String,
    pub now: Instant,
}

pub async fn persist_purchase_return_start(
    db: &Database,
    rbac: &ReverseFlowPorts,
    input: PurchaseReturnStartPersistInput,
    executor: &mut dyn Executor,
) -> Result<()> {
    if let Some(receipt) = input.command_receipt.as_ref()
        && committed_reversal_submit(db, &input.id, receipt, executor).await?.is_some()
    {
        return Ok(());
    }

    let PurchaseReturnStartPersistInput {
        command_receipt,
        resubmission_reason,
        mut order,
        actor,
        id,
        snapshot_payload,
        prepared,
        owner_role,
        organization_id,
        now,
    } = input;
    let PreparedExecution::Apply(writes) = prepared else {
        return Err(crate::errors::messages::reverse_flow::submission_record_missing());
    };

    let audit = actor.resource_log("purchase_return_order.submit", "purchase_return_order", id.clone())?;
    persist_start_guard(db, DocumentType::PurchaseReturnOrder, &writes, now, executor).await?;
    db.purchase_return_orders().update(&mut order, executor).await?;

    persist_purchase_return_runtime(
        resubmission_reason.as_deref(),
        db,
        rbac,
        &writes,
        &snapshot_payload,
        StartTaskContext {
            document_type: DocumentType::PurchaseReturnOrder,
            owner_role,
            organization_id: &organization_id,
            now,
        },
        executor,
    )
    .await?;

    if let Some(receipt) = command_receipt.as_ref() {
        persist_submit_receipt(db, receipt, id, &audit, executor).await?;
    } else {
        erp_audit::execution::persist_log(db, &audit, executor).await?;
    }
    Ok(())
}

pub async fn persist_purchase_return_runtime(
    resubmission_reason: Option<&str>,
    db: &Database,
    rbac: &ReverseFlowPorts,
    writes: &PlannedWrites,
    snapshot_payload: &ApprovalSubjectSnapshotPayload,
    context: StartTaskContext<'_>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let context = StartTaskContext { document_type: DocumentType::PurchaseReturnOrder, ..context };
    let mut snapshot = persist_start_runtime(
        db,
        &rbac.identity,
        writes,
        snapshot_payload,
        context.now,
        "启动计划缺少入口执行，不得提交采购退货单",
        executor,
    )
    .await?;

    snapshot.display = Some(
        erp_read_workbench::workbench::capture_approval_display(
            db,
            snapshot.document_type,
            &snapshot.business_object_id,
            executor,
        )
        .await?,
    );
    complete_resubmission(
        db,
        &mut snapshot,
        resubmission_reason,
        writes.instance.started_by.as_str(),
        context.now,
        executor,
    )
    .await?;
    rbac.runtime.persist_start_snapshot(db, snapshot, executor).await?;

    persist_start_tasks(db, writes, context, executor).await.map(|_| ()).map_err(Into::into)
}
