use erp_identity::Permission;

pub(crate) fn procurement_facts_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("缺少采购事实实现".into())
}

pub(crate) fn shared_mapping_missing(permission: &Permission) -> erp_identity::Error {
    erp_identity::Error::ValidationError(format!("缺少共享来源实现：{permission}"))
}
