//! 业务撤回与受阻取消编排。

use bpm::engine::{CancelCommand, cancel};
use bpm::ids::{ApprovalCommandReceiptId, ApprovalNodeExecutionId, ApprovalProcessInstanceId};
use bpm::model::types::{ApprovalCommandKind, ApprovalNodeExecutionStatus, ApprovalProcessInstanceStatus};
use bpm::model::{
    ApprovalCommandReceipt, ApprovalNodeExecution, ApprovalProcessInstance, IdempotencyKey, ParticipantId,
    SubjectRef,
};
use mongodb::Database;
use persistence_core::Executor;

use super::apply_plan::{DomainActionKind, apply_plan};
use super::authorization::requires_blocked_cancel;
use super::idempotency::{
    CancelBlockedIdentityParams, CancelIdentityParams, DocumentCancelIdentityParams, PreparedCommandIdentity,
    ReceiptBranch, cancel_blocked_identity, cancel_identity, document_cancel_identity,
    map_receipt_first_write_error, normalize_idempotency_key, payload_conflict_error,
};
use super::start::{approval_receipt_error, map_engine_error};
use super::{ExecutionCommandInput, PlannedWrites, PreparedExecution};
use crate::entity::work_item::{WorkItem, WorkItemStatus, WorkItemType};
use crate::error::{Error, Result};
use crate::repository::prelude::*;
use crate::repository::{BpmExt, WorkItemExt};

const EXECUTION_HISTORY_PAGE_SIZE: u32 = 50;
const MAX_EXECUTION_HISTORY_PAGES: usize = 32;

/// 已在查库前规范化的业务单据撤回命令。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentCancelCommand {
    subject: SubjectRef,
    subject_version: u32,
    expected_document_version: u64,
    reason: String,
    actor: ParticipantId,
    idempotency_key: IdempotencyKey,
}

impl DocumentCancelCommand {
    /// 在任何仓储读取前冻结普通撤回的完整业务身份。
    /// 返回已规范化的撤回命令。
    ///
    /// 主体版本、业务版本、原因、操作人或幂等键不合法时返回校验错误。
    ///
    /// `subject_version`：冻结提交版本，必须从 1 开始；`expected_document_version`：业务单据乐观锁版本，必须从 1 开始。
    /// `reason`：撤回原因，会先去掉首尾空白；`idempotency_key`：原始幂等键，写入前会规范化。
    pub fn new(
        subject: SubjectRef,
        subject_version: u32,
        expected_document_version: u64,
        reason: &str,
        actor_id: &str,
        idempotency_key: &str,
    ) -> Result<Self> {
        if subject_version == 0 {
            return Err(crate::error::messages::approval::approval_revision_required());
        }
        if expected_document_version == 0 {
            return Err(crate::error::messages::approval::revision_start_required());
        }
        let reason = normalize_document_cancel_reason(reason)?;
        let actor = ParticipantId::new(actor_id)
            .map_err(|_| crate::error::messages::approval::withdraw_unavailable())?;
        let idempotency_key = normalize_idempotency_key(idempotency_key)?;
        Ok(Self { subject, subject_version, expected_document_version, reason, actor, idempotency_key })
    }

    /// 返回精确业务主体。
    /// 返回构造时冻结的业务主体。
    pub fn subject(&self) -> &SubjectRef {
        &self.subject
    }

    /// 返回冻结提交版本。
    /// 返回构造时冻结的提交版本。
    pub fn subject_version(&self) -> u32 {
        self.subject_version
    }

    /// 返回强业务乐观锁版本。
    /// 返回构造时冻结的业务单据版本。
    pub fn expected_document_version(&self) -> u64 {
        self.expected_document_version
    }

    /// 返回规范化撤回原因。
    /// 返回已去掉首尾空白的撤回原因。
    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// 返回规范化撤回人。
    /// 返回已校验的撤回人。
    pub fn actor(&self) -> &ParticipantId {
        &self.actor
    }

    /// 返回规范化幂等键。
    /// 返回构造时规范化的幂等键。
    pub fn idempotency_key(&self) -> &IdempotencyKey {
        &self.idempotency_key
    }
}

/// 已由不可变 receipt 与完整终态事实共同证明的普通撤回结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentCancelReplayProof {
    receipt: ApprovalCommandReceipt,
    instance: ApprovalProcessInstance,
}

impl DocumentCancelReplayProof {
    /// 返回撤回命令的稳定结果引用。
    /// 返回已证明收据上的 `result_ref`。
    pub fn result_ref(&self) -> &str {
        &self.receipt.result_ref
    }

    /// 返回已取消的精确审批实例。
    /// 返回与收据共同证明的已取消实例。
    pub fn instance(&self) -> &ApprovalProcessInstance {
        &self.instance
    }

    /// 返回已分类的命令收据。
    /// 返回证明本次撤回的命令收据。
    pub fn receipt(&self) -> &ApprovalCommandReceipt {
        &self.receipt
    }
}

/// 规范化业务单据撤回原因。
/// 返回去掉首尾空白后的原因。
///
/// 去除首尾空白后为空时返回校验错误。
///
/// `reason`：原始撤回原因。
pub fn normalize_document_cancel_reason(reason: &str) -> Result<String> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(crate::error::messages::approval::withdraw_reason_required());
    }
    Ok(reason.to_string())
}

/// 按 V3 与已知历史 scope 的精确顺序读取普通撤回收据。
/// 命中第一个收据时返回该收据；全部 scope 都没有收据时返回 `None`。
///
/// 仓储读取失败时返回对应错误。
///
/// `identity`：已形成的撤回收据身份。
pub async fn find_document_cancel_receipt(
    db: &Database,
    identity: &PreparedCommandIdentity,
    executor: &mut dyn Executor,
) -> Result<Option<ApprovalCommandReceipt>> {
    for scope in identity.scope_candidates() {
        let receipt = db
            .bpm_workflow()
            .find_command_receipt(
                ApprovalCommandKind::CancelApproval,
                scope,
                identity.idempotency_key(),
                executor,
            )
            .await?;
        if receipt.is_some() {
            return Ok(receipt);
        }
    }
    Ok(None)
}

/// 在同一新会话快照内回读并证明一个已经提交的业务单据撤回。
///
/// 本函数只读取，不重跑 Fresh 命令。调用方必须在同一个事务快照内先完成当前
/// 授权重验，再调用本函数；失败事务后的恢复每次都必须创建新会话。
///
/// 实例不存在、尚未取消或找不到匹配收据时返回 `None`；证明成功时返回收据与实例。
///
/// 终态事实与命令不一致、收据异载荷，或仓储与身份构造失败时返回错误。
///
/// `command`：已规范化的撤回命令；`executor`：本次只读快照的执行器。
pub async fn replay_committed_document_cancel(
    db: &Database,
    command: &DocumentCancelCommand,
    executor: &mut dyn Executor,
) -> Result<Option<DocumentCancelReplayProof>> {
    let Some(instance) = db
        .bpm_workflow()
        .cancellation_instance_by_subject(command.subject(), command.subject_version(), executor)
        .await?
    else {
        return Ok(None);
    };
    if instance.subject != *command.subject() || instance.subject_version != command.subject_version() {
        return Err(document_cancel_terminal_conflict());
    }
    if instance.status != ApprovalProcessInstanceStatus::Cancelled {
        return Ok(None);
    }
    if instance.current_node_execution_id.is_some() || instance.ended_at.is_none() {
        return Err(document_cancel_terminal_conflict());
    }

    let ended_execution = cancelled_execution(db, &instance, executor).await?;
    let tasks = db
        .work_items()
        .approval_tasks_for_execution(
            &ApprovalNodeExecutionId::new(ended_execution.base.id.clone()),
            executor,
        )
        .await?;
    let candidate_task_versions = terminal_task_versions(&tasks, &instance, &ended_execution, command)?;
    let expected_instance_version =
        instance.base.version.checked_sub(1).ok_or_else(document_cancel_terminal_conflict)?;
    let expected_execution_version =
        ended_execution.base.version.checked_sub(1).ok_or_else(document_cancel_terminal_conflict)?;

    let mut saw_payload_conflict = false;
    for expected_task_version in candidate_task_versions {
        let identity = document_cancel_identity(DocumentCancelIdentityParams {
            idempotency_key: command.idempotency_key().clone(),
            instance_id: &instance.base.id,
            subject_version: command.subject_version(),
            expected_document_version: command.expected_document_version(),
            expected_instance_version,
            expected_execution_version,
            expected_task_version,
            reason: command.reason(),
            actor_id: command.actor().as_str(),
        })?;

        let Some(receipt) = find_document_cancel_receipt(db, &identity, executor).await? else {
            continue;
        };
        if !matches!(identity.classify(Some(&receipt)), ReceiptBranch::SamePayload(_)) {
            saw_payload_conflict = true;
            continue;
        }
        if receipt.result_ref != instance.base.id {
            return Err(document_cancel_terminal_conflict());
        }
        return Ok(Some(DocumentCancelReplayProof { receipt, instance }));
    }
    if saw_payload_conflict {
        return Err(payload_conflict_error());
    }
    Ok(None)
}

/// 以命令收据作为事务第一笔物理写，并持久化取消运行事实与关闭任务。
///
/// 调用方只能在本函数返回后写业务单据、通知和审计；所有写入必须复用同一事务
/// executor。
///
/// 计划身份不是 V3 取消或实例未取消时返回内部错误；收据首写或后续仓储失败时返回对应错误。
///
/// `writes`：已规划的取消写入；`actor_id`：实际撤回人，用于判断是否提醒发起人。
/// `executor`：调用方事务执行器。
pub async fn claim_and_persist_document_cancel_runtime(
    db: &Database,
    writes: &PlannedWrites,
    closed_tasks: &[WorkItem],
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    if writes.receipt.command_kind != ApprovalCommandKind::CancelApproval
        || !writes.receipt.scope_id.starts_with("v3:")
        || !writes.receipt.payload_digest.starts_with("v3:")
        || writes.receipt.result_ref != writes.instance.base.id
        || writes.instance.status != ApprovalProcessInstanceStatus::Cancelled
    {
        return Err(crate::error::messages::approval::withdraw_invalid());
    }

    db.bpm_workflow()
        .insert_command_receipt(&writes.receipt, executor)
        .await
        .map_err(map_receipt_first_write_error)?;

    db.bpm_workflow()
        .persist_cancelled_runtime_after_receipt(
            &writes.instance,
            &writes.updated_executions,
            actor_id,
            executor,
        )
        .await?;
    db.work_items().persist_cancelled_approval_tasks(closed_tasks, executor).await?;
    Ok(())
}

// 为撤回终态证明分页寻找本轮唯一被取消执行；缺失、重复或翻页游标不前进时拒绝证明。
async fn cancelled_execution(
    db: &Database,
    instance: &ApprovalProcessInstance,
    executor: &mut dyn Executor,
) -> Result<ApprovalNodeExecution> {
    let instance_id = ApprovalProcessInstanceId::new(instance.base.id.clone());
    let mut after_execution_no = None;
    let mut candidates = Vec::new();
    for page_index in 0..MAX_EXECUTION_HISTORY_PAGES {
        let page = db
            .bpm_workflow()
            .list_execution_history(&instance_id, after_execution_no, EXECUTION_HISTORY_PAGE_SIZE, executor)
            .await?;
        if page.is_empty() {
            break;
        }

        let next_after = page.last().map(|row| row.execution_no);
        candidates.extend(
            page.iter()
                .filter(|row| {
                    row.status == ApprovalNodeExecutionStatus::Cancelled
                        && row.round_no == instance.current_round_no
                        && row.ended_at == instance.ended_at
                        && row.process_instance_id.as_ref() == instance.base.id
                })
                .cloned(),
        );

        if page.len() < EXECUTION_HISTORY_PAGE_SIZE as usize {
            break;
        }
        if next_after == after_execution_no || page_index + 1 == MAX_EXECUTION_HISTORY_PAGES {
            return Err(document_cancel_terminal_conflict());
        }
        after_execution_no = next_after;
    }

    let [execution] = candidates.as_slice() else {
        return Err(document_cancel_terminal_conflict());
    };
    Ok(execution.clone())
}

// 回读撤回终态时由已关闭任务集合推导候选任务版本（支持单审批人与或签多任务）；
// 可恢复 blocker 无任务时允许空版本，其他形状按冲突处理。
fn terminal_task_versions(
    tasks: &[WorkItem],
    instance: &ApprovalProcessInstance,
    execution: &ApprovalNodeExecution,
    command: &DocumentCancelCommand,
) -> Result<Vec<Option<u64>>> {
    if tasks.is_empty() {
        let Some(blocker) = execution.blocker_code else {
            return Err(document_cancel_terminal_conflict());
        };
        if requires_blocked_cancel(blocker) {
            return Err(document_cancel_terminal_conflict());
        }
        return Ok(vec![None]);
    }

    let max_tasks = 1 + execution.additional_assignees.len();
    if execution.blocker_code.is_some() || tasks.len() > max_tasks {
        return Err(document_cancel_terminal_conflict());
    }

    let mut versions = Vec::with_capacity(tasks.len());
    for task in tasks {
        let valid = task.work_item_type == WorkItemType::DocumentApproval
            && task.status == WorkItemStatus::Closed
            && task.approval_node_execution_id.as_ref().map(AsRef::as_ref)
                == Some(execution.base.id.as_str())
            && task.business_object_type == instance.subject.subject_kind()
            && task.business_object_id == instance.subject.subject_id()
            && task.subject_version == instance.subject_version.to_string()
            && task.closed_by.as_deref() == Some(command.actor().as_str())
            && task.close_reason.as_deref() == Some(command.reason());
        if !valid {
            return Err(document_cancel_terminal_conflict());
        }
        let pre_close_version =
            task.base.version.checked_sub(1).ok_or_else(document_cancel_terminal_conflict)?;
        if !versions.contains(&Some(pre_close_version)) {
            versions.push(Some(pre_close_version));
        }
    }
    Ok(versions)
}

// 同一撤回收据未被持久化终态事实证实时返回稳定冲突，不按尚未执行继续写入。
fn document_cancel_terminal_conflict() -> Error {
    crate::error::messages::approval::withdraw_mismatch()
}

/// 取消编排输入。
#[derive(Debug, Clone)]
pub struct CancelExecutionInput {
    /// 公共输入。
    pub command: ExecutionCommandInput,
    /// 当前实例。
    pub instance: ApprovalProcessInstance,
    /// 当前执行。
    pub current: ApprovalNodeExecution,
    /// 提交版本。
    pub subject_version: u32,
    /// 期望实例版本。
    pub expected_instance_version: u64,
    /// 期望执行版本。
    pub expected_execution_version: u64,
    /// 可空任务版本。
    pub expected_task_version: Option<u64>,
    /// 非空原因。
    pub reason: String,
    /// 取消人。
    pub actor: ParticipantId,
    /// 是否关闭开放任务。
    pub close_open_task: bool,
    /// 是否受阻取消端口。
    pub blocked_port: bool,
    /// 收据主键。
    pub receipt_id: ApprovalCommandReceiptId,
}

/// 规划取消。允许原审批人恢复的 blocker 走业务取消，其余 blocker 必须走受阻取消。
/// 同载荷返回 `PreparedExecution::Replay`；否则返回待应用的取消计划。
///
/// 端口与 blocker 类别不匹配、命令身份不合法、异载荷冲突、引擎失败或收据构造失败时返回错误。
pub fn prepare_cancel(input: CancelExecutionInput) -> Result<PreparedExecution> {
    prepare_cancel_with_document_version(input, None)
}

/// 规划业务单据普通撤回，并把业务乐观锁版本纳入命令收据摘要。
/// 同载荷返回 `PreparedExecution::Replay`；否则返回待应用的普通撤回计划。
///
/// 输入误用受阻端口、端口与 blocker 类别不匹配、命令身份不合法、异载荷冲突、引擎失败或收据构造失败时
/// 返回错误。
///
/// `input`：普通撤回输入；不得标记为受阻取消端口；`expected_document_version`：调用方已重验的业务单据版本。
pub fn prepare_document_cancel(
    input: CancelExecutionInput,
    expected_document_version: u64,
) -> Result<PreparedExecution> {
    if input.blocked_port {
        return Err(crate::error::messages::approval::withdraw_disallowed());
    }
    prepare_cancel_with_document_version(input, Some(expected_document_version))
}

// 取消规划可带业务单据期望版本，用于把普通撤回的强单据并发条件带入命令。
fn prepare_cancel_with_document_version(
    input: CancelExecutionInput,
    expected_document_version: Option<u64>,
) -> Result<PreparedExecution> {
    let identity = if input.blocked_port {
        let blocker = input
            .instance
            .blocker_code
            .or(input.current.blocker_code)
            .ok_or_else(crate::error::messages::approval::approval_reason_missing)?;
        if !requires_blocked_cancel(blocker) {
            return Err(crate::error::messages::approval::approver_restore_disallowed());
        }
        cancel_blocked_identity(CancelBlockedIdentityParams {
            idempotency_key: input.command.idempotency_key,
            instance_id: &input.instance.base.id,
            blocker: blocker.as_str(),
            expected_instance_version: input.expected_instance_version,
            expected_execution_version: input.expected_execution_version,
            expected_task_version: input.expected_task_version,
            reason: &input.reason,
            actor_id: input.actor.as_str(),
        })
    } else {
        if input.instance.blocker_code.is_some_and(requires_blocked_cancel) {
            return Err(crate::error::messages::approval::restore_approver_restricted());
        }
        match expected_document_version {
            Some(version) => document_cancel_identity(DocumentCancelIdentityParams {
                idempotency_key: input.command.idempotency_key,
                instance_id: &input.instance.base.id,
                subject_version: input.subject_version,
                expected_document_version: version,
                expected_instance_version: input.expected_instance_version,
                expected_execution_version: input.expected_execution_version,
                expected_task_version: input.expected_task_version,
                reason: &input.reason,
                actor_id: input.actor.as_str(),
            }),
            None => cancel_identity(CancelIdentityParams {
                idempotency_key: input.command.idempotency_key,
                instance_id: &input.instance.base.id,
                subject_version: input.subject_version,
                expected_instance_version: input.expected_instance_version,
                expected_execution_version: input.expected_execution_version,
                expected_task_version: input.expected_task_version,
                reason: &input.reason,
                actor_id: input.actor.as_str(),
            }),
        }
    }?;

    match identity.classify(input.command.receipt.as_ref()) {
        ReceiptBranch::PayloadConflict => return Err(super::idempotency::payload_conflict_error()),
        ReceiptBranch::SamePayload(receipt) => {
            return Ok(PreparedExecution::Replay { receipt: receipt.clone() });
        },
        ReceiptBranch::Fresh => {},
    }

    let plan = cancel(
        input.instance,
        input.current,
        CancelCommand {
            actor: input.actor,
            reason: input.reason,
            close_open_task: input.close_open_task,
            now: input.command.now,
        },
    )
    .map_err(map_engine_error)?;

    let receipt = ApprovalCommandReceipt::new(
        input.receipt_id,
        identity.current(),
        plan.instance.base.id.clone(),
        input.command.now,
    )
    .map_err(approval_receipt_error)?;
    Ok(PreparedExecution::Apply(Box::new(apply_plan(plan, receipt, Some(DomainActionKind::Cancel)))))
}

#[cfg(test)]
mod tests {
    use bpm::ProcessKind;
    use bpm::ids::ApprovalProcessDefinitionId;
    use bpm::model::types::ApprovalExecutionAssignmentSource;
    use bpm::model::{ApprovalParticipant, NewNodeExecution, NewProcessInstance, Timestamp};
    use erp_core::common::time::Instant;
    use erp_core::ids::WorkItemId;

    use super::*;
    use crate::entity::work_item::{DocumentApprovalWorkItemData, WorkItemCloseData, WorkItemPriority};

    #[test]
    fn terminal_task_versions_accepts_or_sign_multiple_closed_tasks() {
        let ts = Timestamp::from_unix_secs(1_800_000_000).unwrap();
        let now = Instant::from_unix_secs(1_800_000_000);
        let subject = SubjectRef::new("sales_order", "so-1").unwrap();
        let mut instance = ApprovalProcessInstance::start_running(NewProcessInstance {
            id: ApprovalProcessInstanceId::new("inst-1"),
            process_definition_id: ApprovalProcessDefinitionId::new("def-1"),
            definition_version: 1,
            process_kind: ProcessKind::SalesOrder,
            subject: subject.clone(),
            subject_version: 2,
            started_by: ParticipantId::new("starter").unwrap(),
            at: ts,
        })
        .unwrap();
        instance.cancel(ts).unwrap();

        let mut execution = ApprovalNodeExecution::new_active(NewNodeExecution {
            id: ApprovalNodeExecutionId::new("exec-1"),
            process_instance_id: instance.typed_id(),
            node_key: "node-1".into(),
            node_name: "或签".into(),
            round_no: 1,
            execution_no: 1,
            assignment_source: ApprovalExecutionAssignmentSource::Definition,
            replaces_execution_id: None,
            assignee_participant_id: ParticipantId::new("u1").unwrap(),
            assignee_name_snapshot: "User u1".into(),
            at: ts,
        })
        .unwrap();
        execution.additional_assignees = vec![ApprovalParticipant {
            participant_id: ParticipantId::new("u2").unwrap(),
            name: "User u2".into(),
        }];
        execution.cancel(ts).unwrap();

        let mk_task = |id: &str, version: u64, owner: &str| {
            let mut item = WorkItem::new_document_approval(
                WorkItemId::new(id),
                DocumentApprovalWorkItemData {
                    approval_node_execution_id: ApprovalNodeExecutionId::new("exec-1"),
                    business_object_type: "sales_order".into(),
                    business_object_id: "so-1".into(),
                    subject_version: "2".into(),
                    owner_role: "sales_manager".into(),
                    owner_organization_id: "org-1".into(),
                    owner_user_id: owner.into(),
                    priority: WorkItemPriority::Normal,
                    due_at: None,
                },
                now,
            )
            .unwrap();
            item.close_by_approval_runtime("starter", WorkItemCloseData { close_reason: "撤回".into() }, now)
                .unwrap();
            item.base.version = version;
            item
        };
        let cmd = DocumentCancelCommand::new(subject, 2, 1, "撤回", "starter", "k-1").unwrap();
        let tasks = vec![mk_task("t1", 2, "u1"), mk_task("t2", 3, "u2")];
        let versions = terminal_task_versions(&tasks, &instance, &execution, &cmd).unwrap();
        assert_eq!(versions, vec![Some(1), Some(2)]);

        let too_many = vec![mk_task("t1", 2, "u1"), mk_task("t2", 2, "u2"), mk_task("t3", 2, "u3")];
        assert!(terminal_task_versions(&too_many, &instance, &execution, &cmd).is_err());
    }
}
