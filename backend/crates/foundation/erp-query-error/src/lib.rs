//! 查询错误类型、稳定码和持久化错误映射合同。

mod approval_code;
mod domain;
pub mod duplicate;
use application_core::ValidationIssues;
pub use approval_code::ErrorCode as WorkflowErrorCode;

/// 跨域查询交付给调用方的结果。
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("系统内部错误: {0}")]
    Internal(String),

    #[error("数据不存在: {0}")]
    NotFound(String),

    #[error("参数验证失败: {0}")]
    ValidationError(String),

    /// 字段校验明细，跨边界不得压成字符串。
    #[error(transparent)]
    InvalidInput(#[from] ValidationIssues),

    #[error("业务逻辑错误: {0}")]
    BusinessLogicError(String),

    #[error("数据冲突: {0}")]
    ConflictError(String),

    #[error("数据冲突: 数据已存在，请勿重复提交")]
    ReceiptDuplicate(#[source] persistence_core::Error),

    #[error("数据冲突: 并发事务冲突，请重试")]
    TransientTransaction(#[source] persistence_core::Error),

    #[error("权限不足: {0}")]
    Forbidden(String),

    #[error("认证失败: {0}")]
    Unauthenticated(String),

    #[error(transparent)]
    Logic(#[from] erp_core::Error),

    #[error("RBAC 错误: {0}")]
    Rbac(String),

    #[error("操作结果暂无法确认，请查询当前状态后再决定是否重试")]
    OutcomeUnknown(#[source] persistence_core::Error),

    #[error("数据库错误：{0}")]
    RepositoryError(persistence_core::Error),

    #[error("{0}")]
    Coded(WorkflowErrorCode),
}

application_core::impl_application_error_conversions!(Error);
persistence_core::impl_repository_error!(
    Error,
    duplicate = |error| {
        let message =
            error.duplicate_index_name().and_then(duplicate::message).unwrap_or("数据已存在，请勿重复提交");
        Error::ConflictError(message.to_owned())
    }
);

impl Error {
    /// 保留审批的稳定错误码供协议层分类。
    pub const fn from_approval_code(code: WorkflowErrorCode) -> Self {
        Self::Coded(code)
    }

    /// 上层需要按机器可读分类处理失败时，返回读模型错误对应的稳定应用错误码。
    ///
    /// # 返回
    /// 仅结构化错误返回稳定码；普通业务文案不得被反向解析。`Coded` 为 `Some`，其余变体为 `None`。
    pub const fn code(&self) -> Option<WorkflowErrorCode> {
        match self {
            Self::Coded(code) => Some(*code),
            _ => None,
        }
    }

    pub fn data_scope_changed(detail: &str) -> Self {
        Self::ConflictError(format!("DATA_SCOPE_CHANGED：{detail}"))
    }

    pub fn data_scope_requires_refresh() -> Self {
        Self::data_scope_changed("数据范围已变化，请从第一页刷新")
    }

    pub fn data_scope_or_document_changed() -> Self {
        Self::data_scope_changed("数据范围或业务单据已变化，请刷新")
    }
}

impl From<application_core::ScopeVersionError> for Error {
    fn from(error: application_core::ScopeVersionError) -> Self {
        Self::data_scope_changed(error.detail())
    }
}

#[cfg(test)]
mod tests {
    use mongodb::error::Error as MongoError;

    use super::Error;

    fn named_duplicate(index: &str) -> persistence_core::Error {
        use mongodb::error::{ErrorKind, WriteError, WriteFailure};
        let write: WriteError = serde_json::from_value(serde_json::json!({
            "code": 11000,
            "codeName": "DuplicateKey",
            "errmsg": format!("E11000 duplicate key error index: {index} dup key: {{}}"),
            "errInfo": null,
        }))
        .expect("Mongo write error fixture");
        persistence_core::Error::from(MongoError::from(ErrorKind::Write(WriteFailure::WriteError(write))))
    }

    #[test]
    fn unknown_and_retired_duplicates_remain_ordinary_conflict() {
        for index in [
            "unknown_index",
            "uk_procurement_confirmation_lines_confirmation_line",
            "uk_procurement_confirmation_lines_active_confirmation_line",
            "uk_product_publication_revisions_publication_revision",
        ] {
            let error = Error::from(named_duplicate(index));
            assert!(matches!(&error, Error::ConflictError(message) if message == "数据已存在，请勿重复提交"));
        }
    }

    #[test]
    fn validator_conversion_preserves_field_path() {
        let mut source = validator::ValidationErrors::new();
        source.add("field", validator::ValidationError::new("invalid"));
        assert!(
            matches!(Error::from(source), Error::InvalidInput(issues) if issues.fields().contains_key("field"))
        );
    }

    #[test]
    fn missing_page_version_preserves_conflict_message() {
        let error = Error::from(application_core::ensure_deep_page(2, None).unwrap_err());
        assert!(
            matches!(error, Error::ConflictError(message) if message == "DATA_SCOPE_CHANGED：请从第一页刷新后继续查询")
        );
    }
}
