use crate::Error;

pub(crate) fn command_invalid() -> Error {
    Error::Internal("供应链命令收据格式无效".into())
}

pub(crate) fn submission_conflict() -> Error {
    Error::ConflictError("同一次提交已用于其他业务单据，请先查看原操作结果".into())
}

pub(crate) const COMMAND_RECEIPT_MISMATCH: &str = "同一操作号已用于不同提交，请重新发起操作";
