//! 恢复命令的版本读取、当前资格重验与计划准备。

use application_core::AuditActor;
use bpm::engine::{DefinitionGraph, Eligibility};
use bpm::ids::{ApprovalCommandReceiptId, ApprovalNodeExecutionId, ApprovalProcessInstanceId};
use bpm::model::{
    ApprovalInstanceAssignee, ApprovalNodeExecution, ApprovalProcessInstance, IdempotencyKey, Timestamp,
};
use erp_core::common::time::Instant;
use erp_identity::AccessTarget;
use erp_permissions::internal;
use id_generator::next_id;
use persistence_core::Executor;

use super::super::super::apply_plan::PlannedWrites;
use super::super::super::resume::prepare_resume;
use super::super::super::runtime_query::RuntimeRecoveryAction;
use super::super::super::{ExecutionCommandInput, PreparedExecution, ResumeExecutionInput};
use super::super::query::list_projection_from_writes;
use super::super::read_auth::{
    RevalidateDecisionApproverInput, process_required_separation_policy, revalidate_decision_approver,
};
use super::super::{ApprovalRuntimeService, ensure_expected_version, hidden_not_found};
use super::ensure_resume_approver_recovered;
use crate::entity::approval_integration::{ApprovalSubjectSnapshot, document_type_from_subject_kind};
use crate::entity::document_registry::DocumentType;
use crate::entity::work_item::WorkItemStatus;
use crate::error::{Error, Result};
use crate::ports::{PreparedWorkflowAudit, WorkflowAuthorizationPort};
use crate::repository::bpm::ApprovalInstanceListProjection;
use crate::repository::prelude::*;
use crate::repository::{ApprovalIntegrationExt, BpmExt, WorkItemExt};
use crate::service::approval::ApprovalResumeCommand;
use crate::service::approval::business_adapter::{ApprovalAdapterSpec, adapter_spec_of};

/// 旧关闭任务的只读并发守卫；恢复不会修改原任务。
pub(super) struct ClosedTaskGuard {
    pub(super) execution_id: ApprovalNodeExecutionId,
    pub(super) tasks: Vec<(String, u64)>,
}

/// 已读取并核对版本的原执行、冻结主体与审批人绑定。
struct ResumeRuntime {
    instance: ApprovalProcessInstance,
    current: ApprovalNodeExecution,
    assignee: ApprovalInstanceAssignee,
    closed_task_guard: Option<ClosedTaskGuard>,
    snapshot: ApprovalSubjectSnapshot,
    document_type: DocumentType,
    spec: ApprovalAdapterSpec,
}

/// 同一入口事务内使用的恢复计划及冻结元数据。
pub(super) struct PreparedResume {
    pub(super) actor_id: String,
    pub(super) writes: PlannedWrites,
    pub(super) new_task_ids: Vec<String>,
    pub(super) list_projection: ApprovalInstanceListProjection,
    pub(super) audit: PreparedWorkflowAudit,
    pub(super) now: Instant,
    pub(super) ended_execution_id: String,
    pub(super) expected_instance_version: u64,
    pub(super) expected_execution_version: u64,
    pub(super) closed_task_guard: Option<ClosedTaskGuard>,
    pub(super) snapshot: ApprovalSubjectSnapshot,
    pub(super) spec: ApprovalAdapterSpec,
    pub(super) assignee_name: String,
    pub(super) subject_version: String,
    pub(super) document_type_label: String,
}

impl<A: WorkflowAuthorizationPort> ApprovalRuntimeService<A> {
    // 读取原执行并按当前权限准备恢复；此阶段不写入正式事实。
    // 新命令返回冻结的写入计划；规划器要求回放时返回 `None`。
    //
    // 恢复动作、版本、冻结主体、管理资格、原审批人资格或定义图不合法时返回错误。
    //
    // `actor`：已认证的恢复操作人；`command`：客户端期望的实例、执行、绑定及关闭任务版本。
    // `idempotency_key`：已规范化的恢复幂等键；`executor`：恢复入口持有的原事务执行器。
    pub(super) async fn prepare_resume_runtime(
        &self,
        actor: &AuditActor,
        command: &ApprovalResumeCommand,
        idempotency_key: IdempotencyKey,
        executor: &mut dyn Executor,
    ) -> Result<Option<PreparedResume>> {
        let runtime = self.load_resume_runtime(actor, command, executor).await?;

        let mut members = Vec::new();
        for person in runtime.current.participants() {
            members.push(
                self.revalidate_approver(
                    person.participant_id.as_str(),
                    &person.name,
                    &runtime.snapshot,
                    &runtime.spec,
                    executor,
                )
                .await?,
            );
        }
        let eligibility = Eligibility::any_of(members).map_err(|error| {
            tracing::debug!(%error, "审批人资格配置校验失败");
            crate::error::messages::approval::approval_node_invalid()
        })?;
        ensure_resume_approver_recovered(&eligibility)?;

        let graph = self
            .db
            .bpm_workflow()
            .load_instance_graph(&runtime.instance, executor)
            .await?
            .ok_or_else(crate::error::messages::approval::prepare_blocked_cancel_approval_not_found)?;
        let now = Instant::now();
        let prepared = plan_resume(actor, command, &runtime, graph, eligibility, idempotency_key, now)?;
        let PreparedExecution::Apply(writes) = prepared else {
            return Ok(None);
        };
        let list_projection = list_projection_from_writes(&self.db, &writes, now, executor).await?;
        finish_prepared_resume(actor, command, runtime, *writes, now, list_projection).map(Some)
    }

    // 准备恢复时先检查管理者和真实来源的权限，再读取可用恢复动作、各期望版本及精确提交快照。
    async fn load_resume_runtime(
        &self,
        actor: &AuditActor,
        command: &ApprovalResumeCommand,
        executor: &mut dyn Executor,
    ) -> Result<ResumeRuntime> {
        let instance_id = &command.approval_process_instance_id;
        self.authorization
            .require(actor, &internal::APPROVAL_RECOVER, AccessTarget::record(instance_id)?, executor)
            .await?;
        self.require_recovery_action(instance_id, RuntimeRecoveryAction::ResumeCurrentApprover, executor)
            .await?;

        let (instance, current, assignee) = self.load_resume_execution(command, executor).await?;
        let closed_task_guard = self
            .load_resume_task_guard(
                &ApprovalNodeExecutionId::new(current.base.id.clone()),
                1 + current.additional_assignees.len(),
                command.expected_closed_task_version,
                executor,
            )
            .await?;

        let (snapshot, document_type) = self.load_resume_subject(&instance, instance_id, executor).await?;
        let spec = adapter_spec_of(document_type)?;
        Ok(ResumeRuntime { instance, current, assignee, closed_task_guard, snapshot, document_type, spec })
    }

    // 沿恢复事务依次读取实例、当前执行与节点原审批人绑定，并在每步按命令期望版本核对后再继续。
    async fn load_resume_execution(
        &self,
        command: &ApprovalResumeCommand,
        executor: &mut dyn Executor,
    ) -> Result<(ApprovalProcessInstance, ApprovalNodeExecution, ApprovalInstanceAssignee)> {
        let instance_id = ApprovalProcessInstanceId::new(&command.approval_process_instance_id);
        let instance = self
            .db
            .bpm_workflow()
            .find_instance_by_id(&instance_id, executor)
            .await?
            .ok_or_else(hidden_not_found)?;
        ensure_expected_version("审批实例", command.expected_instance_version, instance.base.version)?;

        let current = self
            .db
            .bpm_workflow()
            .find_current_execution(&instance_id, executor)
            .await?
            .ok_or_else(crate::error::messages::approval::approval_instance_missing)?;
        ensure_expected_version("审批执行", command.expected_execution_version, current.base.version)?;

        let assignee = self
            .db
            .bpm_workflow()
            .find_assignee_for_node(&instance_id, &current.node_key, executor)
            .await?
            .ok_or_else(crate::error::messages::approval::node_approver_binding_missing)?;
        ensure_expected_version("审批人绑定", command.expected_assignment_version, assignee.base.version)?;
        Ok((instance, current, assignee))
    }

    // 恢复前读取原实例冻结的提交快照，要求单据类型、业务对象 ID 及提交版本完全一致，不能替换为当前单据。
    async fn load_resume_subject(
        &self,
        instance: &ApprovalProcessInstance,
        instance_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<(ApprovalSubjectSnapshot, DocumentType)> {
        let snapshot = self
            .db
            .approval_subject_snapshots()
            .find_by_process_instance_id(instance_id, executor)
            .await?
            .ok_or_else(crate::error::messages::approval::submission_approval_missing)?;
        let document_type = document_type_from_subject_kind(instance.subject.subject_kind())
            .map_err(|error| Error::ValidationError(error.to_string()))?;
        snapshot
            .ensure_matches_runtime_subject(
                document_type,
                instance.subject.subject_id(),
                instance.subject_version,
            )
            .map_err(|_| crate::error::messages::approval::approval_record_submission_mismatch())?;
        Ok((snapshot, document_type))
    }

    // 准备原审批人恢复时，统一使用领域资格入口判断当前账号、静态审批权限及岗位分离。
    async fn revalidate_approver(
        &self,
        assignee_id: &str,
        assignee_name: &str,
        snapshot: &ApprovalSubjectSnapshot,
        spec: &ApprovalAdapterSpec,
        executor: &mut dyn Executor,
    ) -> Result<Eligibility> {
        revalidate_decision_approver(
            &self.authorization,
            &self.db,
            &self.identity,
            &self.auth,
            RevalidateDecisionApproverInput {
                assignee_id,
                assignee_name,
                authenticated_actor: None,
                snapshot,
                spec,
                separation_policy: process_required_separation_policy(snapshot.document_type)?,
            },
            executor,
        )
        .await
    }

    // 为恢复建立历史任务并发条件（支持单审批人与或签节点多关闭任务）；超限、未关闭或版本不符均拒绝。
    async fn load_resume_task_guard(
        &self,
        execution_id: &ApprovalNodeExecutionId,
        max_tasks: usize,
        expected_closed_task_version: Option<u64>,
        executor: &mut dyn Executor,
    ) -> Result<Option<ClosedTaskGuard>> {
        let tasks = self.db.work_items().approval_tasks_for_execution(execution_id, executor).await?;
        if tasks.len() > max_tasks {
            return Err(crate::error::messages::approval::approval_task_conflict());
        }
        if tasks.is_empty() {
            if expected_closed_task_version.is_some() {
                return Err(crate::error::messages::approval::close_task_not_found());
            }
            return Ok(None);
        }
        if tasks.iter().any(|task| task.status != WorkItemStatus::Closed) {
            return Err(crate::error::messages::approval::staff_restore_conflict());
        }
        if let Some(expected) = expected_closed_task_version
            && !tasks.iter().any(|task| task.base.version == expected)
        {
            ensure_expected_version("已关闭审批任务", expected, tasks[0].base.version)?;
        }
        Ok(Some(ClosedTaskGuard {
            execution_id: execution_id.clone(),
            tasks: tasks.into_iter().map(|task| (task.base.id, task.base.version)).collect(),
        }))
    }
}

// 为恢复分配所需的新身份并组装已核验事实，再交给 BPM 原规划器决定状态变化。
fn plan_resume(
    actor: &AuditActor,
    command: &ApprovalResumeCommand,
    runtime: &ResumeRuntime,
    graph: DefinitionGraph,
    eligibility: Eligibility,
    idempotency_key: IdempotencyKey,
    now: Instant,
) -> Result<PreparedExecution> {
    prepare_resume(ResumeExecutionInput {
        command: ExecutionCommandInput {
            graph,
            current_eligibility: eligibility.clone(),
            next_eligibility: eligibility,
            receipt: None,
            idempotency_key,
            now: Timestamp::from_utc(now.as_utc()),
        },
        instance: runtime.instance.clone(),
        current: runtime.current.clone(),
        assignee: runtime.assignee.clone(),
        expected_instance_version: command.expected_instance_version,
        expected_execution_version: command.expected_execution_version,
        expected_assignment_version: command.expected_assignment_version,
        expected_closed_task_version: command.expected_closed_task_version,
        next_execution_id: ApprovalNodeExecutionId::new(next_id()),
        next_execution_no: runtime.current.execution_no.saturating_add(1),
        receipt_id: ApprovalCommandReceiptId::new(next_id()),
        actor_id: actor.id().to_string(),
    })
}

// 恢复规划通过后分配新任务身份，并保存供投影、审计和写事务重验使用的冻结事实。
fn finish_prepared_resume(
    actor: &AuditActor,
    command: &ApprovalResumeCommand,
    runtime: ResumeRuntime,
    writes: PlannedWrites,
    now: Instant,
    list_projection: ApprovalInstanceListProjection,
) -> Result<PreparedResume> {
    let new_task_ids = writes.create_tasks.iter().map(|_| next_id()).collect();
    let audit = PreparedWorkflowAudit::resource_with_message(
        actor.clone(),
        "approval.resume_current_approver",
        "approval_process_instance",
        command.approval_process_instance_id.clone(),
        Some(format!("execution={}", runtime.current.base.id)),
    )?;
    Ok(PreparedResume {
        actor_id: actor.id().to_owned(),
        writes,
        new_task_ids,
        list_projection,
        audit,
        now,
        expected_instance_version: command.expected_instance_version,
        expected_execution_version: command.expected_execution_version,
        subject_version: runtime.snapshot.subject_version.to_string(),
        document_type_label: runtime.document_type.label().to_string(),
        assignee_name: runtime.current.assignee_name_snapshot,
        ended_execution_id: runtime.current.base.id,
        closed_task_guard: runtime.closed_task_guard,
        snapshot: runtime.snapshot,
        spec: runtime.spec,
    })
}

#[cfg(test)]
mod authorization_tests {
    use persistence_core::testing::SnapshotExecutor;

    use super::super::{replay_resume_apply, resume_identity};
    use super::*;
    use crate::ports::FailClosedWorkflowAuthorizationPort;
    use crate::service::approval::definition::test_support::unavailable_service;

    #[tokio::test]
    async fn resume_preparation_and_replay_stop_before_business_reads_when_authorization_fails() {
        let (definition, actor) = unavailable_service().await;
        let service = ApprovalRuntimeService::new(
            definition.db,
            definition.identity,
            definition.authorization,
            FailClosedWorkflowAuthorizationPort,
        );
        let command = ApprovalResumeCommand {
            approval_process_instance_id: "unread-instance".into(),
            expected_instance_version: 7,
            expected_execution_version: 8,
            expected_assignment_version: 9,
            expected_closed_task_version: Some(10),
            idempotency_key: "resume-key".into(),
            actor_id: actor.id().into(),
        };
        let key = IdempotencyKey::parse(&command.idempotency_key).unwrap();
        let identity = resume_identity(
            key.clone(),
            &command.approval_process_instance_id,
            command.expected_instance_version,
            command.expected_execution_version,
            command.expected_assignment_version,
            command.expected_closed_task_version,
            actor.id(),
        )
        .unwrap();
        assert!(matches!(
            service.resume_stage(&actor, &command, key.clone(), &identity, &mut SnapshotExecutor::default()).await,
            Err(Error::Internal(reason)) if reason == "测试授权设施不可用"
        ));
        assert!(matches!(
            service.prepare_resume_runtime(&actor, &command, key, &mut SnapshotExecutor::default()).await,
            Err(Error::Internal(reason)) if reason == "测试授权设施不可用"
        ));
        assert!(matches!(
            replay_resume_apply(
                &service.authorization,
                &service.db,
                &actor,
                &command.approval_process_instance_id,
                &identity,
                &mut SnapshotExecutor::default(),
            ).await,
            Err(Error::Internal(reason)) if reason == "测试授权设施不可用"
        ));
    }
}
