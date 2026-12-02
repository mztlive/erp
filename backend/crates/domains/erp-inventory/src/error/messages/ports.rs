use crate::Error;

pub(crate) fn fulfillment_failed() -> Error {
    Error::Internal("履约入库事实端口未接线".into())
}

pub(crate) fn inventory_query_required() -> Error {
    Error::ValidationError("库存查询必须输出完整对象".into())
}

pub(crate) fn inventory_staff_failed() -> Error {
    Error::Internal("库存调整人员事实端口未接线".into())
}

pub(crate) fn matching_sku_ids_product_failed() -> Error {
    Error::Internal("商品搜索端口未接线".into())
}

pub(crate) fn object_required() -> Error {
    Error::ValidationError("操作对象标识不能为空".into())
}

pub(crate) fn persist_failed() -> Error {
    Error::Internal("审计端口未接线".into())
}

pub(crate) fn product_failed() -> Error {
    Error::Internal("商品事实端口未接线".into())
}

pub(crate) fn warehouse_failed() -> Error {
    Error::Internal("仓库事实端口未接线".into())
}
