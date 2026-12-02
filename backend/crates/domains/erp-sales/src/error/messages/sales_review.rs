use crate::Error;

pub(crate) fn approval_submission_revision_changed() -> Error {
    Error::ConflictError("销售变更审批提交版本已变化".into())
}

pub(crate) fn base_revision_sales_change_changed() -> Error {
    Error::ConflictError("同一基准版本已有进行中的销售变更单".into())
}

pub(crate) fn base_revision_sales_order_conflict() -> Error {
    Error::ConflictError("基准版本已不是销售单当前版本，请刷新后重新发起变更".into())
}

pub(crate) const CHANGE_ORDER_SUBMISSION_CHANGED: &str = "变更单尚未提交审批";
pub(crate) fn change_submission_changed() -> Error {
    Error::NotFound("变更提交不存在".into())
}

pub(crate) const CHANGE_SUBMISSION_CHANGED_OVERFLOW: &str = "变更提交序号溢出";
pub(crate) fn change_submission_command_changed() -> Error {
    Error::ValidationError("销售变更提交命令身份或载荷无效".into())
}

pub(crate) fn change_submission_request_changed() -> Error {
    Error::ConflictError("同一操作号已用于不同的销售变更提交请求".into())
}

pub(crate) fn change_submission_source_changed() -> Error {
    Error::ConflictError("销售变更提交来源或冻结版本不一致".into())
}

pub(crate) const CHANGE_SUBMISSION_UPDATE_CHANGED: &str = "变更提交形成后不可更新";
pub(crate) fn draft_revision_conflict() -> Error {
    Error::ConflictError("草稿版本已达上限".into())
}

pub(crate) fn edit_draft_sales_change_changed() -> Error {
    Error::ConflictError("销售变更单已变化，请刷新后重试".into())
}

pub(crate) fn ensure_final_approve_effective_requires_pending_approval() -> Error {
    Error::ConflictError("只有审批中的销售变更单可以在审批通过后生效，请核对变更单状态".into())
}

pub(crate) fn from_contains_tax_invalid() -> Error {
    Error::ValidationError("税点须在0至100之间".into())
}

pub(crate) fn line_changed() -> Error {
    Error::ValidationError("变更目标必须保留全部原明细，且不得重复".into())
}

pub(crate) fn line_changed_missing() -> Error {
    Error::ValidationError("变更目标缺少原明细".into())
}

pub(crate) fn line_limit_conflict() -> Error {
    Error::ConflictError("销售明细行号已达上限".into())
}

pub(crate) fn load_for_submission_requires_draft() -> Error {
    Error::ConflictError("只有草稿或已驳回的销售变更单可以提交审批".into())
}

pub(crate) fn matches_version_expected_version_conflict() -> Error {
    Error::ConflictError("变更内容已变化，请刷新后重试".into())
}

pub(crate) fn product_invalid() -> Error {
    Error::ValidationError("原商品身份不可替换，请将原行数量归零并新增商品".into())
}

pub(crate) fn product_line_no_invalid() -> Error {
    Error::ValidationError("新增商品身份或行号无效，请重新打开改单".into())
}

pub(crate) fn product_line_not_found() -> Error {
    Error::NotFound("基准商品明细不存在".into())
}

pub(crate) const REASON_CHANGED: &str = "变更原因不能为空";
pub(crate) const REASON_CHANGED_TOO_LONG: &str = "变更原因过长";
pub(crate) fn record_changed() -> Error {
    Error::ValidationError("销售变更记录数超限".into())
}

pub(crate) const REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的销售变更单可以驳回";
pub(crate) fn sales_change_approval_submission_changed() -> Error {
    Error::ConflictError("销售变更单缺少当前审批提交".into())
}

pub(crate) fn sales_change_changed() -> Error {
    Error::NotFound("销售变更单不存在".into())
}

pub(crate) fn sales_order_base_revision_not_found() -> Error {
    Error::NotFound("销售单基准版本不存在".into())
}

pub(crate) fn sales_order_current_revision_missing() -> Error {
    Error::BusinessLogicError("销售单缺少当前版本".into())
}

pub(crate) fn sales_order_current_revision_not_found() -> Error {
    Error::NotFound("销售单当前版本不存在".into())
}

pub(crate) fn sales_order_current_revision_unavailable() -> Error {
    Error::ConflictError("销售单当前版本没有明细，无法发起变更".into())
}

pub(crate) const SUBMISSION_CHANGED: &str = "本次销售变更与之前提交的内容不一致，请先查询原提交结果";
pub(crate) fn submission_result_changed() -> Error {
    Error::ConflictError("原提交结果与本次销售变更的版本或内容不一致，请先查看原提交结果".into())
}

pub(crate) fn submission_result_unavailable() -> Error {
    Error::ConflictError("无法核对销售变更的提交结果，请先查看销售变更单；如仍有疑问，请联系支持人员".into())
}

pub(crate) const VALIDATION_CHANGED: &str = "变更目标校验标识不能为空";
pub(crate) const VALIDATION_CHANGED_TOO_LONG: &str = "变更目标校验标识过长";
pub(crate) fn withdraw_approval_changed() -> Error {
    Error::ConflictError("请先撤回销售变更审批，再修改原单".into())
}

pub(crate) fn working_copy_changed() -> Error {
    Error::NotFound("变更工作副本不存在".into())
}

pub(crate) fn working_copy_changed_not_found() -> Error {
    Error::NotFound("销售变更工作副本不存在".into())
}

pub(crate) const WORKING_COPY_LINE_CHANGED: &str = "变更工作副本明细归属不一致";
pub(crate) const WORKING_COPY_SALES_CHANGE_CHANGED: &str = "变更工作副本与销售变更单关系不一致";
pub(crate) fn working_copy_status_changed() -> Error {
    Error::ConflictError("销售变更工作副本与原单或状态不一致".into())
}
