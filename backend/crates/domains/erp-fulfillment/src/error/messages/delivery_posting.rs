use crate::Error;

pub(crate) fn prepare_delivery_posting_requires_draft() -> Error {
    Error::ConflictError("只有草稿状态的发货单可以过账".into())
}

pub(crate) fn shipment_revision_changed() -> Error {
    Error::ConflictError("发货单版本已变化，请刷新后重试".into())
}

pub(crate) fn shipment_unavailable() -> Error {
    Error::ValidationError("发货单没有行，无法过账".into())
}
