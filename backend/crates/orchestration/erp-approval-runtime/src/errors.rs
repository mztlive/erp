pub use erp_query_error::{Error, Result};

pub(crate) mod formatting;
pub(crate) mod freeze;
pub(crate) mod messages;

/// 归一化工作流端口收到的原始仓储失败，保留已分类的错误。
pub(crate) fn workflow_port_error(error: Error) -> Error {
    match error {
        Error::RepositoryError(error) => error.into(),
        other => other,
    }
}
