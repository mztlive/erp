use erp_query_error::Error;

pub fn customer_receipt_not_found() -> Error {
    Error::NotFound("客户回款单不存在".into())
}

pub(crate) fn funds_query_resource_unsupported() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未支持的资金查询资源".into())
}

pub(crate) fn funds_root_fact_unsupported() -> erp_identity::Error {
    erp_identity::Error::ValidationError("资金根不提供该授权事实".into())
}

pub(crate) fn funds_source_projection_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知资金关联投影".into())
}

pub(crate) fn funds_source_relation_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知资金来源关系".into())
}

pub(crate) fn funds_source_resource_mismatch() -> erp_identity::Error {
    erp_identity::Error::ValidationError("资金来源资源不匹配".into())
}

pub(crate) fn funds_source_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知资金来源".into())
}

pub(crate) fn invalid_finance_projection() -> Error {
    Error::ValidationError("财务查询只支持已登记的只读聚合阶段".into())
}

pub(crate) fn finance_root_identity_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务对象缺少身份".into())
}

pub(crate) fn finance_root_version_invalid() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务对象缺少有效版本".into())
}

pub(crate) fn actual_finance_source_refs_incomplete() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务实际来源引用不完整".into())
}

pub(crate) fn invoice_registration_state_invalid() -> erp_identity::Error {
    erp_identity::Error::ValidationError("发票真实登记状态无效".into())
}

pub(crate) fn invoice_result_state_forbidden() -> erp_identity::Error {
    erp_identity::Error::Forbidden("只有已登记或已红冲发票可读取登记结果".into())
}

pub(crate) fn finance_source_identity_invalid() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务来源身份非法".into())
}

pub(crate) fn finance_sources_not_loaded() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务来源集合未读取".into())
}

pub(crate) fn refund_original_entry_not_found() -> erp_identity::Error {
    erp_identity::Error::ValidationError("退款原资金分录不存在".into())
}
