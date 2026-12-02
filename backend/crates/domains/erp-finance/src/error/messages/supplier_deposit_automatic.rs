use crate::Error;

pub(crate) fn procurement_limit_limit_exceeded() -> Error {
    Error::BusinessLogicError("本采购已批准余额申请超过上限，请指定出纳核查".into())
}
