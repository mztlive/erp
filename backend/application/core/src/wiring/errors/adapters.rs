pub fn supplier_callback_missing() -> erp_supplier_orders::Error {
    erp_supplier_orders::Error::NotFound("供应商回调未配置".into())
}

pub fn support_document_unregistered() -> erp_support::Error {
    erp_support::Error::NotFound("业务单据未注册".into())
}
