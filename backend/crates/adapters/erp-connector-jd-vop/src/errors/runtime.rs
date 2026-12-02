use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::{error, mapping};

pub(crate) fn new_invalid() -> ConnectorError {
    mapping("京东接入设置不完整，请联系管理员核对连接配置")
}

pub(crate) fn disabled() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "JD_VOP_DISABLED",
        "尚未登记京东接入设置，请联系管理员完成配置",
    )
}

pub(crate) fn creation_disabled() -> ConnectorError {
    error(
        SupplierFailureClass::BusinessRejected,
        "JD_VOP_CREATION_DISABLED",
        "请先启用自动下单并完成连接检查",
    )
}

pub(crate) fn configuration_generate_failed() -> ConnectorError {
    mapping("京东配置引用生成失败")
}

pub(crate) fn funds_account_mismatch() -> ConnectorError {
    error(
        SupplierFailureClass::BusinessRejected,
        "JD_VOP_FUNDS_ACCOUNT_MISMATCH",
        "预存款账户与已核实的京东资金账号不一致",
    )
}

pub(crate) fn capability_metadata_unsupported() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "JD_VOP_CAPABILITY_METADATA_UNSUPPORTED",
        "商品池读取不能代替完整接口授权核验",
    )
}

pub(crate) fn manual_reference_unsupported() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "JD_VOP_MANUAL_REFERENCE_UNSUPPORTED",
        "京东接入设置由管理员维护，请联系管理员核对连接配置",
    )
}

pub(crate) fn binding_invalid() -> ConnectorError {
    error(
        SupplierFailureClass::MappingError,
        "JD_VOP_BINDING_INVALID",
        "京东接口账号或配置绑定已变化，请重新核对连接",
    )
}
