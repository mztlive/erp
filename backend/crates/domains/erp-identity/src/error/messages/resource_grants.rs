use crate::Error;

pub(crate) fn claimed_event_not_found() -> Error {
    Error::NotFound("授权事件不存在".into())
}

pub(crate) fn revision_overflow() -> Error {
    Error::Internal("版本溢出".into())
}

pub(crate) fn revision_update_required() -> Error {
    Error::Internal("授权版本更新必须使用快照事务".into())
}

pub(crate) fn source_transaction_required() -> Error {
    Error::Internal("来源审计必须使用快照事务".into())
}

pub(crate) fn time_overflow() -> Error {
    Error::ValidationError("时间溢出".into())
}

pub(crate) fn token_required() -> Error {
    Error::ValidationError("领取令牌不能为空".into())
}

pub(crate) fn transaction_required() -> Error {
    Error::Internal("事件完成必须使用事务".into())
}
