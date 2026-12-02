//! 实例审批人绑定。定义审批人永久不变。

use entity_core::BaseModel;
use entity_macros::Entity;
use serde::{Deserialize, Serialize};

use super::AssigneeResolution;
use crate::error::RequiredText;
use crate::ids::{ApprovalInstanceAssigneeId, ApprovalProcessInstanceId};
use crate::model::types::{
    ApprovalAssigneeBindingSource, ModelError, ModelResult, NODE_KEY_MAX_LEN, base_model_at,
    normalize_required, validate_skip_reason,
};
use crate::model::{ApprovalParticipant, ParticipantId, Timestamp};

/// 实例内某个节点的冻结审批人或自动跳过事实。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct ApprovalInstanceAssignee {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 所属实例。
    pub process_instance_id: ApprovalProcessInstanceId,
    /// 实例内节点键。
    pub node_key: String,
    /// 冻结的定义审批人；跳过时为空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition_assignee_participant_id: Option<ParticipantId>,
    /// 当前及后续轮次的责任人，始终等于定义审批人。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_assignee_participant_id: Option<ParticipantId>,
    /// 同节点冻结的其他或签参与人。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_assignees: Vec<ApprovalParticipant>,
    /// 冻结绑定来源。
    pub assignment_source: ApprovalAssigneeBindingSource,
    /// 启动时冻结的动态来源依据。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<AssigneeResolution>,
    /// 启动时冻结的跳过原因。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip_reason: Option<String>,
    /// 保留的变更审计字段，运行时永久为空。
    pub changed_by: Option<ParticipantId>,
    /// 保留的变更时间字段，运行时永久为空。
    pub changed_at: Option<Timestamp>,
    /// 保留的变更原因字段，运行时永久为空。
    pub change_reason: Option<String>,
}

impl ApprovalInstanceAssignee {
    /// 用实例冻结的首位审批人和其他或签成员比对身份，供调用方校验参与范围，不读取当前负责人。
    pub fn has_participant(&self, id: &str) -> bool {
        self.current_assignee_participant_id.as_ref().is_some_and(|assignee| {
            assignee.as_str() == id
                || self.additional_assignees.iter().any(|item| item.participant_id.as_str() == id)
        })
    }

    /// 启动时为节点冻结实例绑定，以同一个定义审批人作为当前责任人，不写改派审计字段。
    /// 基本构造不带其他或签成员和动态来源，由启动引擎补齐；节点键非法或时间无法持久化时返回错误。
    pub fn from_definition(
        id: ApprovalInstanceAssigneeId,
        process_instance_id: ApprovalProcessInstanceId,
        node_key: impl Into<String>,
        definition_assignee: ParticipantId,
        at: Timestamp,
    ) -> ModelResult<Self> {
        Ok(Self {
            base: base_model_at(id.to_string(), at)?,
            process_instance_id,
            node_key: normalize_required(node_key, RequiredText::NODE_KEY, NODE_KEY_MAX_LEN)?,
            definition_assignee_participant_id: Some(definition_assignee.clone()),
            current_assignee_participant_id: Some(definition_assignee),
            additional_assignees: Vec::new(),
            assignment_source: ApprovalAssigneeBindingSource::Definition,
            resolution: None,
            skip_reason: None,
            changed_by: None,
            changed_at: None,
            change_reason: None,
        })
    }

    /// 冻结自动跳过的节点，不记录审批人或动态指派依据。
    pub fn auto_skipped(
        id: ApprovalInstanceAssigneeId,
        process_instance_id: ApprovalProcessInstanceId,
        node_key: impl Into<String>,
        reason: impl Into<String>,
        at: Timestamp,
    ) -> ModelResult<Self> {
        let reason = reason.into();
        let reason = validate_skip_reason(Some(&reason))?;
        Ok(Self {
            base: base_model_at(id.to_string(), at)?,
            process_instance_id,
            node_key: normalize_required(node_key, RequiredText::NODE_KEY, NODE_KEY_MAX_LEN)?,
            definition_assignee_participant_id: None,
            current_assignee_participant_id: None,
            additional_assignees: Vec::new(),
            assignment_source: ApprovalAssigneeBindingSource::AutoSkipped,
            resolution: None,
            skip_reason: Some(reason.to_string()),
            changed_by: None,
            changed_at: None,
            change_reason: None,
        })
    }

    /// 还原运行图或恢复审批人前确认指派或跳过事实未变，且没有历史改派审计值。
    pub fn ensure_unchanged_from_definition(&self) -> ModelResult<()> {
        let unchanged = match self.assignment_source {
            ApprovalAssigneeBindingSource::Definition => {
                self.definition_assignee_participant_id.is_some()
                    && self.current_assignee_participant_id == self.definition_assignee_participant_id
                    && self.skip_reason.is_none()
            },
            ApprovalAssigneeBindingSource::AutoSkipped => {
                self.definition_assignee_participant_id.is_none()
                    && self.current_assignee_participant_id.is_none()
                    && self.additional_assignees.is_empty()
                    && self.resolution.is_none()
                    && validate_skip_reason(self.skip_reason.as_deref()).is_ok()
            },
        };
        if !unchanged
            || self.changed_by.is_some()
            || self.changed_at.is_some()
            || self.change_reason.is_some()
        {
            return Err(ModelError::INSTANCE_BINDING_SNAPSHOT_CHANGED);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::ApprovalInstanceAssignee;
    use crate::ids::{ApprovalInstanceAssigneeId, ApprovalProcessInstanceId};
    use crate::model::types::{ApprovalAssigneeBindingSource, ModelError};
    use crate::model::{ParticipantId, Timestamp};

    fn binding() -> ApprovalInstanceAssignee {
        ApprovalInstanceAssignee::from_definition(
            ApprovalInstanceAssigneeId::new("a1"),
            ApprovalProcessInstanceId::new("inst"),
            "n1",
            ParticipantId::new("u1").unwrap(),
            Timestamp::from_unix_secs(1).unwrap(),
        )
        .unwrap()
    }

    // 确认新冻结绑定的当前责任人与定义一致，且没有应为空的历史改派信息。
    #[test]
    fn definition_binding_is_unchanged() {
        let assignee = binding();
        assert_eq!(assignee.assignment_source, ApprovalAssigneeBindingSource::Definition);
        assert_eq!(assignee.current_assignee_participant_id, assignee.definition_assignee_participant_id);
        assert!(assignee.changed_by.is_none());
        assert!(assignee.changed_at.is_none());
        assert!(assignee.change_reason.is_none());
        assert!(assignee.ensure_unchanged_from_definition().is_ok());
    }

    #[test]
    fn reads_legacy_string_ids_and_auto_skipped_bson() {
        let assigned = binding();
        let legacy = bson::serialize_to_document(&assigned).unwrap();
        assert_eq!(legacy.get_str("definition_assignee_participant_id").unwrap(), "u1");
        assert_eq!(legacy.get_str("current_assignee_participant_id").unwrap(), "u1");
        assert!(!legacy.contains_key("skip_reason"));
        let decoded: ApprovalInstanceAssignee = bson::deserialize_from_document(legacy).unwrap();
        assert_eq!(decoded, assigned);
        assert!(decoded.has_participant("u1"));
        decoded.ensure_unchanged_from_definition().unwrap();

        let skipped = ApprovalInstanceAssignee::auto_skipped(
            ApprovalInstanceAssigneeId::new("a2"),
            ApprovalProcessInstanceId::new("inst"),
            "n2",
            "没有适用的动态来源",
            Timestamp::from_unix_secs(1).unwrap(),
        )
        .unwrap();
        let mut document = bson::serialize_to_document(&skipped).unwrap();
        assert_eq!(document.get_str("assignment_source").unwrap(), "AUTO_SKIPPED");
        assert!(!document.contains_key("definition_assignee_participant_id"));
        assert!(!document.contains_key("current_assignee_participant_id"));
        let decoded: ApprovalInstanceAssignee = bson::deserialize_from_document(document.clone()).unwrap();
        assert_eq!(decoded, skipped);
        assert!(!decoded.has_participant("u1"));
        decoded.ensure_unchanged_from_definition().unwrap();

        document.insert("definition_assignee_participant_id", bson::Bson::Null);
        document.insert("current_assignee_participant_id", bson::Bson::Null);
        let decoded: ApprovalInstanceAssignee = bson::deserialize_from_document(document.clone()).unwrap();
        assert_eq!(decoded, skipped);

        document.insert("current_assignee_participant_id", "u1");
        let malformed: ApprovalInstanceAssignee = bson::deserialize_from_document(document).unwrap();
        assert!(malformed.ensure_unchanged_from_definition().is_err());
    }

    // 逐项改动当前责任人和保留审计字段，验证恢复前的冻结绑定校验不会放行漂移。
    #[test]
    fn changed_definition_binding_is_rejected() {
        let expected = Err(ModelError::InvalidStatus("实例审批人绑定必须保持定义快照不变"));

        let mut changed_current = binding();
        changed_current.current_assignee_participant_id = Some(ParticipantId::new("u2").unwrap());
        assert_eq!(changed_current.ensure_unchanged_from_definition(), expected);

        let mut changed_by = binding();
        changed_by.changed_by = Some(ParticipantId::new("operator").unwrap());
        assert_eq!(changed_by.ensure_unchanged_from_definition(), expected);

        let mut changed_at = binding();
        changed_at.changed_at = Some(Timestamp::from_unix_secs(2).unwrap());
        assert_eq!(changed_at.ensure_unchanged_from_definition(), expected);

        let mut changed_reason = binding();
        changed_reason.change_reason = Some("unexpected change".into());
        assert_eq!(changed_reason.ensure_unchanged_from_definition(), expected);
    }
}
