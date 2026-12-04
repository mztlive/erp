//! 库存调整详情的审批运行摘要与 actor-aware 普通撤回令牌。

use application_core::AuditActor;
use bpm::ids::{ApprovalNodeExecutionId, ApprovalProcessInstanceId};
use bpm::model::types::{ApprovalBlockerCode, ApprovalNodeExecutionStatus, ApprovalProcessInstanceStatus};
use bpm::model::{ApprovalNodeExecution, ApprovalProcessInstance};
use erp_inventory::{
    CancelStockAdjustmentApprovalTokenView, DocumentApprovalHistoryItemView, DocumentApprovalHistoryPageView,
    DocumentApprovalInstanceView, DocumentApprovalNodeView, DocumentApprovalView, StockAdjustment,
    StockAdjustmentState, SubmitStockAdjustmentApprovalTokenView,
};
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use erp_workflow::entity::work_item::WorkItem;
use erp_workflow::repository::prelude::*;
use erp_workflow::service::approval::document_runtime::{invalid_approval_steps, read_subject_ref};
use erp_workflow::service::approval::execution::authorization::requires_blocked_cancel;
use erp_workflow::service::approval::execution::{
    RuntimeHistoryItem, history_item_from_execution, history_page_from,
};
use erp_workflow::service::approval::process_kind::process_kind_of;
use erp_workflow::service::approval::stock_adjustment::{
    ensure_cancel_instance_binding, ensure_cancel_instance_subject,
    ensure_stock_adjustment_open_task_identity, require_cancel_snapshot,
};
use erp_workflow::{ApprovalIntegrationExt, BpmExt, WorkItemExt};
use persistence_core::Executor;

use super::InventoryAdjustmentReadService;
use super::projection::{RECENT_HISTORY_LIMIT, document_approval_view_with_history};
use crate::Result;

// 查看库存调整单当前审批时，沿已授权单据的原执行器装配流程定义、实例及历史，并按当前操作者计算可用令牌。
//
// 调用参数：
// * `service` - 库存调整流程服务。
// * `adjustment` - 已加载的调整单。
// * `binding` - 冻结的定义绑定；可为空。
//
// 返回只读审批视图。主题上没有实例时实例与历史为空，仍可能带提交令牌。
//
// 主体引用非法、提交令牌授权读取失败、主题版本溢出，或运行事实读取失败时返回对应错误。
pub(super) async fn load_document_approval(
    service: &InventoryAdjustmentReadService,
    adjustment: &StockAdjustment,
    binding: Option<&ApprovalDefinitionBinding>,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<DocumentApprovalView> {
    let submit_command = submit_token(service, adjustment, binding, actor, executor).await?;
    let subject = read_subject_ref(DocumentType::StockAdjustment, &adjustment.base.id)?;

    let mut view = match service.db.bpm_workflow().find_latest_by_subject(&subject, executor).await? {
        None => document_approval_view_with_history(
            binding,
            None,
            Vec::new(),
            empty_history_page(),
            adjustment.status,
            submit_command,
            None,
        ),
        Some(instance) => {
            project_runtime(
                service,
                adjustment,
                binding,
                instance,
                submit_command,
                ApprovalRead { actor, executor },
            )
            .await?
        },
    };

    enrich_bound_definition(service, binding, &mut view, executor).await?;
    Ok(view)
}

async fn enrich_bound_definition(
    service: &InventoryAdjustmentReadService,
    binding: Option<&ApprovalDefinitionBinding>,
    view: &mut DocumentApprovalView,
    executor: &mut dyn Executor,
) -> Result<()> {
    if let (Some(binding), Some(definition)) = (binding, view.definition.as_mut()) {
        let graph = service
            .db
            .bpm_workflow()
            .load_definition_graph(&binding.approval_process_definition_id, executor)
            .await?
            .filter(|graph| graph.definition.definition_version == binding.approval_definition_version)
            .ok_or_else(crate::errors::stock_adjustment_approval_definition_missing)?;
        definition.name = graph.definition.name.clone();
        definition.nodes = graph
            .ordered_nodes()
            .map_err(invalid_approval_steps)?
            .iter()
            .map(|node| DocumentApprovalNodeView {
                key: node.node_key.clone(),
                name: node.node_name.clone(),
                assignee_source: node.assignee_rule.clone(),
                assignee_name: Some(if node.assignee_rule.is_some() {
                    node.assignee_label_snapshot.clone()
                } else {
                    node.participants().into_iter().map(|p| p.name).collect::<Vec<_>>().join("、")
                }),
            })
            .collect();
    }
    Ok(())
}

// 投影库存调整签署结果时按收据 `result_ref` 精确读取审批实例，核对冻结主题版本和定义绑定；不回退到最新实例。
//
// 本入口不生成新的提交令牌。旧实例已取消、单据已回到草稿或重新提交时，
// 响应仍只能展示原命令实例，不能回落到主题上的最新实例或泄露新命令动作。
//
// 调用参数：
// * `service` - 库存调整流程服务。
// * `adjustment` - 已加载的调整单。
// * `binding` - 冻结的定义绑定。
// * `instance_id` - 收据引用的审批实例 ID。
// * `expected_subject_version` - 原命令冻结的主题版本。
//
// 返回该实例的只读审批视图，且不带提交令牌。
//
// 实例不存在、实例身份与单据或版本不一致、绑定缺失或不匹配，或运行事实读取失败时返回冲突或下层错误。
pub(super) async fn load_document_approval_for_instance(
    service: &InventoryAdjustmentReadService,
    adjustment: &StockAdjustment,
    binding: Option<&ApprovalDefinitionBinding>,
    instance_id: &str,
    expected_subject_version: u32,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<DocumentApprovalView> {
    let instance = service
        .db
        .bpm_workflow()
        .find_instance_by_id(&ApprovalProcessInstanceId::new(instance_id), executor)
        .await?
        .ok_or_else(crate::errors::stock_adjustment_signature_approval_missing)?;
    ensure_result_instance(&instance, &adjustment.base.id, instance_id, expected_subject_version)?;
    ensure_cancel_instance_binding(&instance, require_frozen_binding(binding)?)?;
    project_runtime(service, adjustment, binding, instance, None, ApprovalRead { actor, executor }).await
}

fn ensure_result_instance(
    instance: &ApprovalProcessInstance,
    adjustment_id: &str,
    instance_id: &str,
    expected_subject_version: u32,
) -> Result<()> {
    if instance.base.id != instance_id
        || instance.process_kind != process_kind_of(DocumentType::StockAdjustment)
        || instance.subject.subject_kind() != DocumentType::StockAdjustment.as_str()
        || instance.subject.subject_id() != adjustment_id
        || instance.subject_version != expected_subject_version
    {
        return Err(crate::errors::stock_adjustment_signature_result_mismatch());
    }
    Ok(())
}

struct ApprovalRead<'a> {
    actor: &'a AuditActor,
    executor: &'a mut dyn Executor,
}

async fn project_runtime(
    service: &InventoryAdjustmentReadService,
    adjustment: &StockAdjustment,
    binding: Option<&ApprovalDefinitionBinding>,
    instance: ApprovalProcessInstance,
    submit_command: Option<SubmitStockAdjustmentApprovalTokenView>,
    read: ApprovalRead<'_>,
) -> Result<DocumentApprovalView> {
    let ApprovalRead { actor, executor } = read;
    let instance_id = ApprovalProcessInstanceId::new(instance.base.id.clone());
    let current = service.db.bpm_workflow().find_current_execution(&instance_id, executor).await?;
    let open_tasks = load_open_tasks(service, current.as_ref(), executor).await?;

    let rows = service
        .db
        .bpm_workflow()
        .list_execution_history(&instance_id, None, (RECENT_HISTORY_LIMIT as u32).saturating_add(1), executor)
        .await?;
    let history = history_page_from(
        rows.iter().map(history_item_from_execution).collect(),
        RECENT_HISTORY_LIMIT as u32,
    );
    let latest_rejection = service
        .db
        .bpm_workflow()
        .find_latest_rejected_execution(&instance_id, executor)
        .await?
        .and_then(|row| row.decision_reason);

    let cancel_command = cancel_token(
        service,
        adjustment,
        &instance,
        current.as_ref(),
        &open_tasks,
        binding,
        ApprovalRead { actor, executor },
    )
    .await?;
    Ok(document_approval_view_with_history(
        binding,
        Some(instance_view(&instance, current.as_ref(), open_tasks.first(), latest_rejection)),
        history.items.iter().map(history_item_view).collect(),
        DocumentApprovalHistoryPageView { next_cursor: history.next_cursor, has_more: history.has_more },
        adjustment.status,
        submit_command,
        cancel_command,
    ))
}

async fn submit_token(
    service: &InventoryAdjustmentReadService,
    adjustment: &StockAdjustment,
    binding: Option<&ApprovalDefinitionBinding>,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<Option<SubmitStockAdjustmentApprovalTokenView>> {
    if !matches!(adjustment.status, StockAdjustmentState::Draft | StockAdjustmentState::Rejected)
        || binding.is_none()
    {
        return Ok(None);
    }
    if !eligible(
        erp_inventory::authorization::require_submit(
            &service.authorization,
            actor,
            &adjustment.base.id,
            executor,
        )
        .await
        .map_err(Into::into),
    )? {
        return Ok(None);
    }

    let expected_subject_version = adjustment
        .approval_subject_version
        .checked_add(1)
        .ok_or_else(crate::errors::stock_adjustment_resubmit_blocked)?;
    Ok(Some(SubmitStockAdjustmentApprovalTokenView {
        expected_version: adjustment.base.version.to_string(),
        expected_subject_version: expected_subject_version.to_string(),
    }))
}

async fn load_open_tasks(
    service: &InventoryAdjustmentReadService,
    current: Option<&ApprovalNodeExecution>,
    executor: &mut dyn Executor,
) -> Result<Vec<WorkItem>> {
    let Some(current) = current else {
        return Ok(Vec::new());
    };
    Ok(service
        .db
        .work_items()
        .open_approval_tasks_for_execution(&ApprovalNodeExecutionId::new(current.base.id.clone()), executor)
        .await?)
}

async fn cancel_token(
    service: &InventoryAdjustmentReadService,
    adjustment: &StockAdjustment,
    instance: &ApprovalProcessInstance,
    current: Option<&ApprovalNodeExecution>,
    open_tasks: &[WorkItem],
    binding: Option<&ApprovalDefinitionBinding>,
    read: ApprovalRead<'_>,
) -> Result<Option<CancelStockAdjustmentApprovalTokenView>> {
    let ApprovalRead { actor, executor } = read;
    if adjustment.status != StockAdjustmentState::InApproval
        || adjustment.approval_subject_version != instance.subject_version
    {
        return Ok(None);
    }

    ensure_cancel_instance_subject(instance, &adjustment.base.id, adjustment.approval_subject_version)?;
    ensure_cancel_instance_binding(instance, require_frozen_binding(binding)?)?;

    let organization_id = cancel_snapshot_org(service, adjustment, instance, executor).await?;
    let Some(current) = current else {
        return Ok(None);
    };
    let Some(expected_task_version) = cancel_task_version(instance, current, open_tasks, &organization_id)?
    else {
        return Ok(None);
    };

    if !eligible(
        require_cancel_snapshot(&service.authorization, &service.db, instance, actor, executor)
            .await
            .map_err(Into::into),
    )? {
        return Ok(None);
    }
    Ok(Some(CancelStockAdjustmentApprovalTokenView {
        expected_version: adjustment.base.version.to_string(),
        approval_process_instance_id: instance.base.id.clone(),
        expected_subject_version: instance.subject_version.to_string(),
        expected_instance_version: instance.base.version.to_string(),
        expected_execution_version: current.base.version.to_string(),
        expected_task_version,
    }))
}

fn cancel_task_version(
    instance: &ApprovalProcessInstance,
    current: &ApprovalNodeExecution,
    open_tasks: &[WorkItem],
    organization_id: &str,
) -> Result<Option<Option<String>>> {
    if current.process_instance_id.as_ref() != instance.base.id
        || current.round_no != instance.current_round_no
        || instance.current_node_execution_id.as_ref().map(AsRef::as_ref) != Some(current.base.id.as_str())
    {
        return Err(crate::errors::stock_adjustment_task_progress_mismatch());
    }
    let version = match instance.status {
        ApprovalProcessInstanceStatus::Running
            if current.status == ApprovalNodeExecutionStatus::Active
                && !open_tasks.is_empty()
                && open_tasks.len() <= 1 + current.additional_assignees.len() =>
        {
            ensure_stock_adjustment_open_task_identity(&open_tasks[0], instance, current, organization_id)?;
            Some(open_tasks[0].base.version.to_string())
        },
        ApprovalProcessInstanceStatus::Blocked
            if current.status == ApprovalNodeExecutionStatus::Blocked
                && open_tasks.is_empty()
                && same_personnel_blocker(instance.blocker_code, current.blocker_code) =>
        {
            None
        },
        _ => return Ok(None),
    };
    Ok(Some(version))
}

async fn cancel_snapshot_org(
    service: &InventoryAdjustmentReadService,
    adjustment: &StockAdjustment,
    instance: &ApprovalProcessInstance,
    executor: &mut dyn Executor,
) -> Result<String> {
    let snapshot = service
        .db
        .approval_subject_snapshots()
        .find_by_process_instance_id(&instance.base.id, executor)
        .await?
        .ok_or_else(crate::errors::stock_adjustment_submission_snapshot_missing)?;
    snapshot
        .ensure_matches_runtime_subject(
            DocumentType::StockAdjustment,
            &adjustment.base.id,
            instance.subject_version,
        )
        .map_err(|_| crate::errors::stock_adjustment_approval_snapshot_mismatch())?;
    Ok(snapshot.payload.responsible_org_id)
}

// 处理库存调整审批时，BLOCKED 普通撤回令牌只接受实例与执行两端完全一致的人员失效 blocker。
fn same_personnel_blocker(
    instance: Option<ApprovalBlockerCode>,
    execution: Option<ApprovalBlockerCode>,
) -> bool {
    instance
        .zip(execution)
        .is_some_and(|(instance, execution)| instance == execution && !requires_blocked_cancel(instance))
}

fn instance_view(
    instance: &ApprovalProcessInstance,
    current: Option<&ApprovalNodeExecution>,
    current_task: Option<&WorkItem>,
    latest_rejection: Option<String>,
) -> DocumentApprovalInstanceView {
    DocumentApprovalInstanceView {
        id: instance.base.id.clone(),
        status: instance.status.as_str().to_string(),
        current_round_no: instance.current_round_no,
        current_node: current.map(|execution| execution.node_key.clone()),
        current_node_name: current.map(|execution| execution.node_name.clone()),
        current_assignee: current.map(|execution| execution.assignee_participant_id.as_str().to_string()),
        current_assignee_name: current.map(|execution| execution.assignee_name_snapshot.clone()),
        latest_rejection,
        subject_version: instance.subject_version.to_string(),
        instance_version: instance.base.version.to_string(),
        current_execution_id: current.map(|execution| execution.base.id.clone()),
        current_execution_version: current.map(|execution| execution.base.version.to_string()),
        current_task_id: current_task.map(|task| task.base.id.clone()),
        current_task_version: current_task.map(|task| task.base.version.to_string()),
    }
}

fn history_item_view(item: &RuntimeHistoryItem) -> DocumentApprovalHistoryItemView {
    DocumentApprovalHistoryItemView {
        execution_id: item.execution_id.clone(),
        round_no: item.round_no,
        node_key: item.node_key.clone(),
        result: item.result.clone(),
    }
}

fn empty_history_page() -> DocumentApprovalHistoryPageView {
    DocumentApprovalHistoryPageView { next_cursor: None, has_more: false }
}

fn require_frozen_binding(binding: Option<&ApprovalDefinitionBinding>) -> Result<&ApprovalDefinitionBinding> {
    binding.ok_or_else(crate::errors::stock_adjustment_approval_binding_missing)
}

fn eligible<T>(result: Result<T>) -> Result<bool> {
    match result {
        Ok(_) => Ok(true),
        Err(crate::Error::Forbidden(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use bpm::model::types::ApprovalBlockerCode;

    use super::same_personnel_blocker;

    #[test]
    fn only_a_permission_denial_hides_an_action() {
        assert!(super::eligible(Ok(())).unwrap());
        assert!(!super::eligible::<()>(Err(crate::Error::Forbidden("无操作资格".into()))).unwrap());
        assert!(matches!(
            super::eligible::<()>(Err(crate::Error::ConflictError("冻结快照不一致".into()))),
            Err(crate::Error::ConflictError(_))
        ));
        for code in erp_workflow::ErrorCode::ALL {
            assert!(
                matches!(super::eligible::<()>(Err(crate::Error::Coded(code))), Err(crate::Error::Coded(actual)) if actual == code)
            );
        }
    }

    // 验证库存调整审批：BLOCKED 令牌必须要求实例与执行 blocker 同时存在、相等且属于人员失效。
    #[test]
    fn blocked_cancel_token_requires_matching_personnel_blocker() {
        let personnel = ApprovalBlockerCode::ApproverAccountInactive;
        assert!(same_personnel_blocker(Some(personnel), Some(personnel)));
        assert!(!same_personnel_blocker(Some(personnel), None));
        assert!(!same_personnel_blocker(None, Some(personnel)));
        assert!(!same_personnel_blocker(
            Some(personnel),
            Some(ApprovalBlockerCode::ApproverEmploymentInvalid)
        ));
        assert!(!same_personnel_blocker(
            Some(ApprovalBlockerCode::OpenTaskConflict),
            Some(ApprovalBlockerCode::OpenTaskConflict)
        ));
    }
    #[test]
    fn signed_result_requires_exact_instance_subject_and_version() {
        use bpm::ids::{ApprovalProcessDefinitionId, ApprovalProcessInstanceId};
        use bpm::model::{NewProcessInstance, ParticipantId, ProcessKind, SubjectRef, Timestamp};

        use super::ensure_result_instance;
        use crate::Error;

        let instance = bpm::model::ApprovalProcessInstance::start_running(NewProcessInstance {
            id: ApprovalProcessInstanceId::new("original-instance"),
            process_definition_id: ApprovalProcessDefinitionId::new("definition"),
            definition_version: 1,
            process_kind: ProcessKind::StockAdjustment,
            subject: SubjectRef::new("stock_adjustment", "adjustment").unwrap(),
            subject_version: 2,
            started_by: ParticipantId::new("submitter").unwrap(),
            at: Timestamp::from_unix_secs(1).unwrap(),
        })
        .unwrap();

        assert!(ensure_result_instance(&instance, "adjustment", "original-instance", 2).is_ok());
        for (adjustment, id, version) in [
            ("other-adjustment", "original-instance", 2),
            ("adjustment", "new-instance", 2),
            ("adjustment", "original-instance", 3),
        ] {
            assert!(
                matches!(ensure_result_instance(&instance, adjustment, id, version), Err(Error::ConflictError(message)) if message == "库存调整签署结果与本次审批记录不一致，请先核对审批进度，勿重复签署")
            );
        }
    }
}
