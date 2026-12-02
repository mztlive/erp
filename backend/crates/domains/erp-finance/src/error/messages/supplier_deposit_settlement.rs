use crate::Error;

pub(crate) fn automatic_settlement_entries_write_off_limit_limit_exceeded() -> Error {
    Error::BusinessLogicError("自动核销增加分录超过上限，请核对原采购应付".into())
}

pub(crate) fn automatic_settlement_offsets_write_off_limit_limit_exceeded() -> Error {
    Error::BusinessLogicError("自动核销历史抵销超过上限，请核对原采购应付".into())
}

pub(crate) fn write_off_limit_limit_exceeded() -> Error {
    Error::BusinessLogicError("自动核销历史分配超过上限，请核对原采购应付".into())
}
