pub use erp_query_error::{Error, Result};

pub(crate) mod formatting;
pub(crate) mod freeze;
pub(crate) mod messages;

/// 归一化工作流端口收到的仓储失败，避免把已提交的读结果异常当成可重试命令。
pub(crate) fn workflow_port_error(error: Error) -> Error {
    match error {
        Error::CommittedResultUnavailable(_) => {
            Error::Internal("WORKFLOW_PORT_UNEXPECTED_COMMITTED_RESPONSE".into())
        },
        Error::RepositoryError(error) => error.into(),
        other => other,
    }
}
