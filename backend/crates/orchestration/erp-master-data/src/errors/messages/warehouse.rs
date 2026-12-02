use crate::Error;

pub(crate) fn product_specification_not_found() -> Error {
    Error::NotFound("该商品规格不存在，请刷新后重新选择".into())
}

pub(crate) fn warehouse_not_found() -> Error {
    Error::NotFound("仓库不存在".into())
}
