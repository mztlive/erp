//! 动态审批消费的人员来源端口，组合层实现业务来源、组织及账号读取。
use std::future::Future;

use bpm::model::{ApprovalParticipant, AssigneeResolution, ParticipantId};
use erp_core::common::time::Instant;
use persistence_core::Executor;

use crate::entity::document_registry::DocumentType;
use crate::service::approval::assignee_source::{AssigneeSource, MissingAssigneePolicy};
use crate::{Error, Result};

/// 本次动态节点解析使用的申请人、单据与缺失策略。
#[derive(Debug, Clone, Copy)]
pub struct ApproverResolutionContext<'a> {
    pub applicant: &'a str,
    pub document_type: DocumentType,
    pub subject_id: &'a str,
    pub missing_policy: Option<MissingAssigneePolicy>,
    pub fallback_user_id: Option<&'a str>,
}

/// 合格审批人，或节点依缺失策略自动跳过的原因。
pub enum DynamicResolutionOutcome {
    Resolved(ResolvedApprover),
    Skipped { reason: String },
}

/// 同一读取时点已验证账号、角色及审批权限的负责人。
pub struct ResolvedApprover {
    pub participant: ApprovalParticipant,
    pub resolution: AssigneeResolution,
}
impl ResolvedApprover {
    /// 从独立姓名和来源快照构造已校验的负责人。
    /// 姓名规范化后保持参与人与来源快照一致的负责人。
    ///
    /// 姓名为空或超过节点执行的字节限制时拒绝，不截断姓名或组织名称。
    ///
    /// 人员身份及解析快照；组织名称仅保留在 `source_name`。
    pub fn new(participant_id: ParticipantId, mut resolution: AssigneeResolution) -> Result<Self> {
        let participant = ApprovalParticipant::new(participant_id, resolution.participant_name)
            .map_err(|error| Error::ValidationError(error.to_string()))?;
        resolution.participant_name = participant.name.clone();
        Ok(Self { participant, resolution })
    }
}

/// 动态审批人窄接口，复用调用方事务。
pub trait ApproverDirectory {
    /// 按组织或单据来源解析合格审批人及依据；仅缺失策略允许时返回跳过。
    fn resolve(
        &self,
        context: ApproverResolutionContext<'_>,
        source: AssigneeSource,
        at: Instant,
        ex: &mut dyn Executor,
    ) -> impl Future<Output = Result<DynamicResolutionOutcome>> + Send;
}

#[cfg(test)]
mod tests {
    use bpm::Timestamp;

    use super::*;

    fn snapshot(name: &str, org_chars: usize) -> AssigneeResolution {
        AssigneeResolution {
            rule: "APPLICANT_TEAM_LEADER".into(),
            subject_id: "applicant".into(),
            source_id: "team".into(),
            source_name: "部".repeat(org_chars),
            assignment_id: "assignment".into(),
            participant_name: name.into(),
            resolved_at: Timestamp::from_unix_secs(1).unwrap(),
        }
    }
    #[test]
    fn resolved_name_keeps_full_organization_separate() {
        for org_chars in [40, 100] {
            let result =
                ResolvedApprover::new(ParticipantId::new("leader").unwrap(), snapshot(" 张三 ", org_chars))
                    .unwrap();
            assert_eq!(result.participant.name, "张三");
            assert_eq!(result.resolution.participant_name, "张三");
            assert_eq!(result.resolution.source_name, "部".repeat(org_chars));
        }
    }
    #[test]
    fn resolved_names_follow_execution_byte_limit() {
        for name in ["a".repeat(128), format!("{}ab", "人".repeat(42))] {
            assert!(
                ResolvedApprover::new(ParticipantId::new("leader").unwrap(), snapshot(&name, 100)).is_ok()
            );
        }

        for name in ["a".repeat(129), "人".repeat(43), " ".into()] {
            assert!(
                ResolvedApprover::new(ParticipantId::new("leader").unwrap(), snapshot(&name, 100)).is_err()
            );
        }
    }
}
