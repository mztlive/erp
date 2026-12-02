//! 写时授权重验结果收敛为引擎资格。

use bpm::engine::Eligibility;
use bpm::model::types::ApprovalBlockerCode;
use bpm::model::{ApprovalNodeDefinition, ParticipantId};

use crate::error::{Error, Result};

/// 写时重验失败分类。允许原审批人恢复的失效必须提交 BLOCKED，而不是回滚。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorizationFailure {
    /// 账号停用。
    AccountInactive,
    /// 不再具备审批资格。
    NotEligible,
    /// 不能读取被审对象。
    CannotReadSubject,
    /// 岗位分离冲突。
    SeparationOfDuties,
}

impl AuthorizationFailure {
    /// 映射为合同稳定 blocker。
    /// 返回允许原审批人恢复的 blocker。
    pub fn blocker_code(self) -> ApprovalBlockerCode {
        match self {
            Self::AccountInactive => ApprovalBlockerCode::ApproverAccountInactive,
            Self::NotEligible => ApprovalBlockerCode::ApproverNotEligible,
            Self::CannotReadSubject => ApprovalBlockerCode::ApproverCannotReadSubject,
            Self::SeparationOfDuties => ApprovalBlockerCode::SeparationOfDutiesViolation,
        }
    }
}

/// 将写时重验收敛为引擎资格。
/// 无失败时返回 `Eligible`。
///
/// 处理人引用非法或显示名为空白时返回 `ValidationError`。
///
/// `participant`：责任人。
pub fn converge_eligibility(
    participant: &str,
    name_snapshot: &str,
    failure: Option<AuthorizationFailure>,
) -> Result<Eligibility> {
    let participant =
        ParticipantId::new(participant).map_err(|_| crate::error::messages::approval::assignee_invalid())?;
    let name = name_snapshot.trim();
    if name.is_empty() {
        return Err(crate::error::messages::approval::approver_required());
    }
    match failure {
        None => Ok(Eligibility::Eligible { participant, assignee_name_snapshot: name.to_string() }),
        Some(failure) => Ok(Eligibility::Blocked {
            participant,
            code: failure.blocker_code(),
            assignee_name_snapshot: name.to_string(),
        }),
    }
}

/// 不允许原审批人恢复的 blocker 只能走受阻取消。
/// 结构、任务、版本或内部不变量返回 `true`。
///
/// `code`：当前 blocker。
pub fn requires_blocked_cancel(code: ApprovalBlockerCode) -> bool {
    !code.allows_assignee_recovery()
}

/// 幂等回读失权时不得泄露资源存在性。
/// 返回不包含资源细节的禁止错误。
pub fn hidden_forbidden() -> Error {
    crate::error::messages::approval::approval_forbidden()
}

/// 三方责任必须一致：任务 owner、执行 assignee、实例节点当前审批人。
/// 三方标识一致时无返回值。
///
/// 任一不一致返回 `ConflictError`，码为 `APPROVAL_RESPONSIBILITY_CONFLICT`。
///
/// `task_owner_id`：任务责任人；`execution_assignee`：执行审批人。
/// `instance_assignee`：实例节点当前审批人。
pub fn ensure_triple_responsibility(
    actor_id: &str,
    task_owner_id: &str,
    execution_assignee: &str,
    instance_assignee: &str,
) -> Result<()> {
    if actor_id == task_owner_id && actor_id == execution_assignee && actor_id == instance_assignee {
        return Ok(());
    }
    Err(crate::error::messages::approval::approval_task_assignee_conflict())
}

/// 按定义顺序重验同节点全部参与人并组合或签资格。
/// 返回完整节点资格；单人保持旧格式。
///
/// 人员、显示名或集合非法时失败。
///
/// `node` 为冻结节点，`check` 对每人返回调用方资格失败原因。
pub fn converge_node_eligibility(
    node: &ApprovalNodeDefinition,
    mut check: impl FnMut(&str) -> Option<AuthorizationFailure>,
) -> Result<Eligibility> {
    let members = node
        .participants()
        .into_iter()
        .map(|person| {
            converge_eligibility(
                person.participant_id.as_str(),
                &person.name,
                check(person.participant_id.as_str()),
            )
        })
        .collect::<Result<Vec<_>>>()?;
    Eligibility::any_of(members).map_err(|error| {
        tracing::debug!(%error, "审批人资格配置校验失败");
        crate::error::messages::approval::approval_node_invalid()
    })
}

#[cfg(test)]
mod tests {
    use bpm::model::types::ApprovalBlockerCode;

    use super::{
        AuthorizationFailure, converge_eligibility, ensure_triple_responsibility, hidden_forbidden,
        requires_blocked_cancel,
    };

    // 验证：写时失效收敛为人员 blocker，不得回落默认人。
    #[test]
    fn execution_auth_converges_assignee_recovery_blocker() {
        let eligibility =
            converge_eligibility("u1", "张三", Some(AuthorizationFailure::NotEligible)).unwrap();
        assert_eq!(eligibility.blocked_code(), Some(ApprovalBlockerCode::ApproverNotEligible));
        assert!(ApprovalBlockerCode::ApproverNotEligible.allows_assignee_recovery());
        assert!(requires_blocked_cancel(ApprovalBlockerCode::OpenTaskConflict));
    }

    // 验证：三方责任不一致返回稳定冲突。
    #[test]
    fn execution_auth_requires_triple_responsibility() {
        assert!(ensure_triple_responsibility("u1", "u1", "u1", "u1").is_ok());
        assert!(ensure_triple_responsibility("u1", "u1", "u1", "u2").is_err());
        assert_eq!(hidden_forbidden().to_string(), "权限不足: 无权执行该审批动作");
    }
}
