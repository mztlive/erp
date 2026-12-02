use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::error;

pub(crate) fn dgss_geocode_required() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "DGSS_GEOCODE_REQUIRED",
        "蛋糕叔叔下单需要明确的城市、区县与百度坐标",
    )
}

pub(crate) fn dgss_spec_not_visible() -> ConnectorError {
    error(SupplierFailureClass::BusinessRejected, "DGSS_SPEC_NOT_VISIBLE", "供应商当前商品未包含所选规格")
}

pub(crate) fn dgss_delivery_rejected() -> ConnectorError {
    error(SupplierFailureClass::BusinessRejected, "DGSS_DELIVERY_REJECTED", "供应商不配送此地址或商品")
}

pub(crate) fn dgss_no_delivery_slot() -> ConnectorError {
    error(SupplierFailureClass::BusinessRejected, "DGSS_NO_DELIVERY_SLOT", "供应商没有合法配送选项")
}

pub(crate) fn dgss_address_result_unknown() -> ConnectorError {
    error(
        SupplierFailureClass::ResultUnknown,
        "DGSS_ADDRESS_RESULT_UNKNOWN",
        "供应商可能已创建地址，须调查原地址准备动作",
    )
}

pub(crate) fn dgss_address_recovery_unsupported() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "DGSS_ADDRESS_RECOVERY_UNSUPPORTED",
        "供应商未提供按原动作恢复地址的能力，须人工核验",
    )
}
