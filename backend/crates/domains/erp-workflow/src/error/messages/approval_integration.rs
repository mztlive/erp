use crate::Error;

pub(crate) const ACQUIRE_LEASE_NORMALIZE_REQUIRED_TEXT: &str = "租约持有者不能为空";
pub(crate) const AMOUNT_REQUIRED: &str = "该单据类型必须冻结金额合计";
pub(crate) const APPROVAL_DATA_INVALID: &str = "审批材料元数据无效";
pub(crate) const APPROVAL_END_INVALID: &str = "前次审批未结束或重新提交版本未递增";
pub(crate) const APPROVAL_EXCEEDED: &str = "审批材料超过100个";
pub(crate) const APPROVAL_FILE_INVALID: &str = "同一审批材料存在不同文件版本";
pub(crate) fn approval_instance_mismatch() -> Error {
    Error::ValidationError("审批实例授权模型不匹配".into())
}

pub(crate) const APPROVAL_INTEGRATION_INVALID: &str = "租约尚未到期";
pub(crate) const APPROVAL_INTEGRATION_NORMALIZE_REQUIRED_TEXT: &str = "租约持有者过长";
pub(crate) const ERROR_CATEGORY_TOO_LONG: &str = "错误分类过长";
pub(crate) const APPROVAL_INVALID: &str = "审批单据展示内容过多，请精简后重试";
pub(crate) const APPROVAL_INVOICING_OUT_OF_RANGE: &str = "审批开票资料超出允许范围";
pub(crate) const APPROVAL_MISMATCH: &str = "审批单据类型与当前单据不一致，请刷新后重试";
pub(crate) const APPROVAL_RECORD_MISMATCH: &str = "审批单据与当前记录不一致，请刷新后重试";
pub(crate) const APPROVAL_RECORD_SUBMISSION_MISMATCH: &str =
    "审批记录与提交时的单据资料不一致，请联系审批管理员核对";
pub(crate) const APPROVAL_REVISION_CHANGED: &str = "审批单据版本已变化，请刷新后重试";
pub(crate) const APPROVAL_REVISION_EXCEEDED: &str = "审批关联销售资料超过100个版本";
pub(crate) const APPROVAL_REVISION_INVALID: &str = "审批关联销售版本身份无效";
pub(crate) const APPROVAL_SUBMISSION_MISMATCH: &str = "前次审批与当前提交对象不一致";
pub(crate) const APPROVAL_TOO_LONG: &str = "审批单据展示文本过长，请精简后重试";
pub(crate) const APPROVER_REQUIRED: &str = "审批人显示名不能为空";
pub(crate) const APPROVER_TOO_LONG: &str = "审批人显示名过长";
pub(crate) const ENSURE_RETRYABLE_INVALID: &str = "已投递消息不得再次取得";
pub(crate) const KEY_REQUIRED: &str = "去重键不能为空";
pub(crate) const KEY_TOO_LONG: &str = "去重键过长";
pub(crate) const MARK_DELIVERED_REQUIRES_ELIGIBLE_STATE: &str = "只有投递中的消息可以标记成功";
pub(crate) const MARK_FAILURE_INVALID: &str = "投递尝试次数溢出";
pub(crate) const MARK_FAILURE_NORMALIZE_REQUIRED_TEXT: &str = "错误分类不能为空";
pub(crate) const MARK_FAILURE_REQUIRES_ELIGIBLE_STATE: &str = "只有投递中的消息可以记录失败";
pub(crate) const NAME_REQUIRED: &str = "单据类型名称不能为空";
pub(crate) const NAME_TOO_LONG: &str = "单据类型名称过长";
pub(crate) const NEXT_ATTEMPT_AT_INVALID: &str = "没有更多退避间隔";
pub(crate) const NODE_NAME_REQUIRED: &str = "节点名称不能为空";
pub(crate) const NODE_NAME_TOO_LONG: &str = "节点名称过长";
pub(crate) const NORMALIZE_RECIPIENTS_NORMALIZE_REQUIRED_TEXT: &str = "收件人不能为空";
pub(crate) const NOTIFICATION_OUTBOX_INVALID: &str = "死信消息不得再次取得";
pub(crate) const NOTIFICATION_OUTBOX_NORMALIZE_REQUIRED_TEXT: &str = "收件人过长";
pub(crate) fn organization_approver_required() -> Error {
    Error::ValidationError("单据组织或审批人不能为空".into())
}

pub(crate) const QUANTITY_REQUIRED: &str = "该单据类型必须冻结数量合计";
pub(crate) const RECIPIENT_USER_IDS_INVALID: &str = "收件人不能为空";
pub(crate) const RECORD_RESUBMISSION_SUBMISSION_REQUIRED: &str = "驳回后重新提交必须填写说明";
pub(crate) const SUBMISSION_DISALLOWED: &str = "重新提交说明不能超过1000字";
pub(crate) const SUBMISSION_MISMATCH: &str = "重新提交人与冻结提交身份不一致";
pub(crate) const SUBMISSION_MISSING: &str = "重新提交缺少冻结展示资料";
pub(crate) const SUBMISSION_REQUIRED: &str = "提交人不能为空";
pub(crate) const SUBMISSION_TOO_LONG: &str = "提交人过长";
pub(crate) const TIME_INVALID: &str = "尚未到达下次尝试时间";
pub(crate) const TIME_REQUIRED: &str = "租约截止必须晚于当前时间";
