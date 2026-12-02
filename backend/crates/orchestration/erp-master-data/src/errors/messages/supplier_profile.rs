use crate::Error;

pub(crate) const APPLY_CAPABILITY_HANDOVER_NOT_FOUND: &str = "供给能力不存在";
pub(crate) fn attachment_invalid() -> Error {
    Error::ValidationError("资质附件敏感级别不足，请按敏感资料重新上传".into())
}

pub(crate) fn attachment_not_found() -> Error {
    Error::NotFound("资质附件不存在，请先上传文件".into())
}

pub(crate) fn create_supplier_disallowed() -> Error {
    Error::ValidationError("创建供应商时不能提交清空既有资料的意图".into())
}

pub(crate) fn import_invalid() -> Error {
    Error::ValidationError("每次导入应为 1–500 行".into())
}

pub(crate) fn import_number_conflict() -> Error {
    Error::ConflictError("该导入编号已用于其他供应商资料操作，请核对后重新提交".into())
}

pub(crate) fn load_party_for_update_supplier_not_found() -> Error {
    Error::NotFound("供应商关联主体不存在".into())
}

pub(crate) fn maintenance_collection_invalid() -> Error {
    Error::ValidationError("请先维护默认收款银行账户".into())
}

pub(crate) fn maintenance_owner_invalid() -> Error {
    Error::ValidationError("请先维护负责人的有效主属组织".into())
}

pub(crate) fn payment_blocked() -> Error {
    Error::BusinessLogicError("签约或付款主体已停用".into())
}

pub(crate) fn payment_maintenance_required() -> Error {
    Error::ValidationError("签约和付款主体必须是已维护的公司主体".into())
}

pub(crate) fn payment_not_found() -> Error {
    Error::NotFound("签约或付款主体不存在".into())
}

pub(crate) fn prepare_capability_toggles_failed() -> Error {
    Error::Internal("能力计划与已加载事实不一致".into())
}

pub(crate) fn prepare_qualification_changes_failed() -> Error {
    Error::Internal("资质停用计划与已加载事实不一致".into())
}

pub(crate) fn qualifications_failed() -> Error {
    Error::Internal("资质计划与已加载事实不一致".into())
}

pub(crate) fn request_mismatch() -> Error {
    Error::Internal("资质请求与计划不一致".into())
}

pub(crate) const RESULT_INVALID: &str = "能力交接结果类型无效";
pub(crate) const REVISION_CHANGED: &str = "能力责任或版本已变化，请刷新后重试";
pub(crate) fn selection_owner_invalid() -> Error {
    Error::ValidationError("请选择供给能力负责人".into())
}

pub(crate) fn selection_supplier_invalid() -> Error {
    Error::ValidationError("请选择供应商维护人".into())
}

pub(crate) fn supplier_blocked() -> Error {
    Error::BusinessLogicError("供应商关联主体已停用".into())
}

pub(crate) fn supplier_disallowed() -> Error {
    Error::BusinessLogicError("供应商已停用，不能修订资料".into())
}

pub(crate) fn supplier_invalid() -> Error {
    Error::ValidationError("当前填写的敏感资料不属于这家供应商，请重新打开资料后编辑".into())
}

pub(crate) const SUPPLIER_MAINTENANCE_NOT_FOUND: &str = "目标账号不存在、已失效或不具备供应商维护资格";
pub(crate) const SUPPLIER_NOT_FOUND: &str = "供应商不存在";
pub(crate) const SUPPLIER_RESULT_INVALID: &str = "供应商交接结果类型无效";
pub(crate) const SUPPLIER_REVISION_CHANGED: &str = "供应商责任或版本已变化，请刷新后重试";
pub(crate) fn update_revision_conflict() -> Error {
    Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
}

pub(crate) const IMPORT_ROW_ALREADY_COMPLETED: &str = "供应商已导入，本行未重复写入";
pub(crate) const IMPORT_ROW_DUPLICATE_SUPPLIER: &str = "系统已有同名供应商，本行未写入";
