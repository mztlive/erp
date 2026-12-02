use crate::Error;

pub(crate) fn binding_contract_conflict() -> Error {
    Error::ConflictError("该公司已绑定其他合同编号组，请沿用原编号组".into())
}

pub(crate) fn contract_blocked() -> Error {
    Error::BusinessLogicError("本年度合同流水已用完，请联系管理员".into())
}

pub(crate) fn contract_invalid() -> Error {
    Error::ValidationError("合同流水超限".into())
}

pub(crate) fn contract_not_found_or_inaccessible() -> Error {
    Error::NotFound("合同申请不存在或无权下载".into())
}

pub(crate) fn contract_number_invalid() -> Error {
    Error::ValidationError("合同编号年度须在 2000 至 2099 年之间".into())
}

pub(crate) fn contract_reservation_conflict() -> Error {
    Error::ConflictError("已有合同占用后续号码，请联系管理员校准已用流水".into())
}

pub(crate) fn contract_template_not_found() -> Error {
    Error::NotFound("合同模板不存在".into())
}

pub(crate) fn existing_as_ref_map_conflict() -> Error {
    Error::ConflictError("流水已变化，请刷新后重试".into())
}

pub(crate) fn request_command_id_len_invalid() -> Error {
    Error::ValidationError("申请信息无效，请刷新页面重试".into())
}

pub(crate) fn scope_restricted() -> Error {
    Error::ValidationError("已用流水只能向前调整，范围为 0 至 9999".into())
}

pub(crate) fn selection_invalid() -> Error {
    Error::ValidationError("请选择启用的公司主体".into())
}

pub(crate) fn template_blocked() -> Error {
    Error::BusinessLogicError("模板已停用，请选择其他模板".into())
}

pub(crate) fn template_changed() -> Error {
    Error::ConflictError("模板已变化，请刷新后重试".into())
}

pub(crate) fn template_handle_failed() -> Error {
    Error::Internal("Word 模板处理失败".into())
}

pub(crate) fn template_handle_unavailable() -> Error {
    Error::Internal("Word 模板处理暂不可用".into())
}

pub(crate) fn template_id_purpose_conflict() -> Error {
    Error::ConflictError("该申请已登记，请刷新后重新申请".into())
}
