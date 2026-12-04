//! 工作流域应用错误与冻结的审批 `ErrorCode`。

pub(crate) mod formatting;

pub(crate) mod messages;

use application_core::{ErrorClass, ValidationIssues, impl_application_error_conversions};
use erp_identity::Error as IdentityError;
use persistence_core::impl_repository_error;

/// Workflow-domain result alias.
pub type Result<T> = std::result::Result<T, Error>;

impl_application_error_conversions!(Error);

/// Workflow, approval and work-item errors.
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
    Coded(ErrorCode),
}

impl Error {
    /// 返回 HTTP 映射使用的稳定错误分类；不得解析展示文案。
    /// 按错误变体返回 `ErrorClass`；`Coded` 委托给 [`ErrorCode::class`]。
    pub fn class(&self) -> ErrorClass {
        match self {
            Self::Internal(_) | Self::Logic(_) | Self::Rbac(_) | Self::RepositoryError(_) => {
                ErrorClass::Internal
            },
            Self::ConflictError(_) | Self::ReceiptDuplicate(_) | Self::TransientTransaction(_) => {
                ErrorClass::Conflict
            },
            Self::BusinessLogicError(_)
            | Self::ValidationError(_)
            | Self::InvalidInput(_)
            | Self::NotFound(_) => ErrorClass::BusinessRule,
            Self::Forbidden(_) | Self::Unauthenticated(_) => ErrorClass::Forbidden,
            Self::OutcomeUnknown(_) => ErrorClass::Internal,
            Self::Coded(code) => code.class(),
        }
    }

    /// 由合同冻结的审批稳定码构造工作流错误。
    /// 返回已带稳定码的工作流错误。
    ///
    /// `code`：合同冻结的结构化错误码。
    pub const fn from_approval_code(code: ErrorCode) -> Self {
        Self::Coded(code)
    }

    /// 版本冲突提示（“请刷新后重试”系的唯一真相源，按冲突对象参数化）。
    /// 返回携带统一措辞的 `ConflictError`。
    ///
    /// `target`：冲突对象标签（如“任务”“实例”“执行”“快照”“单据”“数据”）。
    pub fn version_conflict(target: impl Into<String>) -> Self {
        Self::ConflictError(format!("{}版本已变化，请刷新后重试", target.into()))
    }

    /// 通用并发修改冲突提示（未命中具体对象时的兜底）。
    /// 返回统一措辞的 `ConflictError`。
    pub fn concurrent_modification() -> Self {
        Self::ConflictError("当前资料已有更新版本，请刷新核对后再试".to_string())
    }

    /// 返回结构化服务错误码。
    /// 仅 `Coded` 返回稳定码；其余变体返回 `None`，普通业务文案不得被反向解析。
    pub const fn code(&self) -> Option<ErrorCode> {
        match self {
            Self::Coded(code) => Some(*code),
            _ => None,
        }
    }
}

impl_repository_error!(
    Error,
    duplicate = |error| { Error::ConflictError(duplicate_key_conflict_message(&error)) }
);

fn duplicate_key_conflict_message(error: &persistence_core::Error) -> String {
    error
        .duplicate_index_name()
        .and_then(known_duplicate_index_message)
        .unwrap_or("数据已存在，请勿重复提交")
        .to_string()
}

pub use erp_query_error::WorkflowErrorCode as ErrorCode;
/// 返回本域已知唯一索引的固定冲突提示。
/// 不匹配子串或前后缀、不规范化索引名称，不拥有其他领域或 HTTP 历史索引的提示。
///
/// 精确命中本域注册索引时返回原提示；未知名称返回 `None`，由调用边界选择通用提示。
///
/// `index_name`：已由 persistence-core 提取的 MongoDB 索引名称。
pub use erp_query_error::duplicate::workflow as known_duplicate_index_message;

impl From<IdentityError> for Error {
    // 保留 identity 错误的分类与原始载荷。
    // 返回语义一致的 workflow 错误。
    //
    // 转换不失败。
    //
    // `error` 为身份服务错误。
    fn from(error: IdentityError) -> Self {
        match error {
            IdentityError::Internal(value) => Self::Internal(value),
            IdentityError::NotFound(value) => Self::NotFound(value),
            IdentityError::ValidationError(value) => Self::ValidationError(value),
            IdentityError::InvalidInput(value) => Self::InvalidInput(value),
            IdentityError::BusinessLogicError(value) => Self::BusinessLogicError(value),
            IdentityError::ConflictError(value) => Self::ConflictError(value),
            IdentityError::ReceiptDuplicate(value) => Self::ReceiptDuplicate(value),
            IdentityError::TransientTransaction(value) => Self::TransientTransaction(value),
            IdentityError::Forbidden(value) => Self::Forbidden(value),
            IdentityError::Unauthenticated(value) => Self::Unauthenticated(value),
            IdentityError::Logic(value) => Self::Logic(value),
            IdentityError::OutcomeUnknown(value) => Self::OutcomeUnknown(value),
            IdentityError::RepositoryError(value) => Self::RepositoryError(value),
            IdentityError::Rbac(value) => Self::Rbac(value),
        }
    }
}

impl From<erp_permissions::ParsePermissionError> for Error {
    // 将外部权限码解析失败保留为请求校验错误。
    // 返回保留原始错误说明的工作流错误。
    //
    // 转换不失败。
    //
    // `error` 为权限目录解析失败。
    fn from(error: erp_permissions::ParsePermissionError) -> Self {
        Self::ValidationError(error.to_string())
    }
}

erp_query_error::impl_query_error_conversion!(Error, Rbac, Coded);

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;

    use super::{Error, ErrorCode};

    #[test]
    fn from_approval_code_preserves_stable_code() {
        let error = Error::from_approval_code(ErrorCode::ApprovalPolicyNotRegistered);
        assert_eq!(error.code(), Some(ErrorCode::ApprovalPolicyNotRegistered));
        assert_eq!(error.class(), ErrorClass::Internal);
    }

    #[test]
    fn frozen_error_codes_cover_contract_set() {
        assert_eq!(ErrorCode::ALL.len(), 22);
        assert!(ErrorCode::ALL.contains(&ErrorCode::ApprovalGenericWorkItemMutationForbidden));
    }

    #[test]
    fn known_duplicate_export_keeps_exact_owned_index_matrix() {
        let cases = [
            ("uk_work_items_open_fulfillment_object", "该履约对象已存在待办任务，请刷新后重试"),
            ("uk_work_items_open_customer_acceptance_object", "该销售单已存在待办客户验收任务，请刷新后重试"),
        ];
        for (index, expected) in cases {
            assert_eq!(super::known_duplicate_index_message(index), Some(expected));
            assert_eq!(super::known_duplicate_index_message(&format!("{index}_extra")), None);
            assert_eq!(super::known_duplicate_index_message(&format!(" {index}")), None);
            assert_eq!(super::known_duplicate_index_message(&index.to_ascii_uppercase()), None);
        }

        assert_eq!(super::known_duplicate_index_message(""), None);
        assert_eq!(super::known_duplicate_index_message("unknown_index"), None);
    }
}
