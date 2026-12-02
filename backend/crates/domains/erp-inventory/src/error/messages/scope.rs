use crate::Error;

pub(crate) fn scope_revision_invalid() -> Error {
    Error::ValidationError("范围版本非法".into())
}

pub(crate) fn staff_disallowed() -> Error {
    Error::ValidationError("人员筛选不得使用 me".into())
}
