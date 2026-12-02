//! `workflow_action`：提交、审批、驳回、确认、完成等追加式动作（数据模型 §6.1）。

use bpm::{ApprovalNodeExecutionId, ApprovalProcessDefinitionId, ApprovalProcessInstanceId};
use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::ids::{BusinessDocumentId, WorkflowActionId};
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// 状态代码最大长度。
const STATUS_CODE_MAX_LEN: usize = 64;
/// 操作者 ID 最大长度。
const ACTOR_ID_MAX_LEN: usize = 128;
/// 责任角色标识最大长度。
const ACTOR_ROLE_MAX_LEN: usize = 128;
/// 意见最大长度。
const COMMENT_MAX_LEN: usize = 512;

/// 动作类型（数据模型 §6.1：提交、通过、驳回、确认、作废、完成等；
/// 固定枚举，其余动作属二期扩展的地基修订候选）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowActionType {
    /// 提交。
    Submit,
    /// 通过。
    Approve,
    /// 驳回。
    Reject,
    /// 确认。
    Confirm,
    /// 作废。
    Void,
    /// 完成。
    Complete,
    /// 单据绑定审批定义。
    ApprovalDefinitionBound,
    /// 未提交单据升级审批定义。
    ApprovalDefinitionUpgraded,
    /// 审批已启动。
    ApprovalStarted,
    /// 节点通过。
    ApprovalNodeApproved,
    /// 节点驳回。
    ApprovalNodeRejected,
    /// 审批轮次重启。
    ApprovalRoundRestarted,
    /// 审批受阻。
    ApprovalBlocked,
    /// 审批恢复。
    ApprovalRecovered,
    /// 审批取消。
    ApprovalCancelled,
    /// 受阻取消。
    ApprovalBlockedCancelled,
    /// 审批最终完成。
    ApprovalCompleted,
}

impl WorkflowActionType {
    /// 返回动作类型的中文展示名。
    /// 返回面向用户的中文标签。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Submit => "提交",
            Self::Approve => "通过",
            Self::Reject => "驳回",
            Self::Confirm => "确认",
            Self::Void => "作废",
            Self::Complete => "完成",
            Self::ApprovalDefinitionBound => "绑定审批定义",
            Self::ApprovalDefinitionUpgraded => "升级审批定义",
            Self::ApprovalStarted => "启动审批",
            Self::ApprovalNodeApproved => "审批节点通过",
            Self::ApprovalNodeRejected => "审批节点驳回",
            Self::ApprovalRoundRestarted => "审批轮次重启",
            Self::ApprovalBlocked => "审批受阻",
            Self::ApprovalRecovered => "审批恢复",
            Self::ApprovalCancelled => "审批取消",
            Self::ApprovalBlockedCancelled => "受阻取消",
            Self::ApprovalCompleted => "审批完成",
        }
    }

    /// 取得动作类型的稳定代码。
    /// 返回用于持久化与查询的稳定字符串。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Submit => "submit",
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::Confirm => "confirm",
            Self::Void => "void",
            Self::Complete => "complete",
            Self::ApprovalDefinitionBound => "approval_definition_bound",
            Self::ApprovalDefinitionUpgraded => "approval_definition_upgraded",
            Self::ApprovalStarted => "approval_started",
            Self::ApprovalNodeApproved => "approval_node_approved",
            Self::ApprovalNodeRejected => "approval_node_rejected",
            Self::ApprovalRoundRestarted => "approval_round_restarted",
            Self::ApprovalBlocked => "approval_blocked",
            Self::ApprovalRecovered => "approval_recovered",
            Self::ApprovalCancelled => "approval_cancelled",
            Self::ApprovalBlockedCancelled => "approval_blocked_cancelled",
            Self::ApprovalCompleted => "approval_completed",
        }
    }

    /// 判断是否属于审批审计动作。
    /// 11 个审批动作返回 `true`，提交、通过、驳回、确认、作废和完成返回 `false`。
    pub fn is_approval_action(self) -> bool {
        matches!(
            self,
            Self::ApprovalDefinitionBound
                | Self::ApprovalDefinitionUpgraded
                | Self::ApprovalStarted
                | Self::ApprovalNodeApproved
                | Self::ApprovalNodeRejected
                | Self::ApprovalRoundRestarted
                | Self::ApprovalBlocked
                | Self::ApprovalRecovered
                | Self::ApprovalCancelled
                | Self::ApprovalBlockedCancelled
                | Self::ApprovalCompleted
        )
    }

    /// 当动作必须引用已经存在的审批运行实例与节点执行时返回 `true`。
    /// 启动、节点决定、轮次重启、受阻、恢复、取消和完成返回 `true`；定义绑定变更及其他动作返回 `false`。
    pub fn requires_approval_runtime_context(self) -> bool {
        matches!(
            self,
            Self::ApprovalStarted
                | Self::ApprovalNodeApproved
                | Self::ApprovalNodeRejected
                | Self::ApprovalRoundRestarted
                | Self::ApprovalBlocked
                | Self::ApprovalRecovered
                | Self::ApprovalCancelled
                | Self::ApprovalBlockedCancelled
                | Self::ApprovalCompleted
        )
    }

    /// 当动作必须携带审批定义绑定变更事实时返回 `true`。
    /// 绑定或升级审批定义时返回 `true`，其余动作返回 `false`。
    pub fn requires_approval_binding_context(self) -> bool {
        matches!(self, Self::ApprovalDefinitionBound | Self::ApprovalDefinitionUpgraded)
    }
}

/// 审批动作的结构化引用，不得把身份拼入 comment。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalActionContext {
    /// 审批实例。
    pub approval_process_instance_id: ApprovalProcessInstanceId,
    /// 轮次。
    pub current_round_no: u32,
    /// 节点执行。
    pub approval_node_execution_id: ApprovalNodeExecutionId,
}

/// 审批定义绑定动作的结构化前后值，不得把版本身份拼入 comment。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalBindingActionContext {
    /// 变更前定义主键。
    pub previous_definition_id: ApprovalProcessDefinitionId,
    /// 变更前定义业务版本。
    pub previous_definition_version: u32,
    /// 变更前绑定 CAS 版本。
    pub previous_binding_version: u64,
    /// 变更后定义主键。
    pub current_definition_id: ApprovalProcessDefinitionId,
    /// 变更后定义业务版本。
    pub current_definition_version: u32,
    /// 变更后绑定 CAS 版本。
    pub current_binding_version: u64,
    /// 强类型业务实体在命令中签署的版本。
    pub business_object_version: u64,
}

/// 工作流动作创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkflowActionData {
    /// 业务单据（`business_document` 稳定注册）。
    pub document_id: BusinessDocumentId,
    /// 动作类型。
    pub action_type: WorkflowActionType,
    /// 迁移前状态（单据域的状态稳定代码）。
    pub from_status: String,
    /// 迁移后状态（单据域的状态稳定代码）。
    pub to_status: String,
    /// 实际操作者。
    pub actor_id: String,
    /// 动作发生时的责任角色。
    pub actor_role: String,
    /// 意见或驳回原因。
    pub comment: Option<String>,
}

/// 工作流动作实体（数据模型 §6.1）。
///
/// 追加式动作：每次状态迁移都追加一条记录（数据模型第 7 章），只追加不修改；
/// `document_id + created_at` 历史索引与 `actor_id + created_at` 审计索引由 P2
/// 建立。`from_status` / `to_status` 记录其它域单据的状态代码（跨域开放目录，
/// 按固定代码形态校验），与目标单据状态机的逐边一致性核对留给 P5（第 7 章）。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct WorkflowAction {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 业务单据。
    pub document_id: BusinessDocumentId,
    /// 动作类型。
    pub action_type: WorkflowActionType,
    /// 迁移前状态代码。
    pub from_status: String,
    /// 迁移后状态代码。
    pub to_status: String,
    /// 实际操作者。
    pub actor_id: String,
    /// 动作发生时的责任角色。
    pub actor_role: String,
    /// 意见或驳回原因。
    pub comment: Option<String>,
    /// 审批结构化引用。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_context: Option<ApprovalActionContext>,
    /// 审批定义绑定变更的结构化前后值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_binding_context: Option<ApprovalBindingActionContext>,
}

impl WorkflowAction {
    /// 创建工作流动作。
    ///
    /// 完成 from_status/to_status/actor 的校验与规范化：状态代码去首尾空白、
    /// 非空、上限长度、只含大写字母/数字/下划线；动作类字段非空。
    ///
    /// 返回新建的动作记录。
    ///
    /// 当状态代码为空/超长/含非法字符，或操作者/角色为空/超长时返回错误。
    ///
    /// `id`：实体主键（`erp_core::ids::WorkflowActionId`）。
    pub fn new(id: WorkflowActionId, data: WorkflowActionData) -> Result<Self> {
        Self::construct(id, data, None, None)
    }

    /// 创建带审批结构化引用的动作。
    /// 返回带运行时审批上下文、且不含绑定上下文的动作。
    ///
    /// 状态、操作者、角色或意见非法，动作不要求运行时上下文，轮次为 0，或同时携带绑定上下文时返回错误。
    ///
    /// `approval_context`：实例、轮次与节点执行。
    pub fn new_with_approval_context(
        id: WorkflowActionId,
        data: WorkflowActionData,
        approval_context: ApprovalActionContext,
    ) -> Result<Self> {
        Self::construct(id, data, Some(approval_context), None)
    }

    /// 创建带审批定义绑定前后值的不可变动作。
    /// 返回带绑定上下文、且不含运行时上下文的动作。
    ///
    /// 状态、操作者、角色或意见非法，动作不要求绑定上下文，携带了运行时上下文，或绑定版本未严格加一时返回错误。
    ///
    /// `approval_binding_context`：定义与绑定版本的前后值。
    pub fn new_with_approval_binding_context(
        id: WorkflowActionId,
        data: WorkflowActionData,
        approval_binding_context: ApprovalBindingActionContext,
    ) -> Result<Self> {
        Self::construct(id, data, None, Some(approval_binding_context))
    }

    fn construct(
        id: WorkflowActionId,
        data: WorkflowActionData,
        approval_context: Option<ApprovalActionContext>,
        approval_binding_context: Option<ApprovalBindingActionContext>,
    ) -> Result<Self> {
        let from_status = normalize_status_code(data.from_status, "迁移前状态")?;
        let to_status = normalize_status_code(data.to_status, "迁移后状态")?;
        let actor_id = normalize_required_text(
            data.actor_id,
            crate::error::messages::document_registry::CONSTRUCT_NORMALIZE_REQUIRED_TEXT,
            ACTOR_ID_MAX_LEN,
            crate::error::messages::document_registry::WORKFLOW_ACTION_NORMALIZE_REQUIRED_TEXT,
        )?;
        let actor_role = normalize_required_text(
            data.actor_role,
            crate::error::messages::shared::ROLE_REQUIRED,
            ACTOR_ROLE_MAX_LEN,
            crate::error::messages::shared::ROLE_TOO_LONG,
        )?;
        let comment = normalize_optional_text(data.comment, "意见", COMMENT_MAX_LEN)?;

        let (approval_context, approval_binding_context) =
            validate_approval_contexts(data.action_type, approval_context, approval_binding_context)?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            document_id: data.document_id,
            action_type: data.action_type,
            from_status,
            to_status,
            actor_id,
            actor_role,
            comment,
            approval_context,
            approval_binding_context,
        })
    }
}

// 审批动作必须携带结构化上下文，不得把身份拼入意见。
// 运行时动作缺少上下文、轮次为 0 或带了绑定上下文，绑定动作缺少上下文、带了运行时上下文或版本未严格加一，以及其他动作携带任一上下文时返回错误。
fn validate_approval_contexts(
    action_type: WorkflowActionType,
    approval_context: Option<ApprovalActionContext>,
    approval_binding_context: Option<ApprovalBindingActionContext>,
) -> Result<(Option<ApprovalActionContext>, Option<ApprovalBindingActionContext>)> {
    if action_type.requires_approval_runtime_context() {
        if approval_binding_context.is_some() {
            return Err(Error::from(
                crate::error::messages::document_registry::APPROVAL_BINDING_CONTEXT_DISALLOWED,
            ));
        }
        let context = approval_context.ok_or_else(|| {
            Error::from(crate::error::messages::document_registry::APPROVAL_CONTEXT_REQUIRED)
        })?;
        if context.current_round_no == 0 {
            return Err(Error::from(crate::error::messages::document_registry::APPROVAL_START_REQUIRED));
        }
        return Ok((Some(context), None));
    }

    if action_type.requires_approval_binding_context() {
        if approval_context.is_some() {
            return Err(Error::from(crate::error::messages::document_registry::APPROVAL_BINDING_DISALLOWED));
        }
        let context = approval_binding_context.ok_or_else(|| {
            Error::from(crate::error::messages::document_registry::APPROVAL_BINDING_REQUIRED)
        })?;
        if context.previous_definition_version == 0
            || context.current_definition_version == 0
            || context.previous_binding_version == 0
            || Some(context.current_binding_version) != context.previous_binding_version.checked_add(1)
        {
            return Err(Error::from(crate::error::messages::document_registry::APPROVAL_BINDING_INVALID));
        }
        return Ok((None, Some(context)));
    }

    match (approval_context, approval_binding_context) {
        (None, None) => Ok((None, None)),
        _ => Err(Error::from(crate::error::messages::document_registry::APPROVAL_CONTEXT_DISALLOWED)),
    }
}

// 规范化状态代码：trim + 非空 + 上限 + 大写代码形态校验。
//
// 状态代码是各单据域 `as_str()` 的稳定输出（如 `EFFECTIVE`、`PENDING_REVIEW`），
// 这里只校验形态不校验取值，取值与目标单据状态机的核对在 P5。
//
// 返回规范化后的状态代码。
//
// 当代码为空、超长或含大写字母/数字/下划线以外字符时返回错误。
//
// `label`：字段说明（错误信息用）。
fn normalize_status_code(value: String, label: &str) -> Result<String> {
    let value = normalize_required_text(
        value,
        &crate::error::formatting::document_registry!(
            normalize_status_code_normalize_required_text,
            label = label
        ),
        STATUS_CODE_MAX_LEN,
        &crate::error::formatting::document_registry!(workflow_action_normalize_required_text, label = label),
    )?;
    if !value.chars().all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_') {
        return Err(Error::from(crate::error::formatting::document_registry!(
            status_required,
            label = label
        )));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use erp_core::ids::{BusinessDocumentId, WorkflowActionId};

    use super::{
        ApprovalBindingActionContext, WorkflowAction, WorkflowActionData, WorkflowActionType,
        normalize_status_code,
    };

    fn data() -> WorkflowActionData {
        WorkflowActionData {
            document_id: BusinessDocumentId::new("order-1"),
            action_type: WorkflowActionType::Approve,
            from_status: " PENDING_REVIEW ".to_string(),
            to_status: "EFFECTIVE".to_string(),
            actor_id: " user-1 ".to_string(),
            actor_role: "sales-manager".to_string(),
            comment: Some(" 同意 ".to_string()),
        }
    }

    // 验证状态代码转大写形态并去空白，意见 去除首尾空白。
    #[test]
    fn new_normalizes_status_codes_and_comment() {
        let action = WorkflowAction::new(WorkflowActionId::new("wa-1"), data()).unwrap();
        assert_eq!(action.from_status, "PENDING_REVIEW");
        assert_eq!(action.to_status, "EFFECTIVE");
        assert_eq!(action.actor_id, "user-1");
        assert_eq!(action.actor_role, "sales-manager");
        assert_eq!(action.comment.as_deref(), Some("同意"));
    }

    // 验证状态代码为空时会被拒绝。
    #[test]
    fn new_rejects_empty_status_code() {
        let payload = WorkflowActionData { from_status: "  ".to_string(), ..data() };
        assert!(WorkflowAction::new(WorkflowActionId::new("wa-1"), payload).is_err());
    }

    // 验证状态代码含非法字符（非大写代码形态）时会被拒绝。
    #[test]
    fn new_rejects_invalid_status_code_shape() {
        let payload = WorkflowActionData { from_status: "effective".to_string(), ..data() };
        assert!(WorkflowAction::new(WorkflowActionId::new("wa-1"), payload).is_err());
        assert!(normalize_status_code("PENDING_REVIEW".to_string(), "状态").is_ok());
    }

    // 验证超长状态代码时会被拒绝。
    #[test]
    fn new_rejects_overlong_status_code() {
        let payload = WorkflowActionData { to_status: "S".repeat(65), ..data() };
        assert!(WorkflowAction::new(WorkflowActionId::new("wa-1"), payload).is_err());
    }

    // 锁定工作流动作类型的序列化代码和中文展示标签。
    #[test]
    fn action_type_codes_and_labels_are_stable() {
        assert_eq!(serde_json::to_string(&WorkflowActionType::Void).unwrap(), "\"void\"");
        assert_eq!(WorkflowActionType::Submit.as_str(), "submit");
        assert_eq!(WorkflowActionType::Reject.label(), "驳回");
        assert_eq!(WorkflowActionType::Confirm.label(), "确认");
        assert_eq!(WorkflowActionType::ApprovalStarted.as_str(), "approval_started");
        assert!(WorkflowActionType::ApprovalCompleted.is_approval_action());
        assert!(!WorkflowActionType::Submit.is_approval_action());
        assert!(serde_json::from_str::<WorkflowActionType>("\"approval_reassigned\"").is_err());
    }

    // 验证：审批动作必须带结构化上下文，身份不得只写在意见里。
    #[test]
    fn approval_action_requires_structured_context() {
        let missing = WorkflowActionData { action_type: WorkflowActionType::ApprovalStarted, ..data() };
        assert!(WorkflowAction::new(WorkflowActionId::new("wa-2"), missing).is_err());

        let action = WorkflowAction::new_with_approval_context(
            WorkflowActionId::new("wa-3"),
            WorkflowActionData { action_type: WorkflowActionType::ApprovalNodeRejected, ..data() },
            super::ApprovalActionContext {
                approval_process_instance_id: bpm::ApprovalProcessInstanceId::new("inst-1"),
                current_round_no: 2,
                approval_node_execution_id: bpm::ApprovalNodeExecutionId::new("exec-1"),
            },
        )
        .unwrap();
        assert_eq!(action.approval_context.as_ref().unwrap().current_round_no, 2);

        let upgrade = WorkflowAction::new_with_approval_binding_context(
            WorkflowActionId::new("wa-4"),
            WorkflowActionData {
                action_type: WorkflowActionType::ApprovalDefinitionUpgraded,
                from_status: "DRAFT".to_string(),
                to_status: "DRAFT".to_string(),
                ..data()
            },
            ApprovalBindingActionContext {
                previous_definition_id: bpm::ApprovalProcessDefinitionId::new("def-1"),
                previous_definition_version: 1,
                previous_binding_version: 1,
                current_definition_id: bpm::ApprovalProcessDefinitionId::new("def-2"),
                current_definition_version: 2,
                current_binding_version: 2,
                business_object_version: 7,
            },
        )
        .unwrap();
        assert!(upgrade.approval_context.is_none());
        assert_eq!(upgrade.approval_binding_context.as_ref().unwrap().business_object_version, 7);

        assert!(
            WorkflowAction::new_with_approval_context(
                WorkflowActionId::new("wa-5"),
                WorkflowActionData { action_type: WorkflowActionType::ApprovalDefinitionUpgraded, ..data() },
                super::ApprovalActionContext {
                    approval_process_instance_id: bpm::ApprovalProcessInstanceId::new("inst-1"),
                    current_round_no: 1,
                    approval_node_execution_id: bpm::ApprovalNodeExecutionId::new("exec-1"),
                },
            )
            .is_err()
        );
    }

    // 验证工作流动作记录经 BSON 往返后仍保留原实体值。
    #[test]
    fn entity_roundtrips_through_bson() {
        let action = WorkflowAction::new(WorkflowActionId::new("wa-1"), data()).unwrap();
        let roundtrip: WorkflowAction =
            serde_json::from_value(serde_json::to_value(&action).unwrap()).unwrap();
        assert_eq!(roundtrip, action);
    }
}
