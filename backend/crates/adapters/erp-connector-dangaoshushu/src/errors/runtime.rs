use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::error;

pub(crate) fn dgss_connection_disabled() -> ConnectorError {
    error(SupplierFailureClass::BusinessRejected, "DGSS_CONNECTION_DISABLED", "请先开启该供应商的自动下单")
}

pub(crate) fn dgss_health_required() -> ConnectorError {
    error(
        SupplierFailureClass::BusinessRejected,
        "DGSS_HEALTH_REQUIRED",
        "接口配置尚未通过连接测试，不能用于业务调用",
    )
}

pub(crate) fn dgss_connector_type_mismatch() -> ConnectorError {
    error(SupplierFailureClass::CapabilityGap, "DGSS_CONNECTOR_TYPE_MISMATCH", "连接未选择蛋糕叔叔 API")
}

pub(crate) fn dgss_reference_ticket_invalid() -> ConnectorError {
    error(
        SupplierFailureClass::AuthSignature,
        "DGSS_REFERENCE_TICKET_INVALID",
        "本次选择的供应商资料已经失效，请刷新后重新选择",
    )
}

pub(crate) fn dgss_config_invalid() -> ConnectorError {
    error(
        SupplierFailureClass::MappingError,
        "DGSS_CONFIG_INVALID",
        "蛋糕叔叔接入配置不完整，请联系管理员核对",
    )
}

pub(crate) fn dgss_disabled() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "DGSS_DISABLED",
        "尚未登记蛋糕叔叔接入配置，请联系管理员完成配置",
    )
}

pub(crate) fn dgss_connection_binding() -> ConnectorError {
    error(
        SupplierFailureClass::AuthSignature,
        "DGSS_CONNECTION_BINDING",
        "供应商连接与已绑定的技术配置不一致，请在后台重新选择配置",
    )
}

pub(crate) fn dgss_business_profile_registry_unavailable() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "DGSS_BUSINESS_PROFILE_REGISTRY_UNAVAILABLE",
        "业务资料须由采购资料注册表核验",
    )
}

pub(crate) const BRAND_METADATA_UNVERIFIED: &str = "品牌读取不能形成能力元数据验证证据";
