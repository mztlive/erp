use crate::Error;

pub(crate) const ASSIGNEE_DISALLOWED: &str = "独立复核人不得是当前处理人";
pub(crate) const AUDIT_CONTEXT_INVALID: &str = "W29 审计动作未登记";
pub(crate) fn command_receipt_missing() -> Error {
    Error::Internal("W29 命令回执对应任务缺失".into())
}

pub(crate) fn command_transaction_required() -> Error {
    Error::Internal("命令回放必须使用快照事务".into())
}

pub(crate) const COMMAND_UNAVAILABLE: &str = "W29 命令无法形成幂等指纹";
pub(crate) const CONFIGURATION_FAILED: &str =
    "请先完成失败后、当前配置下的鉴权检查；连接仍异常或配置已变更时不能完成处理";
pub(crate) const CUSTOMER_REFUND_BLOCKED: &str = "客户退款尚未过账";
pub(crate) const CUSTOMER_REFUND_NOT_FOUND: &str = "证据引用的客户退款不存在";
pub(crate) const HANDLE_DISALLOWED: &str = "健康检查不能用于当前异常的处理完成依据";
pub(crate) const HANDLE_SUPPLIER_NOT_FOUND: &str = "未找到可重新处理的原供应商消息，请核对差异记录和原消息";
pub(crate) fn handle_task_conflict() -> Error {
    Error::ConflictError("此差异已有处理任务，请打开关联任务继续处理".into())
}

pub(crate) const HANDLE_UNAVAILABLE: &str = "无法核验此类处理凭证，请重新选择与本次异常对应的核验记录";
pub(crate) const LOAD_BOUND_WORK_ITEM_TASK_NOT_FOUND: &str = "正式任务不存在";
pub(crate) const LOAD_NOT_FOUND: &str = "对账差异不存在";
pub(crate) const MESSAGE_ID_SUBJECT_AS_DEREF_NOT_FOUND: &str = "关联入站消息不存在";
pub(crate) const OBJECT_MISMATCH: &str = "证据类型与引用对象类型不匹配";
pub(crate) const RECORD_CONFLICT: &str = "证据记录与当前业务项没有可验证的正式关联";
pub(crate) const RECORD_NOT_FOUND: &str = "证据引用的差异复核记录不存在";
pub(crate) const RECORD_POSITION_BLOCKED: &str = "差异复核记录不满足同一差异、已补证且岗位分离要求";
pub(crate) fn record_submission_mismatch() -> Error {
    Error::ValidationError("指定的差异记录与提交内容不一致，请刷新页面后重试".into())
}

pub(crate) const REPLAY_ADAPTER_REGISTERED_MESSAGE_MESSAGE_TYPE_BLOCKED: &str =
    "尚不能确认原操作未完成，请先核对原业务结果，不要重复提交";
pub(crate) const RESULT_FAILED: &str = "W29 业务结果未登记";
pub(crate) fn source_system_not_found() -> Error {
    Error::NotFound("来源系统不存在".into())
}

pub(crate) const SUPPLIER_HANDLE_BLOCKED: &str = "所选凭证对应的供应商消息尚未处理完毕，请待处理完成后再核验";
pub(crate) const SUPPLIER_REFUND_BLOCKED: &str = "供应商退款尚未过账";
pub(crate) const SUPPLIER_REFUND_NOT_FOUND: &str = "证据引用的供应商退款不存在";
pub(crate) fn task_command_invalid() -> Error {
    Error::ValidationError("未知任务回放命令".into())
}

pub(crate) const TASK_CONFLICT: &str = "任务已不再开放";
pub(crate) const TASK_MISMATCH: &str = "任务与业务项的正式关联不一致";
pub(crate) const TASK_NOT_FOUND: &str = "任务业务项不存在";
pub(crate) const TASK_REVISION_CHANGED: &str = "任务或业务主题版本已变化，请刷新后重试";
pub(crate) const TASK_TRANSACTION_REQUIRED: &str = "任务回放授权必须使用快照事务";
pub(crate) const UPDATE_RECORD_CONFLICT: &str = "鉴权检查已有更新记录，请刷新后按最新结果处理";
pub(crate) const VERIFY_CONNECTION_RECOVERY_NOT_FOUND: &str = "核验引用的健康检查不存在";
pub(crate) const VERIFY_INBOX_MESSAGE_NOT_FOUND: &str = "证据引用的入站消息不存在";
pub(crate) const VERIFY_REATTRIBUTION_BLOCKED: &str =
    "此类业务暂不支持重新采集资料，请联系管理员核对可用的处理方式";
pub(crate) const VERIFY_SUPPLIER_REFUND_FACT_SUPPLIER_REFUND_NOT_FOUND: &str =
    "证据引用的供应商退款事实不存在";
pub(crate) fn write_back_inbox_result_stage_not_found() -> Error {
    Error::NotFound("消息不存在".into())
}
