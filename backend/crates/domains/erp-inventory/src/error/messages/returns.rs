use crate::Error;

pub(crate) fn post_reship_with_store_warehouse_inventory_unavailable() -> Error {
    Error::BusinessLogicError("目标仓库可用库存不足，无法补发；请先处理库存或改走其他方式".into())
}

pub(crate) fn quantity_disallowed() -> Error {
    Error::ValidationError("入库与不合格隔离数量均不得为负".into())
}

pub(crate) fn quantity_must_be_positive() -> Error {
    Error::ValidationError("入库数量必须大于 0".into())
}

pub(crate) fn warehouse_inventory_blocked() -> Error {
    Error::BusinessLogicError("目标仓库不合格隔离库存不足，请刷新后重试采购退货出库".into())
}

pub(crate) fn warehouse_inventory_not_found() -> Error {
    Error::BusinessLogicError("目标仓库库存余额不存在，无法执行采购退货出库".into())
}

pub(crate) fn warehouse_inventory_unavailable() -> Error {
    Error::BusinessLogicError("目标仓库可用库存不足，无法执行采购退货出库".into())
}

pub(crate) fn warehouse_product_unavailable() -> Error {
    Error::BusinessLogicError("目标仓库无该商品可用库存，无法补发；请先处理库存或改走其他方式".into())
}

pub(crate) const REPLACEMENT_QUANTITY_NOT_POSITIVE: &str = "补发数量必须大于 0";

pub(crate) const RETURN_ISSUE_QUANTITY_NOT_POSITIVE: &str = "退货出库数量必须大于 0";
