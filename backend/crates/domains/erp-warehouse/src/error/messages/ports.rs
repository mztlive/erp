use crate::Error;

pub(crate) fn handler_identity_failed() -> Error {
    Error::Internal("身份端口未接线".into())
}

pub(crate) fn object_required() -> Error {
    Error::ValidationError("操作对象标识不能为空".into())
}

pub(crate) fn persist_failed() -> Error {
    Error::Internal("审计端口未接线".into())
}
