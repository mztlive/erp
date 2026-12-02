use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::error;

pub(crate) fn dgss_approved_price_mismatch() -> ConnectorError {
    error(
        SupplierFailureClass::BusinessRejected,
        "DGSS_APPROVED_PRICE_MISMATCH",
        "供应商报价超出或不符合已批准成本",
    )
}

pub(crate) fn dgss_create_result_unknown() -> ConnectorError {
    error(
        SupplierFailureClass::ResultUnknown,
        "DGSS_CREATE_RESULT_UNKNOWN",
        "供应商可能已创建订单，须按原我方单号调查",
    )
}

pub(crate) fn dgss_payment_result_unknown() -> ConnectorError {
    error(
        SupplierFailureClass::ResultUnknown,
        "DGSS_PAYMENT_RESULT_UNKNOWN",
        "供应商支付确认响应无法核实，须查询原订单",
    )
}
