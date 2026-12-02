use crate::Error;

pub(crate) fn sku_not_found() -> Error {
    Error::NotFound("公司SKU不存在".into())
}

pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("供应商不存在".into())
}

pub(crate) fn supplier_product_not_found() -> Error {
    Error::NotFound("供应商商品不存在".into())
}
