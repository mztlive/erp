use crate::Error;

pub(crate) fn command_invalid() -> Error {
    Error::Internal("业务命令收据格式无效".into())
}

pub(crate) fn submission_conflict() -> Error {
    Error::ConflictError("同一操作号已用于不同提交，请重新发起操作".into())
}
