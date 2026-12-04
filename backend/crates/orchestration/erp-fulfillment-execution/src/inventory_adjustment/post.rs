use application_core::AuditActor;
use bpm::ids::{ApprovalNodeExecutionId, ApprovalProcessInstanceId};
use bpm::model::types::{ApprovalNodeExecutionStatus, ApprovalProcessInstanceStatus};
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::ids::StockAdjustmentId;
use erp_inventory::{InventoryExt, StockAdjustment, StockAdjustmentView};
use erp_workflow::entity::approval_integration::ApprovalSubjectSnapshot;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::entity::work_item::{AssignmentSource, WorkItemStatus, WorkItemType};
use erp_workflow::repository::prelude::*;
use erp_workflow::service::approval::process_kind::process_kind_of;
use erp_workflow::service::approval::stock_adjustment::load_approval_binding;
use erp_workflow::{ApprovalActionContext, ApprovalIntegrationExt, BpmExt, WorkItemExt};
use mongodb::Database;
use persistence_core::Executor;

use super::InventoryAdjustmentProcess;
use super::adapter::{require_frozen_binding, stock_adjustment_adapter};
use crate::{Error, Result};

impl InventoryAdjustmentProcess {
    /// 库存调整审批最终通过时，由 §4.4.4 约定的端口过账。复用决定事务，按冻结的实例、执行、任务、业务对象和主题版本
    /// 核对运行上下文后，写入单据、库存流水、余额和审计，返回事务内的已过账视图。
    ///
    /// 拒绝无事务执行器或非审批中单据。明细或余额不完整、库存不足、重复过账及写入失败均返回错误；
    /// 由审批运行时整体提交或回滚。
    pub async fn post_stock_adjustment(
        &self,
        context: &ApprovalActionContext,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<StockAdjustmentView> {
        let _ = executor.boundary().filter(|boundary| boundary.is_snapshot()).ok_or_else(
            crate::errors::messages::inventory_adjustment::inventory_approval_transaction_missing,
        )?;
        post_stock_adjustment_write(&self.db, context, actor, executor).await.map(Into::into)
    }
}

// 在审批运行时持有的事务内过账库存调整单。
//
// `context` 为审批运行时冻结的最终通过上下文；`executor` 为审批运行时持有的事务执行器。返回事务内已推进到过账状态的调整单。
//
// 运行上下文不匹配、调整单或明细不存在、方向或库存不变量失败、任一写入失败时返回错误。
async fn post_stock_adjustment_write(
    db: &Database,
    context: &ApprovalActionContext,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<StockAdjustment> {
    let adjustment_id = StockAdjustmentId::new(context.business_object_id());
    let mut adjustment = db
        .inventory()
        .stock_adjustment(adjustment_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::inventory_adjustment::reconcile_stock_adjustment_start_receipt_inventory_not_found)?;
    validate_post_runtime_context(db, context, actor, &adjustment, executor).await?;
    adjustment.ensure_approval_postable().map_err(|error| Error::ConflictError(error.to_string()))?;

    let lines = db
        .inventory()
        .adjustment_lines_by_adjustment_ids(std::slice::from_ref(&adjustment_id), executor)
        .await?;
    erp_inventory::apply_posted_adjustment(db, &mut adjustment, &lines, actor, executor).await?;

    let audit =
        actor.clone().resource_log("stock_adjustment.post", "stock_adjustment", adjustment_id.to_string())?;
    persist_log(db, &audit, executor).await?;
    Ok(adjustment)
}

// 逐项验证最终通过动作仍对应当前运行实例、执行、任务和冻结主题版本。任一运行身份缺失、漂移，或当前处理人与开放任务责任不一致时返回冲突，禁止写入任何库存事实。
async fn validate_post_runtime_context(
    db: &Database,
    context: &ApprovalActionContext,
    actor: &AuditActor,
    adjustment: &StockAdjustment,
    executor: &mut dyn Executor,
) -> Result<()> {
    if context.business_object_type() != DocumentType::StockAdjustment.as_str()
        || context.actor_id() != actor.id()
    {
        return Err(crate::errors::messages::inventory_adjustment::validate_post_runtime_context_inventory_context_mismatch());
    }
    let subject_version = context
        .subject_version()
        .parse::<u32>()
        .map_err(|_| crate::errors::messages::inventory_adjustment::inventory_approval_invalid())?;
    if subject_version != adjustment.approval_subject_version {
        return Err(crate::errors::messages::inventory_adjustment::inventory_approval_revision_changed());
    }

    let execution_id = context
        .approval_node_execution_id()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(crate::errors::messages::inventory_adjustment::validate_post_runtime_context_inventory_approval_missing)?;
    let work_item_id = context
        .work_item_id()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(crate::errors::messages::inventory_adjustment::inventory_approval_task_missing)?;

    let snapshot =
        load_post_runtime_snapshot(db, context, actor, adjustment, subject_version, execution_id, executor)
            .await?;

    let task = db
        .work_items()
        .find_document_approval_by_id(work_item_id, executor)
        .await?
        .ok_or_else(crate::errors::messages::inventory_adjustment::inventory_approval_task_not_found)?;
    let adapter = stock_adjustment_adapter()?;
    if task.work_item_type != WorkItemType::DocumentApproval
        || task.status != WorkItemStatus::Open
        || task.assignment_source != AssignmentSource::ApprovalRuntime
        || task.approval_node_execution_id.as_ref().map(ToString::to_string).as_deref() != Some(execution_id)
        || task.business_object_type != DocumentType::StockAdjustment.as_str()
        || task.business_object_id != adjustment.base.id
        || task.subject_version != context.subject_version()
        || task.owner_user_id.as_deref() != Some(actor.id())
        || task.owner_role != adapter.owner_role
        || task.owner_organization_id != snapshot.payload.responsible_org_id
    {
        return Err(crate::errors::messages::inventory_adjustment::inventory_approval_task_changed());
    }
    Ok(())
}

// 依次读取运行实例、冻结绑定、快照和当前执行，沿用审批决定事务快照。
async fn load_post_runtime_snapshot(
    db: &Database,
    context: &ApprovalActionContext,
    actor: &AuditActor,
    adjustment: &StockAdjustment,
    subject_version: u32,
    execution_id: &str,
    executor: &mut dyn Executor,
) -> Result<ApprovalSubjectSnapshot> {
    let instance_id = ApprovalProcessInstanceId::new(context.approval_process_instance_id());
    let instance =
        db.bpm_workflow().find_instance_by_id(&instance_id, executor).await?.ok_or_else(
            crate::errors::messages::inventory_adjustment::inventory_approval_instance_not_found,
        )?;
    let binding = load_approval_binding(db, &adjustment.base.id, executor).await?;
    let binding = require_frozen_binding(binding.as_ref())?;

    let snapshot = db
        .approval_subject_snapshots()
        .find_by_process_instance_id(&instance.base.id, executor)
        .await?
        .ok_or_else(
            crate::errors::messages::inventory_adjustment::load_start_receipt_facts_inventory_not_found,
        )?;
    snapshot
        .ensure_matches_runtime_subject(
            DocumentType::StockAdjustment,
            adjustment.base.id.as_str(),
            subject_version,
        )
        .map_err(|_| {
            crate::errors::messages::inventory_adjustment::load_post_runtime_snapshot_inventory_changed()
        })?;

    let current_execution = instance.current_node_execution_id.as_ref().map(ToString::to_string);
    if instance.status != ApprovalProcessInstanceStatus::Running
        || instance.process_kind != process_kind_of(DocumentType::StockAdjustment)
        || instance.process_definition_id != binding.approval_process_definition_id
        || instance.definition_version != binding.approval_definition_version
        || instance.subject.subject_kind() != DocumentType::StockAdjustment.as_str()
        || instance.subject.subject_id() != adjustment.base.id
        || instance.subject_version != subject_version
        || current_execution.as_deref() != Some(execution_id)
    {
        return Err(crate::errors::messages::inventory_adjustment::inventory_approval_instance_changed());
    }

    let execution = db
        .bpm_workflow()
        .find_execution_by_id(&ApprovalNodeExecutionId::new(execution_id), executor)
        .await?
        .ok_or_else(crate::errors::messages::inventory_adjustment::inventory_approval_not_found)?;
    if execution.process_instance_id != instance_id
        || execution.status != ApprovalNodeExecutionStatus::Active
        || execution.round_no != instance.current_round_no
        || execution.blocker_code.is_some()
        || !execution.has_participant(actor.id())
    {
        return Err(crate::errors::messages::inventory_adjustment::inventory_approval_context_changed());
    }
    Ok(snapshot)
}
