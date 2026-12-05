//! 审批分派使用标准业务错误，保留供工作流查证的提交状态与持久化来源。

pub(super) use erp_query_error::{Error, Result};
use erp_workflow::service::approval::policy::ApprovalDomainAction;

pub(super) fn dispatch_failure(error: Error) -> Error {
    match error {
        Error::Rbac(_) | Error::Coded(_) => Error::Internal(error.to_string()),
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
    use mongodb::error::Error as MongoError;
    use persistence_core::Error as PersistenceError;

    use super::*;

    #[test]
    fn dispatch_preserves_workflow_error_class_and_legacy_fallback_message() {
        let converted = dispatch_failure(Error::Forbidden("actor".into()));
        assert!(matches!(converted, Error::Forbidden(value) if value == "actor"));
        let code = ErrorCode::ApprovalTaskVersionConflict;
        let expected = Error::Coded(code).to_string();
        assert!(matches!(dispatch_failure(Error::Coded(code)), Error::Internal(value) if value == expected));
        let error = Error::Rbac("permission provider".into());
        let expected = error.to_string();
        assert!(matches!(dispatch_failure(error), Error::Internal(value) if value == expected));
    }

    #[test]
    fn dispatch_preserves_typed_recovery_failures_and_sources() {
        let duplicate = dispatch_failure(Error::ReceiptDuplicate(PersistenceError::DuplicateKey(
            MongoError::custom("receipt source"),
        )));
        assert!(duplicate.command_may_have_committed());
        assert!(matches!(
            duplicate,
            Error::ReceiptDuplicate(PersistenceError::DuplicateKey(source))
                if source.get_custom::<&str>().copied() == Some("receipt source")
        ));

        let transient = dispatch_failure(Error::TransientTransaction(
            PersistenceError::TransientTransactionConflict(MongoError::custom("transaction source")),
        ));
        assert!(transient.command_may_have_committed());
        assert!(matches!(
            transient,
            Error::TransientTransaction(PersistenceError::TransientTransactionConflict(source))
                if source.get_custom::<&str>().copied() == Some("transaction source")
        ));

        let unknown = dispatch_failure(Error::OutcomeUnknown(PersistenceError::CommitOutcomeUnknown(
            MongoError::custom("commit source"),
        )));
        assert!(unknown.command_may_have_committed());
        assert!(matches!(
            unknown,
            Error::OutcomeUnknown(PersistenceError::CommitOutcomeUnknown(source))
                if source.get_custom::<&str>().copied() == Some("commit source")
        ));

        let committed = dispatch_failure(Error::CommittedResultUnavailable("result read source".into()));
        assert!(committed.command_may_have_committed());
        assert!(
            matches!(committed, Error::CommittedResultUnavailable(detail) if detail == "result read source")
        );
    }
}
