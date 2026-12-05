use erp_data_import::Error;
use erp_http_core::http::errors::Error as HttpError;

pub(crate) fn supplier_batch_scope_required() -> Error {
    Error::Forbidden("门户仅支持本供应商批量任务".into())
}

/// 将导入编排错误映射到共享 HTTP 合同，保留错误类型与提交恢复语义。
pub fn http_error(error: Error) -> HttpError {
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
