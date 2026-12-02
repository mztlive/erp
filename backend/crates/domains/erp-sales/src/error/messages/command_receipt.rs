use crate::Error;

pub(crate) fn command_conflict() -> Error {
    Error::ConflictError("同一操作号已用于不同的销售命令".into())
}

pub(crate) fn command_receipt_invalid() -> Error {
    Error::Internal("销售命令回执格式无效".into())
}

pub(crate) fn command_receipt_mismatch() -> Error {
    Error::Internal("销售命令回执与业务对象不一致".into())
}

pub(crate) fn key_trim_invalid() -> Error {
    Error::ValidationError("操作号不能为空".into())
}
