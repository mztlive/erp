use crate::Error;

pub(crate) fn api_not_found() -> Error {
    Error::NotFound("原 API 执行不存在".into())
}

pub(crate) fn procurement_not_found() -> Error {
    Error::NotFound("原采购执行不存在".into())
}

pub(crate) fn source_purchase_order_not_found() -> Error {
    Error::NotFound("来源采购单不存在".into())
}

pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("供应商订单不存在".into())
}
