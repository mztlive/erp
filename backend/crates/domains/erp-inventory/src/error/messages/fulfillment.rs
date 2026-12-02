use crate::Error;

pub(crate) fn inventory_not_found() -> Error {
    Error::BusinessLogicError("库存预占不存在".into())
}

pub(crate) fn inventory_shipment_not_found() -> Error {
    Error::BusinessLogicError("库存余额不存在，无法发货".into())
}

pub(crate) fn inventory_shipment_unavailable() -> Error {
    Error::BusinessLogicError("可用库存不足，无法发货".into())
}

pub(crate) fn inventory_unavailable() -> Error {
    Error::BusinessLogicError("可用库存不足，无法建立销售预占".into())
}

pub(crate) fn post_with_store_blocked() -> Error {
    Error::BusinessLogicError("仓发必须消耗有效预占".into())
}

pub(crate) fn quantity_status_unavailable() -> Error {
    Error::BusinessLogicError("预占数量不足或状态不符，无法消耗".into())
}

pub(crate) fn shipment_unavailable() -> Error {
    Error::BusinessLogicError("预占余额不足，无法发货".into())
}
