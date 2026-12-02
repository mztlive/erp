use crate::Error;

pub(crate) fn approval_mismatch() -> Error {
    Error::ConflictError("审批取消结构化事实与终态不一致".into())
}
