use crate::Error;

pub(crate) fn prepare_delivery_update_requires_draft() -> Error {
    Error::ConflictError("只有草稿状态的发货单可以修改包裹".into())
}
