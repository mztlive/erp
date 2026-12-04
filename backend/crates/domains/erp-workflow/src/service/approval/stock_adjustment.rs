//! 库存调整单共用的审批注册、冻结身份和撤回资格。
use application_core::AuditActor;
use bpm::model::types::ApprovalProcessInstanceStatus;
use bpm::model::{ApprovalNodeExecution, ApprovalProcessInstance};
use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::inventory;
use mongodb::Database;
use persistence_core::Executor;

use super::business_adapter::{
    AdapterReadScope, ApprovalAdapterSpec, adapter_spec_of, ensure_adapter_spec_complete,
};
use super::policy::{
    ApprovalDomainAction, ApprovalSubjectSnapshotField, ApprovalSubjectVersionSource, OwnerOrganizationSource,
};
use super::process_kind::process_kind_of;
use crate::entity::approval_integration::ApprovalSubjectSnapshot;
use crate::entity::document_registry::DocumentType;
use crate::entity::document_registry::business_document::ApprovalDefinitionBinding;
use crate::entity::work_item::{AssignmentSource, WorkItem, WorkItemType};
use crate::repository::prelude::*;
use crate::{ApprovalIntegrationExt, Error, Result};

pub fn stock_adjustment_spec() -> Result<ApprovalAdapterSpec> {
    let spec = adapter_spec_of(DocumentType::StockAdjustment)?;
    ensure_adapter_spec_complete(&spec)?;
    if spec.document_type != DocumentType::StockAdjustment
        || spec.process_kind != process_kind_of(DocumentType::StockAdjustment)
        || spec.subject_version_source != ApprovalSubjectVersionSource::EntityApprovalSubjectVersion
        || spec.on_approval_start != ApprovalDomainAction::StockAdjustmentSubmit
        || spec.on_final_approve != ApprovalDomainAction::StockAdjustmentPost
        || spec.cancel_action != ApprovalDomainAction::StockAdjustmentCancelApproval
        || spec.owner_role.as_str() != "stock_adjustment_approver"
        || spec.owner_organization_source != OwnerOrganizationSource::SubjectSnapshotResponsibleOrgId
        || spec.read_scope != AdapterReadScope::DocumentOrganizationAndCreator
        || !spec.subject_snapshot_fields.contains(&ApprovalSubjectSnapshotField::TotalQuantity)
    {
        return Err(crate::error::messages::stock_adjustment::inventory_approval_failed());
    }

    Ok(spec)
}

// 校验实例确实属于路径中的库存调整单和命令冻结版本。
//
// `instance` 为已加载的审批实例；`adjustment_id` 为路径中的库存调整单主键；`expected_subject_version` 为命令冻结的主题版本。
//
// 流程种类、主体和主题版本一致时无返回值。任一身份不一致时返回 `ConflictError`。
pub fn ensure_cancel_instance_subject(
    instance: &ApprovalProcessInstance,
    adjustment_id: &str,
    expected_subject_version: u32,
) -> Result<()> {
    if instance.process_kind != process_kind_of(DocumentType::StockAdjustment)
        || instance.subject.subject_kind() != DocumentType::StockAdjustment.as_str()
        || instance.subject.subject_id() != adjustment_id
        || instance.subject_version != expected_subject_version
    {
        return Err(crate::error::messages::stock_adjustment::approval_record_withdraw_conflict());
    }
    Ok(())
}

// 校验实例流程种类与单据创建时冻结的定义绑定。
//
// `instance` 为已加载的审批实例；`binding` 为单据创建时冻结的定义绑定。流程种类、定义标识和定义版本一致时无返回值。
//
// 任一绑定不一致时返回 `ConflictError`。
pub fn ensure_cancel_instance_binding(
    instance: &ApprovalProcessInstance,
    binding: &ApprovalDefinitionBinding,
) -> Result<()> {
    if instance.process_kind != process_kind_of(DocumentType::StockAdjustment)
        || instance.process_definition_id != binding.approval_process_definition_id
        || instance.definition_version != binding.approval_definition_version
    {
        return Err(crate::error::messages::stock_adjustment::ensure_cancel_instance_binding_inventory_approval_conflict());
    }
    Ok(())
}

// 校验开放审批任务、当前执行、实例和冻结责任快照构成同一责任链。
//
// `task` 为开放审批任务；`instance` 为运行中的审批实例；`current` 为当前节点执行；`responsible_org_id` 为冻结快照中的责任组织。
//
// 任务类型、状态、执行、对象、责任人和组织全部一致时无返回值。适配器登记不完整时返回对应错误；任一身份不一致时返回 `ConflictError`。
pub fn ensure_stock_adjustment_open_task_identity(
    task: &WorkItem,
    instance: &ApprovalProcessInstance,
    current: &ApprovalNodeExecution,
    responsible_org_id: &str,
) -> Result<()> {
    let adapter = stock_adjustment_spec()?;
    if instance.status != ApprovalProcessInstanceStatus::Running
        || instance.current_node_execution_id.as_ref().map(AsRef::as_ref) != Some(current.base.id.as_str())
        || current.status != bpm::model::types::ApprovalNodeExecutionStatus::Active
        || current.process_instance_id.as_ref() != instance.base.id
        || current.round_no != instance.current_round_no
        || task.work_item_type != WorkItemType::DocumentApproval
        || task.status != crate::entity::work_item::WorkItemStatus::Open
        || task.assignment_source != AssignmentSource::ApprovalRuntime
        || task.approval_node_execution_id.as_ref().map(AsRef::as_ref) != Some(current.base.id.as_str())
        || task.business_object_type != DocumentType::StockAdjustment.as_str()
        || task.business_object_id != instance.subject.subject_id()
        || task.subject_version != instance.subject_version.to_string()
        || !task.owner_user_id.as_deref().is_some_and(|id| current.has_participant(id))
        || task.owner_role != adapter.owner_role.as_str()
        || task.owner_organization_id != responsible_org_id
    {
        return Err(crate::error::messages::stock_adjustment::inventory_work_item_conflict());
    }
    Ok(())
}

// 在原授权步骤的快照读取位置，验证冻结业务对象仍对应同一运行实例。
pub async fn cancel_authorization_snapshot(
    db: &Database,
    instance: &ApprovalProcessInstance,
    executor: &mut dyn Executor,
) -> Result<ApprovalSubjectSnapshot> {
    let snapshot = db
        .approval_subject_snapshots()
        .find_by_process_instance_id(&instance.base.id, executor)
        .await?
        .ok_or_else(crate::error::messages::stock_adjustment::approval_submission_not_found)?;
    snapshot
        .ensure_matches_runtime_subject(
            DocumentType::StockAdjustment,
            instance.subject.subject_id(),
            instance.subject_version,
        )
        .map_err(|_| crate::error::messages::stock_adjustment::approval_record_conflict())?;
    Ok(snapshot)
}

/// 撤回资格沿用原执行器，返回通过授权的冻结责任快照。
pub async fn require_cancel_snapshot(
    identity_service: &AuthorizationService,
    db: &Database,
    instance: &ApprovalProcessInstance,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<ApprovalSubjectSnapshot> {
    let snapshot = cancel_authorization_snapshot(db, instance, executor).await?;
    identity_service
        .require(
            actor,
            &inventory::STOCK_ADJUSTMENT_CANCEL_APPROVAL,
            AccessTarget::record(snapshot.approval_process_instance_id.as_ref())?,
            executor,
        )
        .await?;
    Ok(snapshot)
}

/// 读取库存调整的冻结审批绑定，单据缺失沿用库存详情的错误。
pub async fn load_approval_binding(
    db: &Database,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<ApprovalDefinitionBinding>> {
    crate::service::document_registry::find_approval_binding(db, id, executor).await.map_err(
        |err| match err {
            Error::NotFound(_) => {
                crate::error::messages::stock_adjustment::stock_adjustment_approval_route_not_found()
            },
            err => err,
        },
    )
}
