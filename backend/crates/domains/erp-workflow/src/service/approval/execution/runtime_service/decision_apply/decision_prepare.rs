//! 决定 Fresh 路径的加载、资格重验与写入计划。

use std::future::Future;

use application_core::AuditActor;
use bpm::engine::{CommitRequired, DefinitionGraph, Eligibility};
use bpm::ids::{ApprovalCommandReceiptId, ApprovalNodeExecutionId, ApprovalProcessInstanceId};
use bpm::model::types::ApprovalDecision;
use bpm::model::{
    ApprovalInstanceAssignee, ApprovalNodeDefinition, ApprovalNodeExecution, ApprovalProcessInstance,
    ParticipantId, Timestamp,
};
use erp_core::common::time::Instant;
use erp_identity::{AuthorizationService, SharedRbacService};
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use super::super::super::apply_plan::PlannedWrites;
use super::super::super::decision::prepare_decision;
use super::super::super::{DecisionExecutionInput, ExecutionCommandInput, PreparedExecution};
use super::super::hidden_not_found;
use super::super::notifications::runtime_admin_notification_recipients;
use super::super::query::list_projection_from_writes;
use super::super::read_auth::{
    RevalidateDecisionApproverInput, RuntimeReadSubject, open_tasks_match,
    process_required_separation_policy, revalidate_decision_approver, task_proves_current_responsibility,
};
use super::{DecisionServices, RuntimeDecisionCommand, map_approval_task_error, map_runtime_graph_error};
use crate::entity::approval_integration::ApprovalSubjectSnapshot;
use crate::entity::document_registry::DocumentType;
use crate::entity::work_item::WorkItem;
use crate::error::{Error, ErrorCode, Result};
use crate::ports::PreparedWorkflowAudit;
use crate::repository::bpm::ApprovalInstanceListProjection;
use crate::repository::prelude::*;
use crate::repository::{ApprovalIntegrationExt, BpmExt, WorkItemExt};
use crate::service::approval::business_adapter::{ApprovalAdapterSpec, adapter_spec_of};
use crate::service::approval::process_kind::process_kind_of;
use crate::service::approval::{ApprovalActionContext, DecisionActionParams};

/// 已通过当前任务授权的执行记录及乐观锁版本。
struct OpenDecisionExecution {
    item: WorkItem,
    execution_id: ApprovalNodeExecutionId,
    execution: ApprovalNodeExecution,
    expected_execution_version: u64,
}

/// 与执行记录和冻结业务快照一致的审批主体。
struct OpenDecisionSubject {
    instance_id: ApprovalProcessInstanceId,
    instance: ApprovalProcessInstance,
    expected_instance_version: u64,
    document_type: DocumentType,
    snapshot: ApprovalSubjectSnapshot,
    spec: ApprovalAdapterSpec,
}

pub(super) struct OpenDecisionRuntime {
    pub(super) item: WorkItem,
    pub(super) execution: ApprovalNodeExecution,
    pub(super) execution_id: ApprovalNodeExecutionId,
    pub(super) instance: ApprovalProcessInstance,
    pub(super) instance_id: ApprovalProcessInstanceId,
    pub(super) expected_instance_version: u64,
    pub(super) expected_execution_version: u64,
    pub(super) snapshot: ApprovalSubjectSnapshot,
    pub(super) document_type: DocumentType,
    pub(super) spec: ApprovalAdapterSpec,
    pub(super) open_tasks: Vec<WorkItem>,
    pub(super) instance_assignee: ApprovalInstanceAssignee,
}

pub(super) struct PreparedOpenDecision {
    pub(super) writes: PlannedWrites,
    pub(super) should_finalize: bool,
    pub(super) action_context: ApprovalActionContext,
    pub(super) new_task_ids: Vec<String>,
    pub(super) list_projection: ApprovalInstanceListProjection,
    pub(super) audit: PreparedWorkflowAudit,
    pub(super) now: Instant,
    pub(super) actor_id: String,
    pub(super) owner_role: String,
    pub(super) owner_organization_id: String,
    pub(super) subject_version: String,
    pub(super) business_object_id: String,
    pub(super) document_type_label: String,
    pub(super) runtime_admin_ids: Vec<String>,
}

// 加载仍开放的决定运行时：任务、执行、实例、快照与节点审批人。
// 返回已通过当前任务责任链的开放运行时。
//
// 任务或执行缺失、任务前置失败、主体不一致、责任冲突、开放任务不含当前任务或缺少节点审批人时返回错误；仓储失败时返回对应错误。
//
// `actor`：当前决定人。
pub(super) async fn load_open_decision_runtime(
    db: &Database,
    actor: &AuditActor,
    command: &RuntimeDecisionCommand,
    executor: &mut dyn Executor,
) -> Result<OpenDecisionRuntime> {
    let execution = load_open_decision_execution(db, actor, command, executor).await?;
    load_open_decision_subject(db, actor, command, execution, executor).await
}

// 新决定准备时先由任务校验当前决定人，再取其精确开放执行；缺任务、当前人不符或无执行时不继续。
async fn load_open_decision_execution(
    db: &Database,
    actor: &AuditActor,
    command: &RuntimeDecisionCommand,
    executor: &mut dyn Executor,
) -> Result<OpenDecisionExecution> {
    let item = db
        .work_items()
        .find_document_approval_by_id(&command.work_item_id, executor)
        .await?
        .ok_or_else(hidden_not_found)?;
    let execution_id = item
        .approval_execution_for_decision(actor.id(), command.expected_task_version)
        .map_err(map_approval_task_error)?
        .clone();
    let execution = db
        .bpm_workflow()
        .find_execution_by_id(&execution_id, executor)
        .await?
        .ok_or_else(hidden_not_found)?;
    let expected_execution_version = execution.base.version;
    Ok(OpenDecisionExecution { item, execution_id, execution, expected_execution_version })
}

// 补齐已验任务执行对应的实例、提交快照、全部开放责任及节点绑定，供决定资格重验使用。
async fn load_open_decision_subject(
    db: &Database,
    actor: &AuditActor,
    command: &RuntimeDecisionCommand,
    loaded: OpenDecisionExecution,
    executor: &mut dyn Executor,
) -> Result<OpenDecisionRuntime> {
    let subject = load_open_decision_instance(db, &loaded.execution, executor).await?;
    let (open_tasks, instance_assignee) =
        load_open_decision_tasks(db, actor, command, &loaded, &subject, executor).await?;
    Ok(OpenDecisionRuntime {
        item: loaded.item,
        execution: loaded.execution,
        execution_id: loaded.execution_id,
        expected_execution_version: loaded.expected_execution_version,
        instance: subject.instance,
        instance_id: subject.instance_id,
        expected_instance_version: subject.expected_instance_version,
        snapshot: subject.snapshot,
        document_type: subject.document_type,
        spec: subject.spec,
        open_tasks,
        instance_assignee,
    })
}

// 新决定按当前执行加载实例及冻结提交快照；其中任一单据种类或主体身份不一致时拒绝。
async fn load_open_decision_instance(
    db: &Database,
    execution: &ApprovalNodeExecution,
    executor: &mut dyn Executor,
) -> Result<OpenDecisionSubject> {
    let instance_id = execution.process_instance_id.clone();
    let instance =
        db.bpm_workflow().find_instance_by_id(&instance_id, executor).await?.ok_or_else(hidden_not_found)?;
    let expected_instance_version = instance.base.version;
    let document_type =
        crate::entity::approval_integration::document_type_from_subject_kind(instance.subject.subject_kind())
            .map_err(|error| Error::ValidationError(error.to_string()))?;
    if instance.process_kind != process_kind_of(document_type) {
        return Err(crate::error::messages::approval::approval_instance_mismatch());
    }

    let snapshot = db
        .approval_subject_snapshots()
        .find_by_process_instance_id(instance_id.as_ref(), executor)
        .await?
        .ok_or_else(hidden_not_found)?;
    snapshot
        .ensure_matches_runtime_subject(
            document_type,
            instance.subject.subject_id(),
            instance.subject_version,
        )
        .map_err(|_| crate::error::messages::approval::approval_record_submission_mismatch())?;
    Ok(OpenDecisionSubject {
        instance_id,
        instance,
        expected_instance_version,
        document_type,
        snapshot,
        spec: adapter_spec_of(document_type)?,
    })
}

// 构造决定输入前证明当前开放责任链完整；查询结果必须含本任务并找到节点审批人，否则拒绝准备决定。
async fn load_open_decision_tasks(
    db: &Database,
    actor: &AuditActor,
    command: &RuntimeDecisionCommand,
    loaded: &OpenDecisionExecution,
    subject: &OpenDecisionSubject,
    executor: &mut dyn Executor,
) -> Result<(Vec<WorkItem>, ApprovalInstanceAssignee)> {
    let read_subject = RuntimeReadSubject {
        instance: subject.instance.clone(),
        current_execution: Some(loaded.execution.clone()),
        snapshot: subject.snapshot.clone(),
        document_type: subject.document_type,
    };
    if !task_proves_current_responsibility(
        &loaded.item,
        &loaded.execution,
        &read_subject,
        actor.id(),
        subject.spec.owner_role.as_str(),
    ) {
        return Err(crate::error::messages::approval::approval_task_assignee_conflict());
    }

    let open_tasks =
        db.work_items().open_approval_tasks_for_execution(&loaded.execution_id, executor).await?;
    if open_tasks.is_empty() || !open_tasks.iter().any(|task| task.base.id == command.work_item_id) {
        return Err(Error::from_approval_code(ErrorCode::ApprovalTaskNotOpen));
    }

    let instance_assignee = db
        .bpm_workflow()
        .find_assignee_for_node(&subject.instance_id, &loaded.execution.node_key, executor)
        .await?
        .ok_or_else(crate::error::messages::approval::load_open_decision_tasks_node_approver_missing)?;
    ensure_decision_binding(&loaded.execution, &instance_assignee, actor.id())?;
    if !loaded.execution.additional_assignees.is_empty() {
        ensure_or_sign_tasks(
            &loaded.execution,
            &open_tasks,
            &read_subject,
            subject.spec.owner_role.as_str(),
        )?;
    }
    Ok((open_tasks, instance_assignee))
}

fn ensure_decision_binding(
    execution: &ApprovalNodeExecution,
    binding: &ApprovalInstanceAssignee,
    actor_id: &str,
) -> Result<()> {
    binding.ensure_unchanged_from_definition().map_err(|error| {
        Error::ConflictError(crate::service::approval::execution::bpm_model_message(&error).into())
    })?;
    if binding.current_assignee_participant_id.as_ref() != Some(&execution.assignee_participant_id)
        || binding.additional_assignees != execution.additional_assignees
        || !binding.has_participant(actor_id)
    {
        return Err(crate::error::messages::approval::approval_task_assignee_conflict());
    }
    Ok(())
}

fn ensure_or_sign_tasks(
    execution: &ApprovalNodeExecution,
    tasks: &[WorkItem],
    subject: &RuntimeReadSubject,
    role: &str,
) -> Result<()> {
    if !open_tasks_match(execution, tasks)
        || tasks.iter().any(|task| {
            !task_proves_current_responsibility(
                task,
                execution,
                subject,
                task.owner_user_id.as_deref().unwrap_or_default(),
                role,
            )
        })
    {
        return Err(crate::error::messages::approval::approval_task_participant_mismatch());
    }
    Ok(())
}

// 重验当前与下一节点资格，并形成尚未写库的决定计划。
// 返回待写入的计划、动作上下文、任务身份和审计。
//
// 定义或目标节点缺失、资格重验失败、执行序号溢出、规划失败，或新命令落入回放分支时返回错误。
//
// `services`：共用数据库、账号目录、统一授权与来源读取端口；`actor`：当前决定人。
// `loaded`：已加载的开放运行时。
pub(super) async fn prepare_open_decision(
    services: &DecisionServices<'_, impl crate::ports::WorkflowAuthorizationPort>,
    actor: &AuditActor,
    command: &RuntimeDecisionCommand,
    loaded: &OpenDecisionRuntime,
    executor: &mut dyn Executor,
) -> Result<PreparedOpenDecision> {
    let DecisionServices { authorization, identity_service, .. } = *services;
    let now = Instant::now();
    let (graph, current_eligibility, next_eligibility) =
        revalidate_decision_eligibilities(services, actor, command, loaded, executor).await?;
    let writes =
        plan_open_decision(actor, command, loaded, graph, current_eligibility, next_eligibility, now)?;
    let runtime_admin_ids =
        blocked_runtime_admin_ids(authorization, identity_service, loaded, &writes, executor).await?;
    let list_projection = list_projection_from_writes(services.db, &writes, now, executor).await?;
    finish_prepared_open_decision(actor, command, loaded, writes, now, runtime_admin_ids, list_projection)
}

// 应用决定计划之前重验当前审批人与下一节点审批人的资格。无法找到定义或目标节点时不继续推进。
async fn revalidate_decision_eligibilities(
    services: &DecisionServices<'_, impl crate::ports::WorkflowAuthorizationPort>,
    actor: &AuditActor,
    command: &RuntimeDecisionCommand,
    loaded: &OpenDecisionRuntime,
    executor: &mut dyn Executor,
) -> Result<(DefinitionGraph, Eligibility, Eligibility)> {
    let DecisionServices { authorization, identity_service, db, rbac } = *services;
    let separation_policy = process_required_separation_policy(loaded.document_type)?;
    let graph = load_frozen_definition_graph(db, loaded, executor).await?;

    let actor_name = loaded
        .execution
        .participants()
        .into_iter()
        .find(|person| person.participant_id.as_str() == actor.id())
        .map(|person| person.name)
        .unwrap_or_default();
    let current_eligibility = revalidate_decision_approver(
        authorization,
        db,
        identity_service,
        rbac,
        RevalidateDecisionApproverInput {
            assignee_id: actor.id(),
            assignee_name: &actor_name,
            authenticated_actor: Some(actor),
            snapshot: &loaded.snapshot,
            spec: &loaded.spec,
            separation_policy,
        },
        executor,
    )
    .await?;
    let current_eligibility = if !loaded.execution.additional_assignees.is_empty()
        && current_eligibility.blocked_code().is_some()
    {
        revalidate_current_or_sign_eligibility(services, actor, loaded, executor).await?
    } else {
        current_eligibility
    };

    let next_eligibility = revalidate_next_decision_eligibility(
        &graph,
        &loaded.execution.node_key,
        command.decision,
        &current_eligibility,
        |node| revalidate_node_eligibility(authorization, db, identity_service, rbac, loaded, node, executor),
    )
    .await?;
    Ok((graph, current_eligibility, next_eligibility))
}

async fn revalidate_next_decision_eligibility<'a, F: Future<Output = Result<Eligibility>>>(
    graph: &'a DefinitionGraph,
    current_node_key: &str,
    decision: ApprovalDecision,
    current_eligibility: &Eligibility,
    revalidate: impl FnOnce(&'a ApprovalNodeDefinition) -> F,
) -> Result<Eligibility> {
    if decision == ApprovalDecision::Reject {
        return Ok(current_eligibility.clone());
    }
    let target = graph.next_effective_node_key(current_node_key).map_err(map_runtime_graph_error)?;
    match target {
        Some(key) => {
            let node =
                graph.node(&key).ok_or_else(crate::error::messages::approval::revalidate_next_decision_eligibility_approval_definition_node_missing)?;
            revalidate(node).await
        },
        None => Ok(current_eligibility.clone()),
    }
}

async fn revalidate_current_or_sign_eligibility(
    services: &DecisionServices<'_, impl crate::ports::WorkflowAuthorizationPort>,
    actor: &AuditActor,
    loaded: &OpenDecisionRuntime,
    executor: &mut dyn Executor,
) -> Result<Eligibility> {
    let DecisionServices { authorization, identity_service, db, rbac } = *services;
    let separation_policy = process_required_separation_policy(loaded.document_type)?;
    let mut members = Vec::new();
    for person in loaded.execution.participants() {
        members.push(
            revalidate_decision_approver(
                authorization,
                db,
                identity_service,
                rbac,
                RevalidateDecisionApproverInput {
                    assignee_id: person.participant_id.as_str(),
                    assignee_name: &person.name,
                    authenticated_actor: (person.participant_id.as_str() == actor.id()).then_some(actor),
                    snapshot: &loaded.snapshot,
                    spec: &loaded.spec,
                    separation_policy,
                },
                executor,
            )
            .await?,
        );
    }
    Eligibility::any_of(members).map_err(|error| {
        tracing::debug!(%error, "审批人资格配置校验失败");
        crate::error::messages::approval::approval_node_invalid()
    })
}

async fn revalidate_node_eligibility(
    authorization: &AuthorizationService,
    db: &Database,
    identity_service: &SharedRbacService,
    rbac: &impl crate::ports::WorkflowAuthorizationPort,
    loaded: &OpenDecisionRuntime,
    node: &ApprovalNodeDefinition,
    executor: &mut dyn Executor,
) -> Result<Eligibility> {
    let mut members = Vec::new();
    for person in node.participants() {
        members.push(
            revalidate_decision_approver(
                authorization,
                db,
                identity_service,
                rbac,
                RevalidateDecisionApproverInput {
                    assignee_id: person.participant_id.as_str(),
                    assignee_name: &person.name,
                    authenticated_actor: None,
                    snapshot: &loaded.snapshot,
                    spec: &loaded.spec,
                    separation_policy: process_required_separation_policy(loaded.document_type)?,
                },
                executor,
            )
            .await?,
        );
    }
    Eligibility::any_of(members).map_err(|error| {
        tracing::debug!(%error, "审批人资格配置校验失败");
        crate::error::messages::approval::approval_node_invalid()
    })
}

async fn load_frozen_definition_graph(
    db: &Database,
    loaded: &OpenDecisionRuntime,
    executor: &mut dyn Executor,
) -> Result<DefinitionGraph> {
    db.bpm_workflow()
        .load_instance_graph(&loaded.instance, executor)
        .await?
        .ok_or_else(crate::error::messages::approval::prepare_blocked_cancel_approval_not_found)
}

// 将已核验的开放任务事实交给决定规划器；新决定意外被分类为回放时按内部不变式错误拒绝。
fn plan_open_decision(
    actor: &AuditActor,
    command: &RuntimeDecisionCommand,
    loaded: &OpenDecisionRuntime,
    graph: DefinitionGraph,
    current_eligibility: Eligibility,
    next_eligibility: Eligibility,
    now: Instant,
) -> Result<PlannedWrites> {
    let prepared = prepare_decision(DecisionExecutionInput {
        command: ExecutionCommandInput {
            graph,
            current_eligibility,
            next_eligibility,
            receipt: None,
            idempotency_key: command.idempotency_key.clone(),
            now: Timestamp::from_utc(now.as_utc()),
        },
        instance: loaded.instance.clone(),
        current: loaded.execution.clone(),
        work_item_id: command.work_item_id.clone(),
        task_owner_id: loaded.item.owner_user_id.clone().unwrap_or_default(),
        instance_assignee_id: if loaded.instance_assignee.has_participant(actor.id()) {
            actor.id().to_string()
        } else {
            String::new()
        },
        decision: command.decision,
        reason: command.reason.clone(),
        expected_task_version: command.expected_task_version,
        actor: ParticipantId::new(actor.id())
            .map_err(|_| crate::error::messages::approval::approval_unavailable())?,
        next_execution_id: ApprovalNodeExecutionId::new(next_id()),
        next_execution_no: loaded
            .execution
            .execution_no
            .checked_add(1)
            .ok_or_else(crate::error::messages::approval::approval_overflow)?,
        receipt_id: ApprovalCommandReceiptId::new(next_id()),
        open_task_count: loaded.open_tasks.len(),
    })?;
    let PreparedExecution::Apply(writes) = prepared else {
        return Err(crate::error::messages::approval::command_disallowed());
    };
    Ok(*writes)
}

// 决定计划成立后分配待建任务身份，并冻结领域动作输入、列表投影与审计供原事务写入。
fn finish_prepared_open_decision(
    actor: &AuditActor,
    command: &RuntimeDecisionCommand,
    loaded: &OpenDecisionRuntime,
    writes: PlannedWrites,
    now: Instant,
    runtime_admin_ids: Vec<String>,
    list_projection: ApprovalInstanceListProjection,
) -> Result<PreparedOpenDecision> {
    let actor_id = actor.id().to_string();
    let owner_role = loaded.spec.owner_role.as_str().to_string();
    let owner_organization_id = loaded.snapshot.payload.responsible_org_id.clone();
    let subject_version = writes.instance.subject_version.to_string();
    let business_object_id = writes.instance.subject.subject_id().to_string();
    let document_type_label = loaded.document_type.label().to_string();

    let should_finalize = writes.commit == CommitRequired::TerminalApproved;
    let action_context =
        decision_action_context(command, loaded, &actor_id, &business_object_id, &subject_version)?;

    let new_task_ids: Vec<String> = writes.create_tasks.iter().map(|_| next_id()).collect();
    let audit = decision_audit(actor, command, &loaded.instance_id)?;

    Ok(PreparedOpenDecision {
        writes,
        should_finalize,
        action_context,
        new_task_ids,
        list_projection,
        audit,
        now,
        actor_id,
        owner_role,
        owner_organization_id,
        subject_version,
        business_object_id,
        document_type_label,
        runtime_admin_ids,
    })
}

// 决定计划含受阻通知时才读取运行管理员收件人；不发送该事件的计划不取此资格。
async fn blocked_runtime_admin_ids(
    authorization: &AuthorizationService,
    identity_service: &SharedRbacService,
    loaded: &OpenDecisionRuntime,
    writes: &PlannedWrites,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    if writes.notifications.iter().any(|intent| {
        intent.event_kind == crate::entity::approval_integration::ApprovalNotificationEventKind::Blocked
    }) {
        runtime_admin_notification_recipients(
            authorization,
            identity_service,
            loaded.document_type,
            &loaded.snapshot,
            executor,
        )
        .await
    } else {
        Ok(Vec::new())
    }
}

// 从已核对的任务、实例及冻结主体构造领域决定动作的强类型输入。
fn decision_action_context(
    command: &RuntimeDecisionCommand,
    loaded: &OpenDecisionRuntime,
    actor_id: &str,
    business_object_id: &str,
    subject_version: &str,
) -> Result<ApprovalActionContext> {
    ApprovalActionContext::for_decision(DecisionActionParams {
        approval_process_instance_id: loaded.instance_id.to_string(),
        approval_node_execution_id: loaded.execution_id.to_string(),
        work_item_id: command.work_item_id.clone(),
        business_object_type: loaded.document_type.as_str().to_string(),
        business_object_id: business_object_id.to_string(),
        subject_version: subject_version.to_string(),
        actor_id: actor_id.to_string(),
        reason: command.reason.clone(),
        idempotency_key: command.idempotency_key.as_str().to_string(),
    })
}

// 为审批决定写入准备安全审计，资源身份必须取实际运行实例，而非请求显示信息。
fn decision_audit(
    actor: &AuditActor,
    command: &RuntimeDecisionCommand,
    instance_id: &ApprovalProcessInstanceId,
) -> Result<PreparedWorkflowAudit> {
    PreparedWorkflowAudit::resource_with_message(
        actor.clone(),
        "approval.decide",
        "approval_process_instance",
        instance_id.to_string(),
        Some(format!(
            "decision={} reason={:?} work_item={}",
            command.decision.as_str(),
            command.reason,
            command.work_item_id
        )),
    )
}

#[cfg(test)]
mod tests {
    use bpm::ProcessKind;
    use bpm::engine::{BpmEventKind, DecideCommand, StartCommand, decide, start};
    use bpm::graph::build_linear_transitions;
    use bpm::ids::{ApprovalNodeDefinitionId, ApprovalTransitionDefinitionId};
    use bpm::model::SubjectRef;
    use bpm::model::types::{ApprovalBlockerCode, ApprovalProcessInstanceStatus};

    use super::*;
    use crate::service::approval::definition::test_support::two_node_publish_graph;
    use crate::service::approval::execution::start_input::start_bindings;
    use crate::service::approval::execution::{AuthorizationFailure, converge_node_eligibility};

    fn graph_with_skipped_middle() -> DefinitionGraph {
        let mut graph = two_node_publish_graph();
        graph.definition.process_kind = ProcessKind::SalesReturnCase;
        let mut last = graph.nodes[1].clone();
        last.base.id = ApprovalNodeDefinitionId::new("id4").to_string();
        last.node_key = "n4".into();
        last.display_order = 4;
        graph.nodes[1].assignee_participant_id = None;
        graph.nodes[1].assignee_rule = Some("DOCUMENT_PROCUREMENT_OWNER".into());
        graph.nodes[1].missing_assignee_policy = Some("AUTO_SKIP".into());
        graph.nodes[1].resolved_skipped = true;
        graph.nodes[1].skip_reason = Some("没有原采购单".into());
        let mut skipped = graph.nodes[1].clone();
        skipped.base.id = ApprovalNodeDefinitionId::new("id3").to_string();
        skipped.node_key = "n3".into();
        skipped.display_order = 3;
        graph.nodes.extend([skipped, last]);
        graph.transitions = build_linear_transitions(
            &graph.nodes[0].process_definition_id,
            &graph.nodes,
            (1..=8).map(|i| ApprovalTransitionDefinitionId::new(format!("t{i}"))).collect(),
            Timestamp::from_unix_secs(1).unwrap(),
        )
        .unwrap();
        graph
    }

    #[tokio::test]
    async fn approval_preflight_t8_revalidates_only_the_next_effective_node() {
        let graph = graph_with_skipped_middle();
        let mut checked = Vec::new();
        let current = converge_node_eligibility(&graph.nodes[0], |_| None).unwrap();
        let next =
            revalidate_next_decision_eligibility(&graph, "n1", ApprovalDecision::Approve, &current, |node| {
                assert_eq!(node.node_key, "n4");
                std::future::ready(converge_node_eligibility(node, |id| {
                    checked.push(id.to_owned());
                    Some(AuthorizationFailure::NotEligible)
                }))
            })
            .await
            .unwrap();
        assert_eq!(checked, ["u2"]);
        assert_eq!(next.blocked_code(), Some(ApprovalBlockerCode::ApproverNotEligible));

        let started = start(
            StartCommand {
                instance_id: ApprovalProcessInstanceId::new("instance"),
                process_kind: ProcessKind::SalesReturnCase,
                subject: SubjectRef::new("sales_return_case", "return-1").unwrap(),
                subject_version: 1,
                started_by: ParticipantId::new("applicant").unwrap(),
                entry_execution_id: ApprovalNodeExecutionId::new("first-execution"),
                now: Timestamp::from_unix_secs(2).unwrap(),
            },
            &graph,
            &start_bindings(&graph, |_| None, "空定义").unwrap(),
        )
        .unwrap();
        let plan = decide(
            started.instance,
            started.created_executions[0].clone(),
            &graph,
            DecideCommand {
                decision: ApprovalDecision::Approve,
                reason: None,
                actor: ParticipantId::new("u1").unwrap(),
                current_eligibility: current,
                next_eligibility: next,
                next_execution_id: ApprovalNodeExecutionId::new("next-execution"),
                next_execution_no: 2,
                now: Timestamp::from_unix_secs(3).unwrap(),
            },
        )
        .unwrap();
        assert_eq!(plan.instance.status, ApprovalProcessInstanceStatus::Blocked);
        assert_eq!(plan.created_executions.len(), 1);
        assert_eq!(plan.created_executions[0].node_key, "n4");
        assert!(
            !plan
                .task_intents
                .iter()
                .any(|task| matches!(task, bpm::engine::TaskIntent::HumanTaskRequested { .. }))
        );
        let skipped = plan
            .events
            .iter()
            .filter(|event| event.kind == BpmEventKind::NodeSkipped)
            .map(|event| event.node_key.as_deref().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(skipped, ["n2", "n3"]);
    }

    #[tokio::test]
    async fn terminal_approval_and_rejection_do_not_revalidate_a_next_node() {
        let mut graph = graph_with_skipped_middle();
        graph.nodes.pop();
        graph.transitions = build_linear_transitions(
            &graph.nodes[0].process_definition_id,
            &graph.nodes,
            (1..=6).map(|i| ApprovalTransitionDefinitionId::new(format!("t{i}"))).collect(),
            Timestamp::from_unix_secs(1).unwrap(),
        )
        .unwrap();
        let current = converge_node_eligibility(&graph.nodes[0], |_| None).unwrap();
        for decision in [ApprovalDecision::Approve, ApprovalDecision::Reject] {
            let unused = |_: &ApprovalNodeDefinition| -> std::future::Ready<Result<Eligibility>> {
                panic!("终态决定不读取下一节点资格");
            };
            assert_eq!(
                revalidate_next_decision_eligibility(&graph, "n1", decision, &current, unused).await.unwrap(),
                current
            );
        }
    }
}
