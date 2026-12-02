use crate::Error;

pub(crate) fn product_source_invalid() -> Error {
    Error::ValidationError("商品来源观察时间无效".into())
}

pub(crate) fn sku_source_conflict() -> Error {
    Error::ConflictError("资料来源规格已关联其他公司SKU".into())
}

pub(crate) fn source_binding_required() -> Error {
    Error::ValidationError("资料来源必须绑定公司规格".into())
}
