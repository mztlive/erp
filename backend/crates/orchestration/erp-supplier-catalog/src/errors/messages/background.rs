use crate::Error;

pub(crate) fn catalog_blocked() -> Error {
    Error::BusinessLogicError("本页部分目录计划未确认，请核对原连接任务".into())
}

pub(crate) fn product_forbidden() -> Error {
    Error::Forbidden("商品自动同步授权人已失效，请重新授权同步".into())
}
