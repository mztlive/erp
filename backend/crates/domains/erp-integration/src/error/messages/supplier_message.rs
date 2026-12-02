use crate::Error;

pub(crate) const DEFER_APPLICATION_NORMALIZE_REQUIRED_TEXT: &str = "错误码不能为空";
pub(crate) fn supplier_connection_owner_mismatch() -> Error {
    Error::ConflictError("供应商消息账号或连接归属冲突".into())
}

pub(crate) fn supplier_disallowed() -> Error {
    Error::BusinessLogicError("供应商消息不允许重新执行业务补查".into())
}

pub(crate) fn supplier_handle_disallowed() -> Error {
    Error::BusinessLogicError("供应商消息处理状态不允许此操作".into())
}

pub(crate) fn supplier_invalid() -> Error {
    Error::ValidationError("供应商消息刷新意图无效".into())
}

pub(crate) const SUPPLIER_MESSAGE_NORMALIZE_REQUIRED_TEXT: &str = "错误码过长";
pub(crate) fn validate_data_supplier_invalid() -> Error {
    Error::ValidationError("供应商消息身份或证据长度无效".into())
}
