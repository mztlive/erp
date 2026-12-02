use crate::Error;

pub(crate) const APPROVAL_BINDING_CONTEXT_DISALLOWED: &str = "审批运行动作不得携带定义绑定上下文";
pub(crate) const APPROVAL_BINDING_DISALLOWED: &str = "审批绑定动作不得携带运行实例上下文";
pub(crate) const APPROVAL_BINDING_DUPLICATE: &str = "审批绑定已存在";
pub(crate) const APPROVAL_BINDING_INVALID: &str = "审批绑定动作版本上下文无效";
pub(crate) const APPROVAL_BINDING_MISMATCH: &str = "审批绑定期望版本不匹配";
pub(crate) const APPROVAL_BINDING_OVERFLOW: &str = "审批绑定版本溢出";
pub(crate) const APPROVAL_BINDING_REQUIRED: &str = "审批绑定动作必须提供结构化绑定上下文";
pub(crate) const APPROVAL_CONTEXT_DISALLOWED: &str = "非审批动作不得携带审批上下文";
pub(crate) const APPROVAL_CONTEXT_REQUIRED: &str = "审批运行动作必须提供结构化审批上下文";
pub(crate) const APPROVAL_DEFINITION_REVISION_REQUIRED: &str = "审批定义版本必须从 1 开始";
pub(crate) const APPROVAL_MISMATCH: &str = "无审批单据注册类型与业务实体不一致";
pub(crate) const APPROVAL_START_REQUIRED: &str = "审批轮次必须从 1 开始";
pub(crate) const APPROVAL_WRITE_DISALLOWED: &str = "无审批单据不得写入审批绑定";
pub(crate) const BINDING_APPROVAL_DEFINITION_APPROVAL_NOT_BOUND_DISALLOWED: &str =
    "未绑定审批定义的单据不能启动审批";
pub(crate) const BINDING_APPROVAL_DEFINITION_NOT_BOUND: &str = "尚未绑定审批定义";
pub(crate) fn business_document_detail_with_not_found() -> Error {
    Error::NotFound("单据注册不存在".into())
}

pub(crate) const CONSTRUCT_NORMALIZE_REQUIRED_TEXT: &str = "操作者不能为空";
pub(crate) const CREATE_TIME_UNAVAILABLE: &str = "创建时间无法表示为编号分配时间";
pub(crate) const DATA_FROM_DOCUMENT_ID_TO_DOCUMENT_ID_INVALID: &str = "单据不能与自己建立关系";
pub(crate) const ENSURE_NO_APPROVAL_REGISTRATION_APPROVAL_BINDING_DISALLOWED: &str =
    "无审批单据注册行不得预置审批绑定";
pub(crate) fn mapping_not_found() -> Error {
    Error::NotFound("外部身份映射不存在".into())
}

pub(crate) const NUMBER_RESTRICTED: &str = "单据编号只能分配一次";
pub(crate) const PARTICIPANT_NAME_REQUIRED: &str = "参与人名称不能为空";
pub(crate) const PARTICIPANT_NAME_TOO_LONG: &str = "参与人名称过长";
pub(crate) const PARTICIPANT_USER_REQUIRED: &str = "参与人用户ID不能为空";
pub(crate) const PARTICIPANT_USER_TOO_LONG: &str = "参与人用户ID过长";
pub(crate) fn read_transaction_required() -> Error {
    Error::ValidationError("单据注册管理读取必须使用快照事务".into())
}

pub(crate) const RECORD_REQUIRED: &str = "记录人不能为空";
pub(crate) const RECORD_TOO_LONG: &str = "记录人过长";
pub(crate) fn record_transaction_required() -> Error {
    Error::Internal("参与记录必须使用活动事务".into())
}

pub(crate) fn staff_required() -> Error {
    Error::ValidationError("人员不能为空，请重新选择".into())
}

pub(crate) fn value_failed() -> Error {
    Error::Internal("历史参与修订号损坏".into())
}

pub(crate) const WORKFLOW_ACTION_NORMALIZE_REQUIRED_TEXT: &str = "操作者过长";
