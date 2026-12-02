use crate::Error;

pub(crate) fn configuration_field_not_configured() -> Error {
    Error::Internal("未配置敏感字段令牌能力".into())
}
