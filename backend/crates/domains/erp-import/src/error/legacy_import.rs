use erp_core::Error as CoreError;

use super::Error;

pub(crate) const SUBJECT_VERSION_REQUIRED: &str = "任务主体版本不能为空";
pub(crate) const COMMAND_ID_REQUIRED: &str = "缺少本次操作的提交编号，请重新发起操作";
pub(crate) const IMPORTED_ROW_ERROR_CODE_FORBIDDEN: &str = "导入成功结果不得携带失败错误码";
pub(crate) const IMPORTED_ROW_ERROR_DETAIL_FORBIDDEN: &str = "导入成功结果不得携带失败明细";
pub(crate) const IMPORTED_ROW_TARGET_REQUIRED: &str = "导入成功结果必须关联目标单据";
pub(crate) const TARGET_DOCUMENT_ID_TOO_LONG: &str = "目标单据编号过长";
pub(crate) const FAILED_ROW_TARGET_FORBIDDEN: &str = "导入失败结果不能关联目标单据";
pub(crate) const FAILED_ROW_TARGET_REFERENCE_FORBIDDEN: &str = "失败结果不得携带目标对象引用";
pub(crate) const FAILED_ROW_ERROR_CODE_REQUIRED: &str = "失败结果必须提供错误码";
pub(crate) const SKIPPED_ROW_TARGET_FORBIDDEN: &str = "已跳过的导入行不能关联目标单据";
pub(crate) const SKIPPED_ROW_TARGET_REFERENCE_FORBIDDEN: &str = "跳过结果不得携带目标对象引用";
pub(crate) const SKIPPED_ROW_ERROR_CODE_REQUIRED: &str = "跳过结果必须提供原因错误码";
pub(crate) const ERROR_CODE_TOO_LONG: &str = "错误码过长";
pub(crate) const ERROR_CODE_REQUIRED: &str = "错误码不能为空";

pub(crate) const BATCH_NUMBER_REQUIRED: &str = "批次号不能为空";
pub(crate) const BATCH_NUMBER_TOO_LONG: &str = "批次号过长";
pub(crate) const SOURCE_OBJECT_SET_REQUIRED: &str = "来源对象集合不能为空";
pub(crate) const SOURCE_OBJECT_SET_TOO_LONG: &str = "来源对象集合过长";
pub(crate) const IMPORT_RULE_VERSION_REQUIRED: &str = "导入规则版本不能为空";
pub(crate) const IMPORT_RULE_VERSION_TOO_LONG: &str = "导入规则版本过长";
pub(crate) const CONFIRMATION_SCOPE_REQUIRED: &str = "确认范围不能为空";
pub(crate) const CONFIRMATION_SCOPE_TOO_LONG: &str = "确认范围过长";
pub(crate) const OWNER_ROLE_REQUIRED: &str = "责任角色不能为空";
pub(crate) const OWNER_ROLE_TOO_LONG: &str = "责任角色过长";
pub(crate) const RETURN_REASON_CODE_REQUIRED: &str = "退回原因代码不能为空";
pub(crate) const RETURN_REASON_CODE_TOO_LONG: &str = "退回原因代码过长";
pub(crate) const DECIDER_REQUIRED: &str = "确认人不能为空";
pub(crate) const DECIDER_TOO_LONG: &str = "确认人过长";
pub(crate) const SOURCE_OBJECT_TYPE_REQUIRED: &str = "来源对象类型不能为空";
pub(crate) const SOURCE_OBJECT_TYPE_TOO_LONG: &str = "来源对象类型过长";
pub(crate) const ROW_KEY_REQUIRED: &str = "导入行标识不能为空，请检查导入文件";
pub(crate) const ROW_KEY_TOO_LONG: &str = "导入行标识过长";
pub(crate) const NORMALIZED_ROW_REQUIRED: &str = "缺少整理后的导入行内容，请核对导入文件后重新解析";
pub(crate) const NORMALIZED_ROW_TOO_LONG: &str = "规范化载荷过长";
pub(crate) const TARGET_DOCUMENT_ID_REQUIRED: &str = "目标单据编号不能为空";

pub(crate) fn return_reason_required() -> Error {
    Error::ValidationError("请选择退回修复的原因".to_string())
}

pub(crate) fn confirm_reason_not_allowed() -> Error {
    Error::ValidationError("确认责任范围时无需填写退回原因，请清空后提交".to_string())
}

pub(crate) fn trial_result_required() -> Error {
    Error::ValidationError("请先打开本批次的试算结果，再提交导入或重试失败行".to_string())
}

pub(crate) fn cancel_reason_required() -> Error {
    Error::ValidationError("请选择取消未导入行的原因".to_string())
}

pub(crate) fn execute_reason_not_allowed() -> Error {
    Error::ValidationError("提交导入时无需填写取消或重试原因，请清空后提交".to_string())
}

pub(crate) fn invalid_receipt_field(field: &str) -> Error {
    Error::Internal(format!("导入确认幂等收据{field}非法"))
}

pub(crate) fn positive_command_version_required(field: &str) -> Error {
    Error::ValidationError(format!("{field}必须是正整数"))
}

pub(crate) fn command_receipt_unreadable() -> Error {
    Error::ConflictError("无法读取这次导入操作的结果，请先核对批次状态，不要重复提交".into())
}

pub(crate) fn command_receipt_mismatch() -> Error {
    Error::ConflictError("本次提交编号已用于另一项导入操作，请核对批次状态后重新发起操作".into())
}

pub(crate) fn row_result_count_out_of_range() -> CoreError {
    CoreError::from("行结果数量必须在1-1000之间")
}

pub(crate) fn duplicate_row_result(duplicate: &str) -> CoreError {
    CoreError::from(format!("导入行结果存在重复记录（{duplicate}），请检查后重试"))
}

pub(crate) fn duplicate_source_row_key() -> CoreError {
    CoreError::from("同一批次内来源行身份重复")
}

pub(crate) fn batch_not_confirmable() -> CoreError {
    CoreError::from("批次已离开可确认阶段，禁止创建确认事实")
}

pub(crate) fn processed_row_count_exceeds_total() -> CoreError {
    CoreError::from("成功行与失败行之和不能超过总行数")
}

pub(crate) fn unsupported_confirmation_scope() -> CoreError {
    CoreError::from("不支持该确认范围，请重新选择业务范围")
}

pub(crate) fn confirmation_role_unconfigured() -> CoreError {
    CoreError::from("该导入对象类型尚未配置确认岗位，请联系管理员核对")
}

pub(crate) fn required_confirmation_roles_unresolved() -> CoreError {
    CoreError::from("无法确定这批导入资料需要哪些岗位确认，请核对批次中的业务对象")
}

pub(crate) fn batch_and_trial_version_at_limit() -> CoreError {
    CoreError::from("批次与试算版本不能同时到达上限")
}

pub(crate) fn trial_version_regressed() -> CoreError {
    CoreError::from("新试算版本不得低于已有确认版本")
}

pub(crate) fn trial_basis_changed() -> CoreError {
    CoreError::from("试算所用的导入批次或规则版本已变化，请重新试算")
}

pub(crate) fn trial_already_returned() -> CoreError {
    CoreError::from("当前试算已被退回，必须修复并生成新试算版本")
}

pub(crate) fn confirmation_not_pending(status: &str) -> CoreError {
    CoreError::from(format!("仅待确认事实可决策，当前状态：{}", status))
}

pub(crate) fn source_identity_required() -> CoreError {
    CoreError::from("待匹配的导入行缺少来源记录标识，请补齐后再处理")
}

pub(crate) fn invalid_row_not_importable() -> CoreError {
    CoreError::from("无效行不能进入映射或导入")
}

pub(crate) fn row_mapping_incomplete() -> CoreError {
    CoreError::from("未完成映射的行不能导入")
}

pub(crate) fn bulk_job_port_unwired() -> Error {
    Error::Internal("导入后台任务端口未接线".to_string())
}

pub(crate) fn batch_not_found() -> Error {
    Error::NotFound("导入批次不存在".to_string())
}

pub(crate) fn batch_snapshot_required() -> Error {
    Error::ValidationError("导入批次读取必须使用快照事务".into())
}

pub(crate) fn required_field_message(field: &str) -> String {
    format!("{field}不能为空")
}
