//! 审批分派使用标准业务错误，保留工作流边界已公开的失败分类。

pub(super) use erp_query_error::{Error, Result};
use erp_workflow::service::approval::policy::ApprovalDomainAction;

pub(super) fn dispatch_failure(error: Error) -> Error {
    match error {
        Error::ReceiptDuplicate(_)
        | Error::TransientTransaction(_)
        | Error::Rbac(_)
        | Error::CommittedResultUnavailable(_)
        | Error::Coded(_) => Error::Internal(error.to_string()),
        other => other,
    }
}

pub(super) fn invalid_approval_submission_version() -> Error {
    Error::ConflictError("审批提交版本无效".into())
}

pub(super) fn invalid_sales_approval_submission_version() -> Error {
    Error::ConflictError("销售审批提交版本无效".into())
}

pub(super) fn action_requires_business_submission(action: ApprovalDomainAction) -> Error {
    Error::BusinessLogicError(format!(
        "动作 {} 必须由业务域提交入口执行，审批运行时不得反向调用",
        action.as_str()
    ))
}

pub(super) fn dispatch_transaction_missing() -> Error {
    Error::Internal("审批领域动作缺少事务执行器".into())
}

pub(super) fn dispatch_document_type_mismatch() -> Error {
    Error::ConflictError("审批领域动作与冻结单据类型不一致".into())
}

pub(super) fn dispatch_actor_mismatch() -> Error {
    Error::Forbidden("审批领域动作操作人与认证身份不一致".into())
}

#[cfg(test)]
mod tests {
    use erp_workflow::ErrorCode;
    use persistence_core::Error as PersistenceError;

    use super::*;
    #[test]
    fn dispatch_preserves_workflow_error_class_and_legacy_fallback_message() {
        let converted = dispatch_failure(Error::Forbidden("actor".into()));
        assert!(matches!(converted, Error::Forbidden(value) if value == "actor"));
        let source = PersistenceError::EntityMetadataOutOfRange("receipt");
        let converted = dispatch_failure(Error::ReceiptDuplicate(source));
        assert!(matches!(converted, Error::Internal(value) if value == "数据冲突: 数据已存在，请勿重复提交"));
        let code = ErrorCode::ApprovalTaskVersionConflict;
        let expected = Error::Coded(code).to_string();
        assert!(matches!(dispatch_failure(Error::Coded(code)), Error::Internal(value) if value == expected));
    }
}
