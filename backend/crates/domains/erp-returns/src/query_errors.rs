use erp_query_error::Error;

use crate::error::messages::{customer_refund, payment_reversal, receipt_reversal, supplier_refund};

pub fn purchase_return_not_found() -> Error {
    Error::NotFound("采购退货单不存在".into())
}

pub fn customer_refund_not_found() -> Error {
    Error::NotFound(customer_refund::CUSTOMER_REFUND_NOT_FOUND.into())
}

pub fn payment_reversal_not_found() -> Error {
    Error::NotFound(payment_reversal::PAYMENT_REVERSAL_NOT_FOUND.into())
}

pub fn receipt_reversal_not_found() -> Error {
    Error::NotFound(receipt_reversal::RECEIPT_REVERSAL_NOT_FOUND.into())
}

pub fn supplier_refund_not_found() -> Error {
    Error::NotFound(supplier_refund::SUPPLIER_REFUND_NOT_FOUND.into())
}
