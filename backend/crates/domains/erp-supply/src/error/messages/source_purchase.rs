use crate::Error;

pub(crate) fn procurement_quantity_blocked() -> Error {
    Error::BusinessLogicError("采购数量不满足供应商起购、限购或整倍数要求".into())
}

pub(crate) fn product_fulfillment_blocked() -> Error {
    Error::BusinessLogicError("该商品需要尚未支持的附加履约或价格资格，请人工处理".into())
}

pub(crate) fn source_purchase_supplier_quantity_invalid() -> Error {
    Error::ValidationError("供应商起购、限购数量或购买倍数无效".into())
}

pub(crate) fn supplier_fulfillment_invalid() -> Error {
    Error::ValidationError("供应商附加履约限制无效".into())
}

pub(crate) fn supplier_quantity_invalid() -> Error {
    Error::ValidationError("供应商报价数量、税率或适用地址证据无效".into())
}
