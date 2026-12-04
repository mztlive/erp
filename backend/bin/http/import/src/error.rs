use erp_app::wiring::errors::Error as ApplicationError;
use erp_data_import::Error;
use erp_http_core::http::errors::Error as HttpError;

/// 将导入编排错误映射到共享 HTTP 合同，保留错误类型与提交恢复语义。
pub fn http_error(error: Error) -> HttpError {
    let error = match error {
        Error::Internal(message) => ApplicationError::Internal(message),
        Error::NotFound(message) => ApplicationError::NotFound(message),
        Error::ValidationError(message) => ApplicationError::ValidationError(message),
        Error::InvalidInput(issues) => ApplicationError::InvalidInput(issues),
        Error::BusinessLogicError(message) => ApplicationError::BusinessLogicError(message),
        Error::ConflictError(message) => ApplicationError::ConflictError(message),
        Error::ReceiptDuplicate(error) => ApplicationError::ReceiptDuplicate(error),
        Error::TransientTransaction(error) => ApplicationError::TransientTransaction(error),
        Error::Forbidden(message) => ApplicationError::Forbidden(message),
        Error::Unauthenticated(message) => ApplicationError::Unauthenticated(message),
        Error::Logic(error) => ApplicationError::Logic(error),
        Error::Rbac(message) => ApplicationError::Rbac(message),
        Error::OutcomeUnknown(error) => ApplicationError::OutcomeUnknown(error),
        Error::CommittedResultUnavailable(message) => ApplicationError::CommittedResultUnavailable(message),
        Error::RepositoryError(error) => ApplicationError::RepositoryError(error),
        Error::Coded(code) => ApplicationError::Coded(code),
    };
    HttpError::from(error)
}

#[cfg(test)]
mod tests {
    use erp_workflow::ErrorCode;

    use super::*;

    #[test]
    fn import_errors_keep_their_http_classification() {
        let code = ErrorCode::ApprovalTaskVersionConflict;
        let error = Error::CommittedResultUnavailable("private".into());
        assert!(matches!(
            http_error(error),
            HttpError::CommittedResultUnavailable(message) if message == "private"
        ));
        assert!(matches!(http_error(Error::Coded(code)), HttpError::Coded(actual) if actual == code));
        assert!(matches!(
            http_error(Error::Rbac("policy detail".into())),
            HttpError::Internal(message) if message == "RBAC 错误: policy detail"
        ));
    }
}
