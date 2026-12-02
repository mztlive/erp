use crate::Error;

pub(crate) fn procurement_warehouse_disallowed() -> Error {
    Error::ValidationError("采购入库单的目标仓库已冻结，不能在过账时变更".into())
}
