pub(crate) fn supplier_callback_missing() -> erp_supplier_orders::Error {
    erp_supplier_orders::Error::NotFound("供应商回调未配置".into())
}

pub(crate) fn unexpected_payment_restoration_response() -> erp_reverse_flow::Error {
    erp_reverse_flow::Error::Internal("PAYMENT_RESTORATION_PORT_UNEXPECTED_COMMITTED_RESPONSE".into())
}

pub(crate) fn inventory_people_limit_exceeded() -> erp_inventory::Error {
    erp_inventory::Error::ValidationError("库存范围超过 20000 个对象，请缩小人员筛选".into())
}

pub(crate) fn inventory_read_action_required() -> erp_inventory::Error {
    erp_inventory::Error::ValidationError("库存授权查询只接受读取动作".into())
}

pub(crate) fn support_document_unregistered() -> erp_support::Error {
    erp_support::Error::NotFound("业务单据未注册".into())
}
