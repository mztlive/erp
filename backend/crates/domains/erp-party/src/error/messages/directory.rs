use crate::Error;

pub(crate) fn data_scope_changed() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：数据范围已变化，请从第一页重新查询".into())
}
