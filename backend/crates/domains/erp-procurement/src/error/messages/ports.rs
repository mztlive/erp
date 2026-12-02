use crate::Error;

pub(crate) fn procurement_purchase_order_invalid() -> Error {
    Error::ValidationError("采购端口只接受采购单入口".into())
}

pub(crate) fn procurement_scope_failed() -> Error {
    Error::Internal("采购范围端口未接线".into())
}
