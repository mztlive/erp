use crate::Error;

pub(crate) fn inventory_withdraw_failed() -> Error {
    Error::ConflictError("库存调整撤回记录异常，请刷新后重试".into())
}
