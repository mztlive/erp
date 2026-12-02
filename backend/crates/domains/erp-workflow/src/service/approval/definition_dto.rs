//! 审批流程定义写请求与目录/详情视图。
//!
//! 写请求使用 `deny_unknown_fields`，拒绝客户端提交节点键、类型、用途、连线或处理器。

use std::collections::{BTreeMap, HashSet};

use bpm::model::{ApprovalNodeDefinition, ApprovalParticipant, ModelError, ModelResult};
use bpm::{Error as BpmError, ParticipantId};
use serde::{Deserialize, Serialize};

use super::assignee_source::{AssigneeSource, MissingAssigneePolicy};
use crate::entity::approval_copy::ApprovalCopyRule;
use crate::entity::document_registry::DocumentType;
use crate::error::messages::approval as errors;

/// 草稿创建来源。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DraftSource {
    /// 创建无节点草稿。
    Empty,
    /// 从当前已发布定义复制节点。
    CurrentPublished,
}

impl DraftSource {
    /// 取得稳定代码。
    /// 返回 `EMPTY` 或 `CURRENT_PUBLISHED`。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "EMPTY",
            Self::CurrentPublished => "CURRENT_PUBLISHED",
        }
    }
}

/// 创建定义草稿请求。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CreateDefinitionDraftRequest {
    /// 固定单据类型。
    pub document_type: DocumentType,
    /// 管理名称。
    pub name: String,
    /// 空草稿或从当前发布复制。
    pub draft_source: DraftSource,
    /// 幂等键。
    pub idempotency_key: String,
}

/// 草稿节点写请求。只允许定位、名称、顺序和审批人指派配置。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DefinitionNodeRequest {
    /// 编辑已有节点时的主键；新增节点必须为空。
    #[serde(default)]
    pub node_id: Option<String>,
    /// 节点名称。
    pub node_name: String,
    /// 从 1 开始的展示顺序。
    pub display_order: u32,
    /// 指定审批人账号。
    #[serde(default)]
    pub assignee_user_id: String,
    /// 指派来源；旧请求默认指定人员。
    #[serde(default)]
    pub assignee_source: AssigneeSource,
    /// 同节点的其他或签审批人账号。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_assignee_user_ids: Vec<String>,
    /// 原采购单缺失时的策略；原采购负责人节点缺省时自动跳过。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_assignee_policy: Option<MissingAssigneePolicy>,
    /// 仅兜底人员策略使用的账号。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_assignee_user_id: Option<String>,
}

impl DefinitionNodeRequest {
    /// 以必填字段构造草稿节点写请求；编辑主键默认为空。
    /// 返回展示顺序为 1 的节点请求。
    ///
    /// `assignee_user_id`：指定审批人账号。
    pub fn new(node_name: String, assignee_user_id: String) -> Self {
        Self {
            node_id: None,
            node_name,
            display_order: 1,
            assignee_user_id,
            assignee_source: Default::default(),
            additional_assignee_user_ids: Vec::new(),
            missing_assignee_policy: None,
            fallback_assignee_user_id: None,
        }
    }

    /// 清洗客户端提交的节点文本，供命令摘要与 BPM 草稿构造共用。
    /// 本方法只清洗外部文本，不生成节点 ID，也不判断已有节点归属。
    ///
    /// 空白节点 ID 视为新建，名称与审批人已去除首尾空白。
    ///
    /// 名称为空/超长或审批人引用非法时返回模型错误。
    ///
    /// 就地规范化当前请求。
    pub fn prepare(mut self) -> ModelResult<Self> {
        self.node_id = self.node_id.map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        self.node_name = ApprovalNodeDefinition::normalize_name(self.node_name)?;

        if self.assignee_source == AssigneeSource::DocumentProcurementOwner {
            let policy = self.missing_assignee_policy.unwrap_or_default();
            self.missing_assignee_policy = Some(policy);
            self.fallback_assignee_user_id = match policy {
                MissingAssigneePolicy::AutoSkip => None,
                MissingAssigneePolicy::FallbackUser => {
                    let id = self.fallback_assignee_user_id.as_deref().unwrap_or_default().trim();
                    ParticipantId::new(id).map_err(|_| ModelError::InvalidField(errors::APPROVER_INVALID))?;
                    Some(id.to_owned())
                },
            };
        } else if self.missing_assignee_policy.is_some() || self.fallback_assignee_user_id.is_some() {
            return Err(ModelError::InvalidField(errors::PROCUREMENT_OWNER_MISSING));
        }

        if self.assignee_source != AssigneeSource::Specified {
            if !self.assignee_user_id.trim().is_empty() || !self.additional_assignee_user_ids.is_empty() {
                return Err(ModelError::InvalidField(errors::OWNER_APPROVAL_DISALLOWED));
            }
            self.assignee_user_id.clear();
            return Ok(self);
        }

        let assignee = self.assignee_user_id.trim().to_string();
        ParticipantId::new(assignee.clone()).map_err(|error| match error {
            BpmError::InvalidParticipantId(message) => ModelError::InvalidField(message),
            _ => ModelError::InvalidField(errors::ASSIGNEE_REQUIRED),
        })?;
        self.assignee_user_id = assignee;

        let mut seen = HashSet::from([self.assignee_user_id.clone()]);
        if self.additional_assignee_user_ids.len() > 49 {
            return Err(ModelError::InvalidField(errors::NODE_CONFIGURATION_INVALID_FIELD));
        }
        for id in &mut self.additional_assignee_user_ids {
            *id = id.trim().to_string();
            ParticipantId::new(id.clone())
                .map_err(|_| ModelError::InvalidField(errors::PREPARE_APPROVER_INVALID))?;
            if !seen.insert(id.clone()) {
                return Err(ModelError::InvalidField(errors::NODE_APPROVER_DISALLOWED));
            }
        }
        Ok(self)
    }
}

/// 整组替换草稿节点请求。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReplaceDefinitionNodesRequest {
    /// 完整抄送规则；旧客户端未提交时保留已有规则。
    #[serde(default)]
    pub copy_rules: Option<Vec<ApprovalCopyRule>>,
    /// 草稿定义主键。
    pub definition_id: String,
    /// 期望的定义锁版本。
    pub expected_definition_lock_version: u64,
    /// 有序节点。
    pub nodes: Vec<DefinitionNodeRequest>,
    /// 幂等键。
    pub idempotency_key: String,
}

/// 发布草稿请求。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PublishDefinitionRequest {
    /// 草稿定义主键。
    pub definition_id: String,
    /// 期望的定义锁版本。
    pub expected_definition_lock_version: u64,
    /// 幂等键。
    pub idempotency_key: String,
}

/// 退役已发布定义请求。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RetireDefinitionRequest {
    /// 已发布定义主键。
    pub definition_id: String,
    /// 期望的定义锁版本。
    pub expected_definition_lock_version: u64,
    /// 幂等键。
    pub idempotency_key: String,
}

/// 目录中的审批要求。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ApprovalRequirementView {
    /// 无需审批。
    NoApproval,
    /// 必须审批。
    ProcessRequired,
}

/// 目录配置状态。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DefinitionConfigurationStatus {
    /// 无审批类型。
    NotApplicable,
    /// 必须审批但没有可绑定的已发布定义。
    MissingConfiguration,
    /// 仅有活动草稿。
    Draft,
    /// 存在当前已发布定义。
    Published,
}

/// 当前用户对某类型允许的定义管理动作。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DefinitionAllowedAction {
    /// 创建草稿。
    CreateDraft,
    /// 替换草稿节点。
    ReplaceNodes,
    /// 发布草稿。
    Publish,
    /// 退役已发布定义。
    Retire,
}

/// 固定单据类型目录行。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DefinitionCatalogItem {
    /// 固定单据类型。
    pub document_type: DocumentType,
    /// 中文单据类型名称。
    pub document_type_label: String,
    /// 审批要求。
    pub approval_requirement: ApprovalRequirementView,
    /// 当前发布业务版本。
    pub published_version: Option<u32>,
    /// 活动草稿业务版本。
    pub draft_version: Option<u32>,
    /// 配置状态。
    pub configuration_status: DefinitionConfigurationStatus,
    /// 当前用户允许的动作。
    pub allowed_actions: Vec<DefinitionAllowedAction>,
}

/// 历史版本摘要。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DefinitionVersionItem {
    /// 定义主键。
    pub definition_id: String,
    /// 业务版本。
    pub definition_version: u32,
    /// 定义状态。
    pub status: String,
    /// 管理名称。
    pub name: String,
    /// 锁版本。
    pub definition_lock_version: u64,
}

/// 定义节点详情。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DefinitionNodeView {
    /// 节点主键。
    pub node_id: String,
    /// 服务端生成的节点键。
    pub node_key: String,
    /// 节点名称。
    pub node_name: String,
    /// 固定为 `USER_APPROVAL`。
    pub node_type: String,
    /// 服务端保持的用途。
    pub node_purpose: Option<String>,
    /// 展示顺序。
    pub display_order: u32,
    /// 指定审批人。
    pub assignee_user_id: String,
    pub assignee_source: AssigneeSource,
    /// 审批人显示名快照。
    pub assignee_name_snapshot: String,
    /// 同节点其他参与人的姓名快照。
    pub additional_assignees: Vec<ApprovalParticipant>,
    /// 原采购单缺失时的处理策略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_assignee_policy: Option<MissingAssigneePolicy>,
    /// 兜底审批人账号。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_assignee_user_id: Option<String>,
    /// 冻结的兜底审批人显示名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_assignee_name_snapshot: Option<String>,
}

/// 定义详情。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DefinitionDetailView {
    #[serde(default)]
    pub copy_recipient_names: BTreeMap<String, String>,
    /// 随定义版本冻结的抄送规则。
    #[serde(default)]
    pub copy_rules: Vec<ApprovalCopyRule>,
    /// 定义主键。
    pub definition_id: String,
    /// 固定单据类型。
    pub document_type: DocumentType,
    /// 中文单据类型名称。
    pub document_type_label: String,
    /// 管理名称。
    pub name: String,
    /// 业务版本。
    pub definition_version: u32,
    /// 定义状态。
    pub status: String,
    /// 入口节点键。
    pub entry_node_key: String,
    /// 锁版本。
    pub definition_lock_version: u64,
    /// 按展示顺序排列的节点。
    pub nodes: Vec<DefinitionNodeView>,
    /// 草稿创建人。
    pub created_by: String,
    /// 发布人。
    pub published_by: Option<String>,
    /// 发布时间。
    pub published_at: Option<i64>,
    /// 退役人。
    pub retired_by: Option<String>,
    /// 退役时间。
    pub retired_at: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // 验证：未知字段、连线、角色池、resolver、action、终点和处理器必须被拒绝。
    #[test]
    fn write_requests_deny_unknown_fields() {
        let draft = serde_json::from_str::<CreateDefinitionDraftRequest>(
            r#"{"document_type":"stock_adjustment","name":"库存","draft_source":"EMPTY","idempotency_key":"k1"}"#,
        )
        .expect("合法草稿请求应通过");
        assert_eq!(draft.draft_source, DraftSource::Empty);
        let copied = serde_json::from_str::<CreateDefinitionDraftRequest>(
            r#"{"document_type":"stock_adjustment","name":"库存","draft_source":"CURRENT_PUBLISHED","idempotency_key":"k1"}"#,
        )
        .expect("从当前发布复制的合法请求应通过");
        assert_eq!(copied.draft_source, DraftSource::CurrentPublished);

        assert!(serde_json::from_str::<CreateDefinitionDraftRequest>(
            r#"{"document_type":"stock_adjustment","name":"库存","draft_source":"UNKNOWN","idempotency_key":"k1"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<CreateDefinitionDraftRequest>(
            r#"{"document_type":"stock_adjustment","name":"库存","draft_source":"EMPTY","idempotency_key":"k1","extra":true}"#
        )
        .is_err());

        assert!(
            serde_json::from_str::<DefinitionNodeRequest>(
                r#"{"node_name":"仓储","display_order":1,"assignee_user_id":"u1","node_key":"client"}"#
            )
            .is_err()
        );
        assert!(serde_json::from_str::<DefinitionNodeRequest>(
            r#"{"node_name":"仓储","display_order":1,"assignee_user_id":"u1","node_type":"USER_APPROVAL"}"#
        )
        .is_err());
        assert!(
            serde_json::from_str::<DefinitionNodeRequest>(
                r#"{"node_name":"仓储","display_order":1,"assignee_user_id":"u1","node_purpose":"X"}"#
            )
            .is_err()
        );

        let replace = serde_json::from_str::<ReplaceDefinitionNodesRequest>(
            r#"{"definition_id":"d1","expected_definition_lock_version":1,"nodes":[],"idempotency_key":"replace-1"}"#,
        )
        .expect("替换请求必须携带幂等键");
        assert_eq!(replace.idempotency_key, "replace-1");
        assert!(serde_json::from_str::<ReplaceDefinitionNodesRequest>(
            r#"{"definition_id":"d1","expected_definition_lock_version":1,"nodes":[],"idempotency_key":"k1","transitions":[]}"#
        )
        .is_err());
        assert!(serde_json::from_str::<ReplaceDefinitionNodesRequest>(
            r#"{"definition_id":"d1","expected_definition_lock_version":1,"nodes":[],"idempotency_key":"k1","resolver":"x"}"#
        )
        .is_err());

        assert!(
            serde_json::from_str::<DefinitionNodeRequest>(
                r#"{"node_name":"仓储","display_order":1,"assignee_user_id":"u1","pool":"yes"}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<DefinitionNodeRequest>(
                r#"{"node_name":"仓储","display_order":1,"assignee_user_id":"u1","handler":"x"}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<DefinitionNodeRequest>(
                r#"{"node_name":"仓储","display_order":1,"assignee_user_id":"u1","resolver":"x"}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<DefinitionNodeRequest>(
                r#"{"node_name":"仓储","display_order":1,"assignee_user_id":"u1","action":"APPROVE"}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<DefinitionNodeRequest>(
                r#"{"node_name":"仓储","display_order":1,"assignee_user_id":"u1","terminal":true}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<DefinitionNodeRequest>(
                r#"{"node_name":"仓储","display_order":1,"assignee_user_id":"u1","role":"approver"}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<DefinitionNodeRequest>(
                r#"{"node_name":"仓储","display_order":1,"assignee_user_id":"u1","candidate_pool":[]}"#
            )
            .is_err()
        );

        assert!(serde_json::from_str::<PublishDefinitionRequest>(
            r#"{"definition_id":"d1","expected_definition_lock_version":1,"idempotency_key":"k1","extra":true}"#
        )
        .is_err());
        assert!(serde_json::from_str::<RetireDefinitionRequest>(
            r#"{"definition_id":"d1","expected_definition_lock_version":1,"idempotency_key":"k1","force":true}"#
        )
        .is_err());
    }

    // 验证：编辑已有节点时 `node_id` 可选。
    #[test]
    fn node_id_is_optional_for_new_nodes() {
        let node: DefinitionNodeRequest =
            serde_json::from_str(r#"{"node_name":"仓储复核","display_order":1,"assignee_user_id":"user-1"}"#)
                .expect("新增节点不必提交 node_id");
        assert!(node.node_id.is_none());
        let existing: DefinitionNodeRequest = serde_json::from_str(
            r#"{"node_id":"n1","node_name":"仓储复核","display_order":1,"assignee_user_id":"user-1"}"#,
        )
        .expect("编辑节点可带 node_id");
        assert_eq!(existing.node_id.as_deref(), Some("n1"));
    }

    // 验证：DTO prepare 清洗外部文本：空白 ID 视为新建，名称与审批人去空白。
    #[test]
    fn node_request_prepare_trims_external_text() {
        let prepared = DefinitionNodeRequest {
            assignee_source: Default::default(),
            additional_assignee_user_ids: Vec::new(),
            missing_assignee_policy: None,
            fallback_assignee_user_id: None,
            node_id: Some("  node-1  ".to_string()),
            node_name: " 仓储复核 ".to_string(),
            display_order: 1,
            assignee_user_id: " u1 ".to_string(),
        }
        .prepare()
        .expect("合法节点应可清洗");
        assert_eq!(prepared.node_id.as_deref(), Some("node-1"));
        assert_eq!(prepared.node_name, "仓储复核");
        assert_eq!(prepared.assignee_user_id, "u1");

        let blank_id = DefinitionNodeRequest {
            assignee_source: Default::default(),
            additional_assignee_user_ids: Vec::new(),
            missing_assignee_policy: None,
            fallback_assignee_user_id: None,
            node_id: Some("   ".to_string()),
            node_name: "财务".to_string(),
            display_order: 2,
            assignee_user_id: "u2".to_string(),
        }
        .prepare()
        .expect("空白节点 ID 视为新建");
        assert!(blank_id.node_id.is_none());

        assert!(
            DefinitionNodeRequest {
                assignee_source: Default::default(),
                additional_assignee_user_ids: Vec::new(),
                missing_assignee_policy: None,
                fallback_assignee_user_id: None,
                node_id: None,
                node_name: "   ".to_string(),
                display_order: 1,
                assignee_user_id: "u1".to_string(),
            }
            .prepare()
            .is_err()
        );
        assert!(
            DefinitionNodeRequest {
                assignee_source: Default::default(),
                additional_assignee_user_ids: Vec::new(),
                missing_assignee_policy: None,
                fallback_assignee_user_id: None,
                node_id: None,
                node_name: "仓储".to_string(),
                display_order: 1,
                assignee_user_id: "  ".to_string(),
            }
            .prepare()
            .is_err()
        );
    }

    #[test]
    fn procurement_source_defaults_to_auto_skip_and_clears_fallback() {
        let request: DefinitionNodeRequest = serde_json::from_value(serde_json::json!({
            "node_name": "采购审批",
            "display_order": 1,
            "assignee_source": "DOCUMENT_PROCUREMENT_OWNER",
            "fallback_assignee_user_id": "unused"
        }))
        .unwrap();
        assert_eq!(request.assignee_source.rule(), Some("DOCUMENT_PROCUREMENT_OWNER"));
        let default = request.clone().prepare().unwrap();
        assert_eq!(default.missing_assignee_policy, Some(MissingAssigneePolicy::AutoSkip));
        assert!(default.fallback_assignee_user_id.is_none());

        let mut explicit = request;
        explicit.missing_assignee_policy = Some(MissingAssigneePolicy::AutoSkip);
        assert_eq!(explicit.prepare().unwrap(), default);
        let encoded = serde_json::to_value(default).unwrap();
        assert_eq!(encoded["missing_assignee_policy"], "AUTO_SKIP");
        assert!(encoded.get("fallback_assignee_user_id").is_none());
    }

    #[test]
    fn procurement_fallback_requires_a_valid_normalized_account() {
        let mut request: DefinitionNodeRequest = serde_json::from_value(serde_json::json!({
            "node_name": "采购审批",
            "display_order": 1,
            "assignee_source": "DOCUMENT_PROCUREMENT_OWNER",
            "missing_assignee_policy": "FALLBACK_USER",
            "fallback_assignee_user_id": " fallback "
        }))
        .unwrap();
        assert_eq!(request.clone().prepare().unwrap().fallback_assignee_user_id.as_deref(), Some("fallback"));
        for id in [None, Some("  ".into()), Some("a".repeat(1024))] {
            request.fallback_assignee_user_id = id;
            assert!(request.clone().prepare().is_err());
        }
        request.fallback_assignee_user_id = Some("fallback".into());
        request.assignee_user_id = "another-approver".into();
        assert!(request.prepare().is_err());
    }

    #[test]
    fn other_sources_reject_procurement_fallback_fields() {
        for source in [
            AssigneeSource::Specified,
            AssigneeSource::ApplicantTeamLeader,
            AssigneeSource::ApplicantDepartmentLeader,
        ] {
            let assignee = if source == AssigneeSource::Specified { "approver" } else { "" };
            let mut request = DefinitionNodeRequest::new("审批".into(), assignee.into());
            request.assignee_source = source;
            assert!(request.clone().prepare().is_ok());
            request.missing_assignee_policy = Some(MissingAssigneePolicy::AutoSkip);
            assert!(request.clone().prepare().is_err());
            request.missing_assignee_policy = None;
            request.fallback_assignee_user_id = Some("fallback".into());
            assert!(request.prepare().is_err());
        }
    }

    #[test]
    fn or_sign_request_normalizes_members_and_rejects_duplicates() {
        let mut request = DefinitionNodeRequest::new("复核".into(), "u1".into());
        request.additional_assignee_user_ids = vec![" u2 ".into(), "u3".into()];
        assert_eq!(request.clone().prepare().unwrap().additional_assignee_user_ids, ["u2", "u3"]);
        request.additional_assignee_user_ids.push("u1".into());
        assert!(request.prepare().is_err());

        let old: DefinitionNodeRequest =
            serde_json::from_str(r#"{"node_name":"复核","display_order":1,"assignee_user_id":"u1"}"#)
                .unwrap();
        assert!(old.additional_assignee_user_ids.is_empty());
        let mut empty = old.clone();
        empty.additional_assignee_user_ids = vec![" ".into()];
        assert!(empty.prepare().is_err());
        let mut too_many = old;
        too_many.additional_assignee_user_ids = (0..50).map(|i| format!("other{i}")).collect();
        assert!(too_many.prepare().is_err());
    }
}
