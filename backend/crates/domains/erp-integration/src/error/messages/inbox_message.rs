use crate::Error;

pub(crate) fn inbox_detail_not_found() -> Error {
    Error::NotFound("消息不存在".into())
}
