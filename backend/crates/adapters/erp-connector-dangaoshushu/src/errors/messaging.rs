use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::error;

pub(crate) fn dgss_callback_auth() -> ConnectorError {
    error(SupplierFailureClass::AuthSignature, "DGSS_CALLBACK_AUTH", "供应商推送渠道、签名或时间窗口无效")
}
