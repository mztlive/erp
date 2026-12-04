use erp_query_error::Error;

use crate::error::messages::purchase_order;

pub fn purchase_change_not_found() -> Error {
    Error::NotFound(purchase_order::PROCUREMENT_CHANGE_ORDER_CHANGED.into())
}

pub fn purchase_order_not_found() -> Error {
    purchase_order::load_order_by_id_purchase_order_not_found().into()
}

pub fn purchase_order_not_visible() -> Error {
    Error::NotFound("采购单不存在或无权查看".into())
}

pub fn purchase_order_payment_request_limit() -> Error {
    Error::ValidationError("本采购单付款申请过多，请联系管理员核对".into())
}
