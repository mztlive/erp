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

pub(crate) fn purchase_return_total_overflow() -> persistence_core::Error {
    persistence_core::Error::EntityMetadataOutOfRange("采购退货总数超限")
}

pub(crate) fn return_page_number_limit() -> Error {
    Error::ValidationError("页码超出上限".into())
}

pub(crate) fn finance_root_identity_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务对象缺少身份".into())
}

pub(crate) fn finance_root_version_invalid() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务对象缺少有效版本".into())
}

pub(crate) fn funds_reversal_resource_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知资金冲正资源".into())
}

pub(crate) fn reversal_original_funds_identity_invalid() -> erp_identity::Error {
    erp_identity::Error::ValidationError("冲正原款单身份缺失或无效".into())
}
