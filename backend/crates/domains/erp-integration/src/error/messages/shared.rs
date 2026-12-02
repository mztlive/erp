use crate::Error;

pub(crate) fn organization_required() -> Error {
    Error::ValidationError("包含下级时必须提供组织筛选".into())
}

pub(crate) fn scope_revision_invalid() -> Error {
    Error::ValidationError("范围版本非法".into())
}
