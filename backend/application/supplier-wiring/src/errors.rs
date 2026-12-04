use erp_supplier_orders::Error;

pub(crate) fn supplier_callback_missing() -> Error {
    Error::NotFound("供应商回调未配置".into())
}
