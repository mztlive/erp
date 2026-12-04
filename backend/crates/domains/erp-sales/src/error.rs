//! 销售领域应用错误，保留原有唯一索引冲突映射。

pub(crate) mod formatting;

pub(crate) mod messages;

use application_core::{ErrorClass, ValidationIssues, impl_application_error_conversions};
use persistence_core::impl_repository_error;

/// 销售领域结果别名。
pub type Result<T> = std::result::Result<T, Error>;

impl_application_error_conversions!(Error);

/// Sales order, revision and selection errors.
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

    #[error("选品冲突: {0}")]
    SelectionConflict(String),

    #[error("选品已结束: {0}")]
    SelectionEnded(String),

    #[error("选品超限: {0}")]
    SelectionLimitExceeded(String),

    #[error("选品准备失败: {0}")]
    SelectionPrepareFailed(String),

    #[error("选品提交结果待核对: {0}")]
    SelectionPendingCheck(String),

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

impl From<erp_identity::Error> for Error {
    // 身份域授权错误进入销售用例时保留拒绝、冲突和基础设施故障各自的分类。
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
            other => Self::Internal(other.to_string()),
        }
    }
}

impl Error {
    /// 指定销售单不存在。
    pub fn order_not_found() -> Self {
        Self::NotFound("销售单不存在".into())
    }

    /// 返回 HTTP 映射使用的稳定错误分类；不得解析 Display 文本。
    /// 结果：`ConflictError` 与 `SelectionConflict` 为 `Conflict`。
    /// `BusinessLogicError`、`ValidationError`、`NotFound`、`SelectionEnded`、
    /// `SelectionLimitExceeded` 与 `SelectionPrepareFailed` 为 `BusinessRule`。
    /// `Forbidden` 与 `Unauthenticated` 为 `Forbidden`。
    /// `Internal`、`Logic` 与 `SelectionPendingCheck` 为 `Internal`。
    /// `RepositoryError`、`ReceiptDuplicate`、`TransientTransaction` 与
    /// `OutcomeUnknown` 按其持久化源错误分类：唯一键、乐观锁和瞬态事务冲突为
    /// `Conflict`，其余为 `Internal`。
    pub fn class(&self) -> ErrorClass {
        match self {
            Self::Internal(_) | Self::Logic(_) => ErrorClass::Internal,
            Self::RepositoryError(error) => persistence_error_class(error),
            Self::ConflictError(_) | Self::SelectionConflict(_) => ErrorClass::Conflict,
            Self::ReceiptDuplicate(error) | Self::TransientTransaction(error) => {
                persistence_error_class(error)
            },
            Self::BusinessLogicError(_)
            | Self::ValidationError(_)
            | Self::InvalidInput(_)
            | Self::NotFound(_)
            | Self::SelectionEnded(_)
            | Self::SelectionLimitExceeded(_)
            | Self::SelectionPrepareFailed(_) => ErrorClass::BusinessRule,
            Self::Forbidden(_) | Self::Unauthenticated(_) => ErrorClass::Forbidden,
            Self::OutcomeUnknown(error) => persistence_error_class(error),
            Self::SelectionPendingCheck(_) => ErrorClass::Internal,
        }
    }

    /// 选品版本冲突。
    /// 返回选品冲突错误。
    ///
    /// 输入约定：
    /// - `message`：冲突说明
    pub fn selection_conflict(message: impl Into<String>) -> Self {
        Self::SelectionConflict(message.into())
    }

    /// 选品结束态。
    /// 返回选品结束错误。
    ///
    /// 输入约定：
    /// - `message`：结束说明
    pub fn selection_ended(message: impl Into<String>) -> Self {
        Self::SelectionEnded(message.into())
    }

    /// 选品超限。
    /// 返回选品超限错误。
    ///
    /// 输入约定：
    /// - `message`：超限说明
    pub fn selection_limit(message: impl Into<String>) -> Self {
        Self::SelectionLimitExceeded(message.into())
    }

    /// 选品准备失败。
    /// 返回准备失败错误。
    ///
    /// 输入约定：
    /// - `message`：失败说明
    pub fn selection_prepare_failed(message: impl Into<String>) -> Self {
        Self::SelectionPrepareFailed(message.into())
    }

    /// 选品提交结果待核对。
    /// 返回待核对错误。
    ///
    /// 输入约定：
    /// - `message`：待核对说明
    pub fn selection_pending(message: impl Into<String>) -> Self {
        Self::SelectionPendingCheck(message.into())
    }
}

impl_repository_error!(
    Error,
    duplicate = |error| { Error::ConflictError(duplicate_key_conflict_message(&error)) }
);

// 销售仓储失败映射对外错误时用同一套分类，区分并发冲突、未知提交结果和其他内部故障。
//
// 唯一键冲突、乐观锁与瞬态事务冲突为可重试/冲突语义；未知提交结果与其它
// 仓储失败为内部错误。`Logic(erp_core::Error)` 不经过本函数：领域基元错误
// 无稳定分类（字符串负载或状态迁移），保持 `Internal`。
fn persistence_error_class(error: &persistence_core::Error) -> ErrorClass {
    match error {
        persistence_core::Error::DuplicateKey(_)
        | persistence_core::Error::OptimisticLockingError
        | persistence_core::Error::TransientTransactionConflict(_) => ErrorClass::Conflict,
        _ => ErrorClass::Internal,
    }
}

// 销售写入触发唯一键冲突时，从约束信息生成该记录对应的对外冲突提示。
fn duplicate_key_conflict_message(error: &persistence_core::Error) -> String {
    duplicate_index_conflict_message(error.duplicate_index_name())
}

// 由唯一索引名确定冲突提示；选品常见冲突精确提示原因，销售单和变更等沿用通用冲突文案。
//
// 销售订单、工作副本与变更唯一索引均保持原通用冲突文案。
// 选品唯一索引映射为明确的选品冲突语义，不得用通用操作失败覆盖。
fn duplicate_index_conflict_message(index_name: Option<&str>) -> String {
    match index_name {
        Some("uk_sales_selection_proposals_book") => "一本选品册只能关联一份销售方案".to_string(),
        Some("uk_sales_selection_proposals_no") => "销售方案编号已存在".to_string(),
        Some("uk_sales_selection_idempotency_key") => {
            "本次选品操作与之前提交的内容不一致，请先查询原操作结果".to_string()
        },
        Some("uk_sales_selection_display_book_combo") => "同一组合已存在，不得重复陈列".to_string(),
        _ => "数据已存在，请勿重复提交".to_string(),
    }
}

impl From<Error> for erp_query_error::Error {
    // 读模型向上交付错误时，把销售领域错误映射为应用错误，选品 variants 按冲突/业务规则/内部归类。
    fn from(error: Error) -> Self {
        match error {
            Error::Internal(payload) => Self::Internal(payload),
            Error::NotFound(payload) => Self::NotFound(payload),
            Error::ValidationError(payload) => Self::ValidationError(payload),
            Error::InvalidInput(payload) => Self::InvalidInput(payload),
            Error::BusinessLogicError(payload) => Self::BusinessLogicError(payload),
            Error::ConflictError(payload) => Self::ConflictError(payload),
            Error::SelectionConflict(payload) => Self::ConflictError(payload),
            Error::SelectionEnded(payload) => Self::BusinessLogicError(payload),
            Error::SelectionLimitExceeded(payload) => Self::BusinessLogicError(payload),
            Error::SelectionPrepareFailed(payload) => Self::BusinessLogicError(payload),
            Error::SelectionPendingCheck(payload) => Self::Internal(payload),
            Error::ReceiptDuplicate(payload) => Self::ReceiptDuplicate(payload),
            Error::TransientTransaction(payload) => Self::TransientTransaction(payload),
            Error::Forbidden(payload) => Self::Forbidden(payload),
            Error::Unauthenticated(payload) => Self::Unauthenticated(payload),
            Error::Logic(payload) => Self::Logic(payload),
            Error::OutcomeUnknown(payload) => Self::OutcomeUnknown(payload),
            Error::RepositoryError(payload) => Self::RepositoryError(payload),
        }
    }
}

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use super::Error;

    #[test]
    fn sales_unique_conflicts_keep_original_messages() {
        let generic = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(generic.class(), ErrorClass::Conflict);
        assert_eq!(generic.to_string(), "数据冲突: 数据已存在，请勿重复提交");
        assert_eq!(
            super::duplicate_index_conflict_message(Some("uk_sales_orders_order_no")),
            "数据已存在，请勿重复提交"
        );
        assert_eq!(
            super::duplicate_index_conflict_message(Some("uk_sales_order_working_copies_active_per_purpose")),
            "数据已存在，请勿重复提交"
        );
        assert_eq!(
            super::duplicate_index_conflict_message(Some("uk_sales_change_orders_active_per_order_base")),
            "数据已存在，请勿重复提交"
        );
    }

    #[test]
    fn persistence_wrappers_delegate_source_classification() {
        let duplicate = persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key"));
        assert_eq!(Error::ReceiptDuplicate(duplicate).class(), ErrorClass::Conflict);

        let transient = persistence_core::Error::TransientTransactionConflict(MongoError::custom("t"));
        assert_eq!(Error::TransientTransaction(transient).class(), ErrorClass::Conflict);

        let unknown = persistence_core::Error::CommitOutcomeUnknown(MongoError::custom("u"));
        assert_eq!(Error::OutcomeUnknown(unknown).class(), ErrorClass::Internal);

        let database = persistence_core::Error::DatabaseError(MongoError::custom("db"));
        assert_eq!(Error::RepositoryError(database).class(), ErrorClass::Internal);
        let conflict_source = persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key"));
        assert_eq!(Error::RepositoryError(conflict_source).class(), ErrorClass::Conflict);

        let internal_source = persistence_core::Error::DatabaseError(MongoError::custom("db"));
        assert_eq!(Error::ReceiptDuplicate(internal_source).class(), ErrorClass::Internal);
        let conflict_source = persistence_core::Error::OptimisticLockingError;
        assert_eq!(Error::OutcomeUnknown(conflict_source).class(), ErrorClass::Conflict);
    }

    #[test]
    fn optimistic_lock_maps_to_conflict_refresh_message() {
        let error = Error::from(persistence_core::Error::OptimisticLockingError);
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 当前资料已有更新版本，请刷新核对后再试");
    }

    #[test]
    fn selection_errors_keep_distinct_classes() {
        assert_eq!(Error::selection_conflict("c").class(), ErrorClass::Conflict);
        assert_eq!(Error::selection_ended("e").class(), ErrorClass::BusinessRule);
        assert_eq!(Error::selection_limit("l").class(), ErrorClass::BusinessRule);
        assert_eq!(Error::selection_prepare_failed("f").class(), ErrorClass::BusinessRule);
        assert_eq!(Error::selection_pending("p").class(), ErrorClass::Internal);
        assert_eq!(
            super::duplicate_index_conflict_message(Some("uk_sales_selection_proposals_book")),
            "一本选品册只能关联一份销售方案"
        );
        assert_eq!(
            super::duplicate_index_conflict_message(Some("uk_sales_selection_proposals_no")),
            "销售方案编号已存在"
        );
        assert_eq!(
            super::duplicate_index_conflict_message(Some("uk_sales_selection_idempotency_key")),
            "本次选品操作与之前提交的内容不一致，请先查询原操作结果"
        );
    }

    #[test]
    fn authorization_rejection_and_version_changes_keep_their_classes() {
        assert!(
            matches!(Error::from(erp_identity::Error::Forbidden("denied".into())), Error::Forbidden(message) if message == "denied")
        );
        assert!(
            matches!(Error::from(erp_identity::Error::ConflictError("DATA_SCOPE_CHANGED".into())), Error::ConflictError(message) if message == "DATA_SCOPE_CHANGED")
        );
    }

    #[test]
    fn identity_facility_errors_are_not_hidden_as_permission_rejections() {
        assert!(
            matches!(Error::from(erp_identity::Error::Rbac("policy unavailable".into())), Error::Internal(message) if message == "policy unavailable")
        );
        assert!(
            matches!(Error::from(erp_identity::Error::ValidationError("mapping missing".into())), Error::ValidationError(message) if message == "mapping missing")
        );
    }
}
