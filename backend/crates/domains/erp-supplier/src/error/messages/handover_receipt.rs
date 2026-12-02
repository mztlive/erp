use crate::Error;

pub(crate) fn supplier_command_invalid() -> Error {
    Error::Internal("供应商交接命令回执无效".into())
}

pub(crate) fn supplier_handover_conflict() -> Error {
    Error::ConflictError("同一提交标识已用于不同的供应商交接，请刷新页面后重试".into())
}

pub(crate) fn capability_handover_conflict() -> Error {
    Error::ConflictError("同一提交标识已用于不同的能力交接，请刷新页面后重试".into())
}
