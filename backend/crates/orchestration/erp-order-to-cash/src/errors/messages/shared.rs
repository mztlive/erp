use crate::Error;

pub(crate) fn customer_not_found_or_inaccessible() -> Error {
    Error::NotFound("客户不存在或无权查看".into())
}

pub(crate) fn sales_order_not_found() -> Error {
    Error::NotFound("销售单不存在".into())
}

pub(crate) fn submission_unavailable() -> Error {
    Error::ValidationError("无法确认提交人账号，请重新登录后再提交".into())
}
