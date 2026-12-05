//! 应用错误类型、稳定码和持久化错误映射合同。

mod approval_code;
pub mod duplicate;
mod procurement_compat;
mod workflow_compat;
use application_core::{ErrorClass, ValidationIssues};
pub use approval_code::ErrorCode as WorkflowErrorCode;

/// 用例交付给调用方的结果。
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

    /// 业务提交已完成，返回结果暂不可读取。
    #[error("操作已提交，但当前无法读取结果，请稍后查询处理状态")]
    CommittedResultUnavailable(String),

    #[error("数据库错误：{0}")]
    RepositoryError(#[source] persistence_core::Error),

    #[error("{0}")]
    Coded(WorkflowErrorCode),
}

application_core::impl_application_error_conversions!(Error);
persistence_core::impl_repository_error!(
    Error,
    duplicate = |error| {
        Error::ConflictError(duplicate::conflict_message(error.duplicate_index_name()).to_owned())
    }
);

impl Error {
    /// 按类型返回业务失败分类。
    pub const fn class(&self) -> ErrorClass {
        match self {
            Self::Internal(_)
            | Self::Rbac(_)
            | Self::Logic(_)
            | Self::OutcomeUnknown(_)
            | Self::CommittedResultUnavailable(_) => ErrorClass::Internal,
            Self::RepositoryError(source) => match source {
                persistence_core::Error::DuplicateKey(_)
                | persistence_core::Error::OptimisticLockingError
                | persistence_core::Error::TransientTransactionConflict(_) => ErrorClass::Conflict,
                _ => ErrorClass::Internal,
            },
            Self::ConflictError(_) | Self::ReceiptDuplicate(_) | Self::TransientTransaction(_) => {
                ErrorClass::Conflict
            },
            Self::BusinessLogicError(_)
            | Self::ValidationError(_)
            | Self::InvalidInput(_)
            | Self::NotFound(_) => ErrorClass::BusinessRule,
            Self::Forbidden(_) | Self::Unauthenticated(_) => ErrorClass::Forbidden,
            Self::Coded(code) => code.class(),
        }
    }

    /// 调用方可使用已有的幂等回执恢复结果。
    pub const fn command_may_have_committed(&self) -> bool {
        matches!(
            self,
            Self::CommittedResultUnavailable(_)
                | Self::OutcomeUnknown(_)
                | Self::ReceiptDuplicate(_)
                | Self::TransientTransaction(_)
        )
    }

    /// 保留审批的稳定错误码供协议层分类。
    pub const fn from_approval_code(code: WorkflowErrorCode) -> Self {
        Self::Coded(code)
    }

    /// 上层需要按机器可读分类处理失败时，返回对应的稳定应用错误码。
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

impl From<erp_permissions::ParsePermissionError> for Error {
    fn from(error: erp_permissions::ParsePermissionError) -> Self {
        Self::ValidationError(error.to_string())
    }
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::Internal(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Self::Internal(message.to_owned())
    }
}

impl From<mongodb::error::Error> for Error {
    fn from(error: mongodb::error::Error) -> Self {
        persistence_core::Error::from(error).into()
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Internal(error.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Internal(error.to_string())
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
    fn command_recovery_preserves_the_failure_category_and_private_detail() {
        let committed = Error::CommittedResultUnavailable("private read failure".into());
        assert!(committed.command_may_have_committed());
        assert_eq!(committed.to_string(), "操作已提交，但当前无法读取结果，请稍后查询处理状态");
        assert!(
            matches!(committed, Error::CommittedResultUnavailable(detail) if detail == "private read failure")
        );

        let receipt = Error::ReceiptDuplicate(named_duplicate("receipt-index"));
        assert!(receipt.command_may_have_committed());
        assert!(
            matches!(receipt, Error::ReceiptDuplicate(source) if source.duplicate_index_name() == Some("receipt-index"))
        );

        for source in [
            persistence_core::Error::CommitOutcomeUnknown(MongoError::custom("unknown commit")),
            persistence_core::Error::TransientTransactionConflict(MongoError::custom("transient conflict")),
        ] {
            let error = Error::from(source);
            assert!(error.command_may_have_committed());
            assert!(std::error::Error::source(&error).is_some());
        }

        assert!(!Error::from(named_duplicate("unknown_index")).command_may_have_committed());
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
