use crate::Error;

pub(crate) fn ensure_registered_failed() -> Error {
    Error::Internal("业务单据端口未接线".into())
}

pub(crate) fn object_number_required() -> Error {
    Error::ValidationError("业务对象编号不能为空，请检查后重试".into())
}

pub(crate) fn persist_failed() -> Error {
    Error::Internal("审计端口未接线".into())
}
