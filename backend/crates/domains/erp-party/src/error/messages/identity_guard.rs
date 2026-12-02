use crate::Error;

pub(crate) fn name_required() -> Error {
    Error::ValidationError("法定名称不能为空".into())
}

pub(crate) fn validation_transaction_required() -> Error {
    Error::Internal("主体身份校验必须位于写事务".into())
}
