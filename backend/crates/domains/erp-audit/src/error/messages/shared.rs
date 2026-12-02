use crate::Error;

pub(crate) fn prepare_business_log_invalid() -> Error {
    Error::ValidationError("业务审计目标不能为空".into())
}

pub(crate) fn record_mismatch() -> Error {
    Error::ValidationError("审计记录与本次操作不一致，请联系管理员".into())
}
