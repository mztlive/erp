use crate::Error;

pub(crate) fn inventory_not_found() -> Error {
    Error::BusinessLogicError("库存余额行不存在".into())
}
