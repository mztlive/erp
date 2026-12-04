use erp_query_error::Error;

pub(crate) fn approval_material_binding_missing() -> Error {
    Error::ConflictError("审批材料缺少匹配的业务单据注册".into())
}

pub(crate) fn approval_material_file_limit() -> Error {
    Error::ValidationError("审批材料最多 100 个文件".into())
}

pub(crate) fn approval_material_file_missing() -> Error {
    Error::ConflictError("审批材料引用的文件不存在或已删除".into())
}

pub(crate) fn approval_submitter_inactive() -> Error {
    Error::Forbidden("审批材料原提交账号不存在或已失效".into())
}

pub(crate) fn locked_contract_approval_material_forbidden() -> Error {
    Error::Forbidden("无权将锁定合同作为销售审批材料".into())
}

pub(crate) fn payment_approval_submission_mismatch() -> Error {
    Error::ConflictError("付款申请提交资料与本次审批记录不一致，请联系经办人核对".into())
}

pub(crate) fn payment_frozen_source_owner_mismatch() -> Error {
    Error::ConflictError("付款申请冻结销售来源或付款主体不一致".into())
}

pub(crate) fn payment_source_allowed_files_mismatch() -> Error {
    Error::ConflictError("付款申请来源允许文件与正式销售材料不一致".into())
}

pub(crate) fn sales_approval_exact_submission_missing() -> Error {
    Error::ConflictError("销售审批精确提交不存在".into())
}

pub(crate) fn sales_approval_locked_contract_pdf_missing() -> Error {
    Error::ConflictError("销售审批锁定合同 PDF 不存在".into())
}

pub(crate) fn sales_change_approval_submission_missing() -> Error {
    Error::ConflictError("销售变更审批精确提交不存在".into())
}

pub(crate) fn sales_submission_contract_missing() -> Error {
    Error::ConflictError("销售提交关联合同不存在".into())
}

pub(crate) fn sales_submission_contract_revision_missing() -> Error {
    Error::ConflictError("销售提交锁定的合同版本不存在".into())
}

pub(crate) fn sales_submission_locked_contract_mismatch() -> Error {
    Error::ConflictError("销售提交与锁定合同的客户或合同关系不匹配".into())
}

pub(crate) fn sales_submission_order_missing() -> Error {
    Error::ConflictError("销售提交对应销售单不存在".into())
}

pub(crate) fn purchase_approval_current_submission_missing() -> Error {
    Error::ConflictError("采购审批缺少当前正式提交".into())
}

pub(crate) fn purchase_approval_exact_submission_missing() -> Error {
    Error::ConflictError("采购审批精确提交不存在".into())
}

pub(crate) fn purchase_approval_formal_submission_invalid() -> Error {
    Error::ConflictError("采购审批正式提交已失效".into())
}

pub(crate) fn purchase_approval_frozen_revision_mismatch() -> Error {
    Error::ConflictError("采购审批提交与冻结版本不匹配".into())
}

pub(crate) fn purchase_approval_source_order_missing() -> Error {
    Error::ConflictError("采购审批来源采购单不存在".into())
}

pub(crate) fn purchase_approval_source_revision_changed() -> Error {
    Error::ConflictError("采购审批来源版本已变化".into())
}
