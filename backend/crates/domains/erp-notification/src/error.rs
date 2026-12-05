/// 通知入口及收件箱错误。
pub(crate) mod messages;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("通知内容无效: {0}")]
    Invalid(&'static str),
    #[error("通知不存在")]
    NotFound,
    #[error("同一通知标识对应不同内容")]
    Conflict,
    #[error("通知渠道尚未配置")]
    ChannelUnavailable,
    #[error("通知渠道暂时不可用")]
    Retryable,
    #[error("通知渠道拒绝投递")]
    Rejected,
    #[error(transparent)]
    Repository(#[from] persistence_core::Error),
}

impl From<Error> for erp_query_error::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Invalid(message) => Self::ValidationError(message.into()),
            Error::NotFound => Self::NotFound(error.to_string()),
            Error::Repository(source) => Self::RepositoryError(source),
            other => Self::Internal(other.to_string()),
        }
    }
}

/// 通知域结果。
pub type Result<T> = std::result::Result<T, Error>;
