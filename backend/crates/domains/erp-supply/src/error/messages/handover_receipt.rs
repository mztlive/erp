use crate::Error;

pub(crate) fn command_receipt_invalid() -> Error {
    Error::Internal("供给交接命令回执无效".into())
}

pub(crate) fn submission_mismatch() -> Error {
    Error::ConflictError("本次供给交接与之前提交的内容不一致，请先查询原交接结果".into())
}
