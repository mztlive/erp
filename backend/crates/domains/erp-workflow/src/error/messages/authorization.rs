use crate::Error;

pub(crate) const APPROVAL_INSTANCE_MAPPING_UNSUPPORTED: &str = "审批实例映射不支持该事实";
pub(crate) const APPROVAL_INSTANCE_MISSING: &str = "审批实例当前执行缺失";
pub(crate) const APPROVAL_INSTANCE_SOURCE_INVALID: &str = "审批实例没有来源映射";
pub(crate) const APPROVAL_NODE_INVALID: &str = "审批节点执行不属于精确实例";
pub(crate) fn approval_permission_conflict() -> Error {
    Error::ConflictError("审批查看权限与实际分派人员不符，请联系管理员核对".into())
}

pub(crate) fn approval_read_invalid() -> Error {
    Error::ValidationError("该审批类型不产生订单读取授权".into())
}

pub(crate) const APPROVAL_SUBMISSION_MISMATCH: &str = "审批单据与当前提交版本不一致，请刷新后重试";
pub(crate) const APPROVAL_TASK_MISMATCH: &str = "当前审批任务责任或冻结身份不一致";
pub(crate) const APPROVAL_TASK_MISSING: &str = "审批任务缺少当前执行";
pub(crate) const APPROVAL_TASK_NOT_FOUND: &str = "审批任务实例不存在";
pub(crate) const DECISION_TASK_APPROVAL_TASK_MISSING: &str = "审批任务缺少精确执行引用";
pub(crate) const DECISION_TASK_APPROVAL_TASK_NOT_FOUND: &str = "审批任务执行不存在";
pub(crate) const SUBMISSION_APPROVAL_MISSING: &str = "缺少提交审批时的单据资料，请联系审批管理员核对";
