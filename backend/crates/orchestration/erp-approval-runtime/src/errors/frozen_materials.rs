use erp_query_error::Error;

pub(crate) fn previous_sales_locked_contract_missing() -> Error {
    Error::ConflictError("销售原版本锁定合同不存在".into())
}

pub(crate) fn sales_approval_material_ambiguous() -> Error {
    Error::ConflictError("本次销售提交关联了多份审批材料，请联系管理员核对后再处理".into())
}

pub(crate) fn sales_change_base_revision_mismatch() -> Error {
    Error::ConflictError("销售变更基准版本与销售单不匹配".into())
}

pub(crate) fn sales_change_original_revision_missing() -> Error {
    Error::ConflictError("销售变更原版本不存在".into())
}

pub(crate) fn sales_contract_and_evidence_limit() -> Error {
    Error::ConflictError("销售合同与凭证超过100个文件".into())
}

pub(crate) fn sales_inherited_material_limit() -> Error {
    Error::ConflictError("销售继承材料超过100个文件".into())
}

pub(crate) fn source_sales_contract_not_pdf() -> Error {
    Error::ConflictError("来源销售锁定合同正文不是 PDF".into())
}

pub(crate) fn source_sales_contract_pdf_not_found() -> Error {
    Error::NotFound("来源销售合同 PDF 不存在".into())
}

pub(crate) fn source_sales_contract_revision_mismatch() -> Error {
    Error::ConflictError("来源销售与合同版本不匹配".into())
}

pub(crate) fn source_sales_locked_contract_missing() -> Error {
    Error::ConflictError("来源销售锁定的合同不存在".into())
}

pub(crate) fn source_sales_locked_contract_revision_missing() -> Error {
    Error::ConflictError("来源销售锁定的合同版本不存在".into())
}

pub(crate) fn source_sales_order_missing_conflict() -> Error {
    Error::ConflictError("来源销售单不存在".into())
}
