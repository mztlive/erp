use crate::Error;

pub(crate) fn customer_not_found() -> Error {
    Error::NotFound("客户不存在".into())
}
