//! 退货逆向领域错误，并保留原唯一索引冲突映射。

pub(crate) mod formatting;

pub(crate) mod messages;

use application_core::{ValidationIssues, impl_application_error_conversions, impl_domain_error_class};
use persistence_core::impl_repository_error;
use tracing::debug;

/// Returns-domain result alias.
pub type Result<T> = std::result::Result<T, Error>;

impl_application_error_conversions!(Error);

/// Returns order and revision errors.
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

    /// 保留给 web-api 边界映射的回款重复变体：本域 `From<persistence_core::Error>`
    /// 统一走 `ConflictError`（键上下文无法恢复资源语义），本变体不断言新的构造点。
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

    #[error("操作结果暂无法确认，请查询当前状态后再决定是否重试")]
    OutcomeUnknown(#[source] persistence_core::Error),

    #[error("数据库错误：{0}")]
    RepositoryError(persistence_core::Error),
}

impl_domain_error_class!(Error);

impl From<erp_identity::Error> for Error {
    // 保留身份授权的错误类别与原始载荷。
    fn from(error: erp_identity::Error) -> Self {
        match error {
            erp_identity::Error::Internal(v) | erp_identity::Error::Rbac(v) => Self::Internal(v),
            erp_identity::Error::NotFound(v) => Self::NotFound(v),
            erp_identity::Error::ValidationError(v) => Self::ValidationError(v),
            erp_identity::Error::InvalidInput(v) => Self::InvalidInput(v),
            erp_identity::Error::BusinessLogicError(v) => Self::BusinessLogicError(v),
            erp_identity::Error::ConflictError(v) => Self::ConflictError(v),
            erp_identity::Error::Forbidden(v) => Self::Forbidden(v),
            erp_identity::Error::Unauthenticated(v) => Self::Unauthenticated(v),
            erp_identity::Error::Logic(v) => Self::Logic(v),
            erp_identity::Error::ReceiptDuplicate(v) => Self::ReceiptDuplicate(v),
            erp_identity::Error::TransientTransaction(v) => Self::TransientTransaction(v),
            erp_identity::Error::OutcomeUnknown(v) => Self::OutcomeUnknown(v),
            erp_identity::Error::RepositoryError(v) => Self::RepositoryError(v),
        }
    }
}

impl_repository_error!(
    Error,
    duplicate = |error| { Error::ConflictError(duplicate_key_conflict_message(&error)) }
);

// 将唯一键冲突映射为面向用户的冲突提示。
fn duplicate_key_conflict_message(error: &persistence_core::Error) -> String {
    duplicate_index_conflict_message(error.duplicate_index_name())
}

// 将退货逆向域唯一索引名称映射为面向用户的冲突提示。
//
// 退货逆向单号与明细唯一索引保持原通用冲突文案；用户文案不泄漏键细节，
// 索引名只进 tracing 日志上下文。
fn duplicate_index_conflict_message(index_name: Option<&str>) -> String {
    debug!(index_name = ?index_name, "唯一冲突保持通用用户文案");
    "数据已存在，请勿重复提交".to_string()
}

erp_query_error::impl_query_error_conversion!(Error);

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use super::Error;

    #[test]
    fn returns_unique_conflicts_keep_original_messages() {
        let generic = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(generic.class(), ErrorClass::Conflict);
        assert_eq!(generic.to_string(), "数据冲突: 数据已存在，请勿重复提交");

        assert_eq!(
            super::duplicate_index_conflict_message(Some("uk_sales_return_cases_no")),
            "数据已存在，请勿重复提交"
        );
        assert_eq!(
            super::duplicate_index_conflict_message(Some("uk_customer_refunds_no")),
            "数据已存在，请勿重复提交"
        );
        assert_eq!(
            super::duplicate_index_conflict_message(Some("uk_payment_reversals_no")),
            "数据已存在，请勿重复提交"
        );
    }

    #[test]
    fn optimistic_lock_maps_to_conflict_refresh_message() {
        let error = Error::from(persistence_core::Error::OptimisticLockingError);
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 当前资料已有更新版本，请刷新核对后再试");
    }

    // 验证错误分类对照表：唯一冲突/乐观锁/瞬态事务恒为 Conflict，业务类恒为 BusinessRule。
    #[test]
    fn error_class_truth_table() {
        use persistence_core::Error as StoreError;

        let duplicate = Error::from(StoreError::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(duplicate.class(), ErrorClass::Conflict);
        assert!(matches!(duplicate, Error::ConflictError(_)));

        let transient =
            Error::from(StoreError::TransientTransactionConflict(MongoError::custom("transient")));
        assert_eq!(transient.class(), ErrorClass::Conflict);
        assert!(matches!(transient, Error::TransientTransaction(_)));

        for error in [
            Error::BusinessLogicError("规则".to_string()),
            Error::ValidationError("参数".to_string()),
            Error::NotFound("缺失".to_string()),
        ] {
            assert_eq!(error.class(), ErrorClass::BusinessRule);
        }

        for error in [Error::Forbidden("禁".to_string()), Error::Unauthenticated("未认证".to_string())] {
            assert_eq!(error.class(), ErrorClass::Forbidden);
        }

        assert_eq!(Error::Internal("内部".to_string()).class(), ErrorClass::Internal);
    }
}
