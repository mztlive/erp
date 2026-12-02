use crate::Error;

pub(crate) fn catalog_changed() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：目录已变化，请重新查询".into())
}

pub(crate) fn scope_revision_required() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：后续页必须提供范围版本".into())
}

pub(crate) fn warehouse_limit_limit_exceeded() -> Error {
    Error::ValidationError("仓库总数超过上限".into())
}

pub(crate) fn warehouse_scope_changed() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：仓库范围已变化".into())
}
