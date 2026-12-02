use crate::Error;

pub(crate) fn procurement_not_found() -> Error {
    Error::NotFound(PURCHASE_RECEIPT_NOT_FOUND.into())
}

pub(crate) fn shipment_not_found() -> Error {
    Error::NotFound(SHIPMENT_NOT_FOUND.into())
}

pub(crate) fn update_revision_conflict() -> Error {
    Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
}

pub(crate) const SHIPMENT_NOT_FOUND: &str = "发货单不存在";

pub(crate) const PURCHASE_RECEIPT_NOT_FOUND: &str = "采购入库单不存在";
