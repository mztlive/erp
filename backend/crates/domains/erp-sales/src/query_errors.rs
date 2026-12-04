use erp_query_error::Error;

pub fn sales_order_not_found() -> Error {
    crate::Error::order_not_found().into()
}

pub fn sales_order_not_visible() -> Error {
    Error::NotFound("销售单不存在或无权查看".into())
}

pub fn source_sales_order_not_found() -> Error {
    Error::NotFound("来源销售单不存在".into())
}

pub(crate) fn sales_order_not_actionable() -> Error {
    Error::NotFound("销售单不存在或无权操作".into())
}

pub(crate) fn sales_order_access_permission_mismatch() -> Error {
    Error::ValidationError("销售访问器收到其他资源权限".into())
}
