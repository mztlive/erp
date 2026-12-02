use crate::Error;

pub(crate) fn actor_terms_disallowed() -> Error {
    Error::Forbidden("操作人身份不允许执行合作条款动作".into())
}

pub(crate) fn apply_confirmed_supplier_conflict() -> Error {
    Error::ConflictError("供应商商务档案已改变，请重新提交".into())
}

pub(crate) const ASSIGNEE_TOO_LONG: &str = "处理人过长";
pub(crate) fn base_is_deleted_version_conflict() -> Error {
    Error::ConflictError("申请已改变，请重新核对后提交".into())
}

pub(crate) fn draft_start_required() -> Error {
    Error::ValidationError("新申请必须从草稿开始".into())
}

pub(crate) fn handle_missing() -> Error {
    Error::ConflictError("申请缺少处理决定".into())
}

pub(crate) const NUMBER_REQUIRED: &str = "申请编号不能为空";
pub(crate) const NUMBER_TOO_LONG: &str = "申请编号过长";
pub(crate) fn pagination_supplier_invalid() -> Error {
    Error::ValidationError("申请分页或供应商范围无效".into())
}

pub(crate) fn payment_settlement_mismatch() -> Error {
    Error::ValidationError("付款条件与结算方式不一致".into())
}

pub(crate) fn portal_terms_mismatch() -> Error {
    Error::ValidationError("本次操作与所选合作条款申请不一致，请刷新后重新选择".into())
}

pub(crate) const PROCUREMENT_ASSIGNEE_REQUIRED: &str = "采购处理人不能为空";
pub(crate) const PROCUREMENT_TASK_REQUIRED: &str = "采购任务不能为空";
pub(crate) const PROCUREMENT_TASK_TOO_LONG: &str = "采购任务过长";
pub(crate) const REASON_REQUIRED: &str = "申请原因不能为空";
pub(crate) const REASON_TOO_LONG: &str = "申请原因过长";
pub(crate) const RETURN_TO_SUPPLIER_REASON_REQUIRED: &str = "退回原因不能为空";
pub(crate) const RETURN_TO_SUPPLIER_REASON_TOO_LONG: &str = "退回原因过长";
pub(crate) fn revision_conflict() -> Error {
    Error::ConflictError("商务修订版本超限".into())
}

pub(crate) fn revision_key_trim_current_invalid() -> Error {
    Error::ValidationError("新商务修订身份无效".into())
}

pub(crate) const REVISION_REQUIRED: &str = "当前商务版本不能为空";
pub(crate) const REVISION_TOO_LONG: &str = "当前商务版本过长";
pub(crate) fn status_conflict() -> Error {
    Error::ConflictError("申请已不处于待确认状态".into())
}

pub(crate) fn status_handle_mismatch() -> Error {
    Error::ConflictError("当前申请状态与处理记录不一致，请联系管理员核对".into())
}

pub(crate) fn submission_conflict() -> Error {
    Error::ConflictError("当前申请不可编辑或再次提交".into())
}

pub(crate) fn submission_disallowed() -> Error {
    Error::ConflictError("待确认提交内容不得修改".into())
}

pub(crate) fn submission_missing() -> Error {
    Error::Internal("申请缺少冻结提交".into())
}

pub(crate) fn submission_number_conflict() -> Error {
    Error::ConflictError("本次提交编号已用于另一项合作条款操作，请核对申请状态后再操作".into())
}

pub(crate) fn submit_submission_conflict() -> Error {
    Error::ConflictError("提交次数超限".into())
}

pub(crate) const SUPPLIER_BINDING_REQUIRED: &str = "供应商绑定不能为空";
pub(crate) const SUPPLIER_BINDING_TOO_LONG: &str = "供应商绑定过长";
pub(crate) fn supplier_conflict() -> Error {
    Error::ConflictError("供应商商务档案已改变，请退回供应商重新核对提交".into())
}

pub(crate) fn supplier_login_forbidden() -> Error {
    Error::Forbidden("所选供应商与当前登录账号的合作关系不符，请重新选择".into())
}

pub(crate) fn supplier_revision_conflict() -> Error {
    Error::ConflictError("供应商版本超限".into())
}

pub(crate) fn supplier_revision_required() -> Error {
    Error::ValidationError("供应商版本不能为空".into())
}

pub(crate) fn supplier_status_disallowed() -> Error {
    Error::Forbidden("供应商当前状态不允许确认合作条款".into())
}

pub(crate) fn supplier_submission_owner_mismatch() -> Error {
    Error::ConflictError("供应商归属及已提交历史不可修改".into())
}

pub(crate) fn terms_handle_invalid() -> Error {
    Error::ConflictError("合作条款申请处理事实无效".into())
}

pub(crate) fn terms_mismatch() -> Error {
    Error::ValidationError("待确认条款与本次申请内容不一致，请返回核对申请后再确认".into())
}

pub(crate) fn terms_not_found() -> Error {
    Error::NotFound("合作条款申请不可见".into())
}

pub(crate) fn terms_result_invalid() -> Error {
    Error::ValidationError("合作条款确认结果无效".into())
}

pub(crate) fn terms_transaction_required() -> Error {
    Error::Internal("合作条款确认必须使用调用方事务执行器".into())
}

pub(crate) fn time_invalid() -> Error {
    Error::ValidationError("确认时间超限".into())
}
