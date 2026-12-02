use crate::Error;

pub(crate) fn approval_contract_failed() -> Error {
    Error::Internal("审批合同材料读取授权未装配".into())
}

pub(crate) const APPROVAL_OBJECT_INVALID: &str = "审批升级对象读取未接线，已按安全策略拒绝";
pub(crate) fn approval_read_failed() -> Error {
    Error::Internal("审批读取授权事件未装配".into())
}

pub(crate) fn approval_scope_failed() -> Error {
    Error::Internal("审批范围事实未装配".into())
}

pub(crate) fn approval_source_failed() -> Error {
    Error::Internal("审批来源读取授权未装配".into())
}

pub(crate) fn approval_source_readiness_approval_read_failed() -> Error {
    Error::Internal("审批读取授权就绪检查未装配".into())
}

pub(crate) const CLOSE_FAILED: &str = "W29 关闭适配未接线";
pub(crate) fn command_invalid() -> Error {
    Error::ValidationError("工作流审计动作或命令身份无效".into())
}

pub(crate) const FULFILLMENT_FAILED: &str = "履约责任适配未接线";
pub(crate) const MATCHES_ITEM_BUSINESS_OBJECT_TYPE_FAILED: &str = "集成改派适配未接线";
pub(crate) fn object_number_required() -> Error {
    Error::ValidationError("业务对象编号不能为空，请检查后重试".into())
}

pub(crate) const OBJECT_VERSION_CONFLICT: &str = "业务对象";
pub(crate) fn persist_attempt_failed() -> Error {
    Error::Internal("工作流尝试审计端口未接线".into())
}

pub(crate) fn persist_failed() -> Error {
    Error::Internal("审计端口未接线".into())
}

pub(crate) fn supplier_failed() -> Error {
    Error::Internal("供应商申请业务确认资格未装配".into())
}

pub(crate) fn supplier_read_failed() -> Error {
    Error::Internal("供应商申请读取范围未装配".into())
}

pub(crate) const TASK_CLOSE_FAILED: &str = "异常任务关闭功能尚未接入，请联系管理员核对";
pub(crate) fn task_object_failed() -> Error {
    Error::Internal("任务对象范围授权未装配".into())
}
