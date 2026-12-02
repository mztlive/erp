use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::error;

pub(crate) fn protocol_required() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "JD_VOP_PROTOCOL_REQUIRED",
        "京东认证协议及账号授权尚未核验，请联系管理员补齐接入资料",
    )
}
