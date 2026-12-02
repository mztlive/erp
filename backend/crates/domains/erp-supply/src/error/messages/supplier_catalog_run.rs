use crate::Error;

pub(crate) fn catalog_settlement_incomplete() -> Error {
    Error::ConflictError("目录扫描尚未完成，不能结算成功".into())
}
