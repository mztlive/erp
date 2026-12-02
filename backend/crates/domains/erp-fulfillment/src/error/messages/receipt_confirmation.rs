use crate::Error;

pub(crate) fn receiving_scope_exceeded() -> Error {
    Error::BusinessLogicError("原实际收货证据超过本次核验范围，请分批核对原单".into())
}
