use persistence_core::Error as DatabaseError;

use crate::document_number::DocumentNumberKind;

/// 编号生成错误。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 计数器 upsert 后仍未返回文档，理论上不可达。
    #[error("document number counter missing after upsert for kind '{kind}'")]
    CounterMissing { kind: DocumentNumberKind },

    /// 底层 MongoDB 错误。
    #[error("database error: {0}")]
    Database(#[from] DatabaseError),
}

/// 编号生成结果类型.
pub type Result<T> = std::result::Result<T, Error>;
