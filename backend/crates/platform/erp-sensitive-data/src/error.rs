//! 敏感资料读取和短时凭证的错误映射。

use erp_query_error::Error;

pub(crate) fn reveal_token_expired() -> Error {
    Error::ValidationError("查看敏感资料的授权已失效，请刷新页面后重新申请查看".into())
}

pub(crate) fn encryption_initialization_failed() -> Error {
    Error::Internal("敏感数据加密初始化失败".into())
}

pub(crate) fn nonce_generation_failed() -> Error {
    Error::Internal("敏感数据随机数生成失败".into())
}

pub(crate) fn decryption_initialization_failed() -> Error {
    Error::Internal("敏感数据解密初始化失败".into())
}

pub(crate) fn encryption_failed() -> Error {
    Error::Internal("敏感数据加密失败".into())
}

pub(crate) fn reveal_token_serialization_failed() -> Error {
    Error::Internal("敏感字段令牌序列化失败".into())
}

pub(crate) fn sensitive_data_unavailable() -> Error {
    Error::ValidationError("无法读取这项敏感资料，请联系管理员核对资料".into())
}

pub(crate) fn token_signing_initialization_failed() -> Error {
    Error::Internal("敏感字段令牌签名初始化失败".into())
}

pub(crate) fn invalid_reveal_token() -> Error {
    Error::ValidationError("查看敏感资料的凭证无效，请重新打开该资料页面".into())
}

pub(crate) fn token_verification_initialization_failed() -> Error {
    Error::Internal("敏感字段令牌验签初始化失败".into())
}
