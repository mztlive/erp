use crate::Error;

pub(crate) fn ensure_message_exists_not_found() -> Error {
    Error::NotFound("关联消息不存在".into())
}
