//! 审批动作分派的本地错误；保留业务错误结构直到工作流边界。
use erp_query_error::Error as BusinessError;
use erp_workflow::Error as WorkflowError;
use erp_workflow::service::approval::policy::ApprovalDomainAction;

#[derive(Debug, thiserror::Error)]
pub enum DispatchError {
    #[error("系统内部错误: {0}")]
    Internal(String),
    #[error("业务逻辑错误: {0}")]
    BusinessLogicError(String),
    #[error("数据冲突: {0}")]
    ConflictError(String),
    #[error("权限不足: {0}")]
    Forbidden(String),
    #[error(transparent)]
    Business(#[from] BusinessError),
}
pub type Result<T> = std::result::Result<T, DispatchError>;

pub(super) fn map_service_error(error: DispatchError) -> WorkflowError {
    match error {
        DispatchError::Internal(value) => WorkflowError::Internal(value),
        DispatchError::BusinessLogicError(value) => WorkflowError::BusinessLogicError(value),
        DispatchError::ConflictError(value) => WorkflowError::ConflictError(value),
        DispatchError::Forbidden(value) => WorkflowError::Forbidden(value),
        DispatchError::Business(error) => match error {
            BusinessError::ValidationError(value) => WorkflowError::ValidationError(value),
            BusinessError::InvalidInput(value) => WorkflowError::InvalidInput(value),
            BusinessError::NotFound(value) => WorkflowError::NotFound(value),
            BusinessError::BusinessLogicError(value) => WorkflowError::BusinessLogicError(value),
            BusinessError::ConflictError(value) => WorkflowError::ConflictError(value),
            BusinessError::Forbidden(value) => WorkflowError::Forbidden(value),
            BusinessError::Unauthenticated(value) => WorkflowError::Unauthenticated(value),
            BusinessError::Internal(value) => WorkflowError::Internal(value),
            BusinessError::Logic(value) => WorkflowError::Logic(value),
            BusinessError::OutcomeUnknown(value) => WorkflowError::OutcomeUnknown(value),
            BusinessError::RepositoryError(value) => WorkflowError::RepositoryError(value),
            other => WorkflowError::Internal(other.to_string()),
        },
    }
}

impl DispatchError {
    pub(super) fn invalid_approval_submission_version() -> Self {
        Self::ConflictError("审批提交版本无效".into())
    }

    pub(super) fn invalid_sales_approval_submission_version() -> Self {
        Self::ConflictError("销售审批提交版本无效".into())
    }

    pub(super) fn action_requires_business_submission(action: ApprovalDomainAction) -> Self {
        Self::BusinessLogicError(format!(
            "动作 {} 必须由业务域提交入口执行，审批运行时不得反向调用",
            action.as_str()
        ))
    }

    pub(super) fn dispatch_transaction_missing() -> Self {
        Self::Internal("审批领域动作缺少事务执行器".into())
    }

    pub(super) fn dispatch_document_type_mismatch() -> Self {
        Self::ConflictError("审批领域动作与冻结单据类型不一致".into())
    }

    pub(super) fn dispatch_actor_mismatch() -> Self {
        Self::Forbidden("审批领域动作操作人与认证身份不一致".into())
    }
}

#[cfg(test)]
mod tests {
    use erp_workflow::ErrorCode;
    use persistence_core::Error as PersistenceError;

    use super::*;
    #[test]
    fn dispatch_preserves_workflow_error_class_and_legacy_fallback_message() {
        let converted = map_service_error(BusinessError::Forbidden("actor".into()).into());
        assert!(matches!(converted, WorkflowError::Forbidden(value) if value == "actor"));
        let source = PersistenceError::EntityMetadataOutOfRange("receipt");
        let converted = map_service_error(BusinessError::ReceiptDuplicate(source).into());
        assert!(
            matches!(converted, WorkflowError::Internal(value) if value == "数据冲突: 数据已存在，请勿重复提交")
        );
        let code = ErrorCode::ApprovalTaskVersionConflict;
        let expected = BusinessError::Coded(code).to_string();
        assert!(
            matches!(map_service_error(BusinessError::Coded(code).into()), WorkflowError::Internal(value) if value == expected)
        );
    }
}
