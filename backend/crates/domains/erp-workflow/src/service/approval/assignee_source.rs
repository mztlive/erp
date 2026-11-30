//! 审批人来源与缺失时的处理策略。
use serde::{Deserialize, Serialize};

use crate::entity::document_registry::DocumentType;
use crate::{Error, Result};

/// 定义阶段的审批人来源，人员列表仅用于指定人员。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AssigneeSource {
    #[default]
    Specified,
    ApplicantTeamLeader,
    ApplicantDepartmentLeader,
    DocumentProcurementOwner,
}
impl AssigneeSource {
    /// 返回写入 BPM 的不透明规则键。
    /// 指定人员为空，负责人来源返回稳定键。
    pub fn rule(self) -> Option<&'static str> {
        match self {
            Self::Specified => None,
            Self::ApplicantTeamLeader => Some("APPLICANT_TEAM_LEADER"),
            Self::ApplicantDepartmentLeader => Some("APPLICANT_DEPARTMENT_LEADER"),
            Self::DocumentProcurementOwner => Some("DOCUMENT_PROCUREMENT_OWNER"),
        }
    }
    /// 从持久化规则读取受支持来源。
    /// 返回对应来源。
    ///
    /// 未知规则失败关闭。
    ///
    /// `rule` 为定义规则。
    pub fn from_rule(rule: Option<&str>) -> Result<Self> {
        match rule {
            None => Ok(Self::Specified),
            Some("APPLICANT_TEAM_LEADER") => Ok(Self::ApplicantTeamLeader),
            Some("APPLICANT_DEPARTMENT_LEADER") => Ok(Self::ApplicantDepartmentLeader),
            Some("DOCUMENT_PROCUREMENT_OWNER") => Ok(Self::DocumentProcurementOwner),
            _ => Err(Error::ValidationError("审批人来源不受支持，请检查流程配置".into())),
        }
    }
    /// 返回配置阶段可读标签。
    /// 中文来源标签。
    pub fn label(self) -> &'static str {
        match self {
            Self::Specified => "指定人员",
            Self::ApplicantTeamLeader => "申请人的团队负责人",
            Self::ApplicantDepartmentLeader => "申请人的部门负责人",
            Self::DocumentProcurementOwner => "单据原采购负责人",
        }
    }

    /// 原采购负责人来源仅适用于销售售后单。
    pub fn is_supported_for(self, doc_type: DocumentType) -> bool {
        self != Self::DocumentProcurementOwner || doc_type == DocumentType::SalesReturnCase
    }
}

/// 销售售后单没有原采购单时的审批人处理策略。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MissingAssigneePolicy {
    #[default]
    AutoSkip,
    FallbackUser,
}

impl MissingAssigneePolicy {
    /// 返回写入 BPM 与命令摘要的稳定键。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AutoSkip => "AUTO_SKIP",
            Self::FallbackUser => "FALLBACK_USER",
        }
    }

    /// 从定义存储读取策略，拒绝未知键。
    pub fn from_rule(rule: Option<&str>) -> Result<Option<Self>> {
        match rule {
            None => Ok(None),
            Some("AUTO_SKIP") => Ok(Some(Self::AutoSkip)),
            Some("FALLBACK_USER") => Ok(Some(Self::FallbackUser)),
            _ => Err(Error::ValidationError("审批人缺失策略不受支持，请检查流程配置".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::approval::definition_dto::DefinitionNodeRequest;
    #[test]
    fn dynamic_requests_do_not_require_or_accept_named_people() {
        let request: DefinitionNodeRequest = serde_json::from_value(serde_json::json!({
            "node_name": "团队审核", "display_order": 1, "assignee_source": "APPLICANT_TEAM_LEADER"
        }))
        .unwrap();
        assert!(request.clone().prepare().is_ok());

        let mut mixed = request.clone();
        mixed.assignee_user_id = "u1".into();
        assert!(mixed.prepare().is_err());
        let mut mixed = request;
        mixed.additional_assignee_user_ids.push("u2".into());
        assert!(mixed.prepare().is_err());

        let old: DefinitionNodeRequest = serde_json::from_value(serde_json::json!({
            "node_name": "指定审核", "display_order": 1, "assignee_user_id": "u1"
        }))
        .unwrap();
        assert_eq!(old.prepare().unwrap().assignee_source, AssigneeSource::Specified);
        assert!(AssigneeSource::from_rule(Some("UNKNOWN")).is_err());
    }
}
