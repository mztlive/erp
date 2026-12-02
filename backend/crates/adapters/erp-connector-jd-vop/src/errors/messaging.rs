use erp_supply::ports::connector::common::ConnectorError;

use crate::mapping;

pub(crate) fn subscription_account_unverified() -> ConnectorError {
    mapping("京东消息订阅及消费账号尚未完整核验")
}

pub(crate) fn batch_limit_invalid() -> ConnectorError {
    mapping("消息批次上限无效")
}

pub(crate) fn source_message_id_invalid() -> ConnectorError {
    mapping("京东来源消息号无效")
}

pub(crate) fn source_message_id_missing() -> ConnectorError {
    mapping("京东消息缺少有效来源消息号")
}

pub(crate) const MESSAGE_TYPE_NOT_AUTHORIZED_CODE: &str = "JD_VOP_MESSAGE_TYPE_NOT_AUTHORIZED";

pub(crate) const MESSAGE_VALIDITY_UNKNOWN_CODE: &str = "JD_VOP_MESSAGE_VALIDITY_UNKNOWN";

pub(crate) const MESSAGE_CONTENT_MISSING_CODE: &str = "JD_VOP_MESSAGE_CONTENT_MISSING";

pub(crate) const POOL_BASELINE_REQUIRED_CODE: &str = "JD_VOP_POOL_BASELINE_REQUIRED";

pub(crate) const MESSAGE_TYPE_UNSUPPORTED_CODE: &str = "JD_VOP_MESSAGE_TYPE_UNSUPPORTED";

pub(crate) const MESSAGE_ENVELOPE_CONFLICT_CODE: &str = "JD_VOP_MESSAGE_ENVELOPE_CONFLICT";

pub(crate) const MESSAGE_TARGET_INVALID_CODE: &str = "JD_VOP_MESSAGE_TARGET_INVALID";

pub(crate) const MESSAGE_TARGET_MISSING_CODE: &str = "JD_VOP_MESSAGE_TARGET_MISSING";

pub(crate) const ADDRESS_NOTICE_INVALID_CODE: &str = "JD_VOP_ADDRESS_NOTICE_INVALID";

pub(crate) const MESSAGE_TYPE_INVALID_CODE: &str = "JD_VOP_MESSAGE_TYPE_INVALID";

pub(crate) const MESSAGE_SCALAR_INVALID_CODE: &str = "JD_VOP_MESSAGE_SCALAR_INVALID";

pub(crate) const MESSAGE_CONTENT_INVALID_CODE: &str = "JD_VOP_MESSAGE_CONTENT_INVALID";
