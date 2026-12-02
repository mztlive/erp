use crate::Error;

pub(crate) fn payment_conflict() -> Error {
    Error::ConflictError("充值银行流水对应多个付款，请核对原始证据".into())
}
