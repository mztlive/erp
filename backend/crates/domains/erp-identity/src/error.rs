//! 身份领域使用标准业务错误，身份文案由本域维护。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

#[cfg(test)]
mod tests {
    use mongodb::bson::{deserialize_from_document, doc};
    use mongodb::error::{Error as MongoError, ErrorKind, WriteError, WriteFailure};

    use application_core::ErrorClass;

    use super::Error;

    // 验证 MongoDB 唯一键异常保留冲突分类，普通驱动故障保留仓储错误分类。
    #[test]
    fn driver_errors_keep_repository_classification() {
        let write_error: WriteError = deserialize_from_document(doc! {
            "code": 11000, "errmsg": "duplicate", "errInfo": null,
        })
        .unwrap();
        let duplicate: MongoError = ErrorKind::Write(WriteFailure::WriteError(write_error)).into();
        let error = Error::from(duplicate);
        assert!(matches!(&error, Error::ConflictError(message) if message == "数据已存在，请勿重复提交"));
        assert_eq!(error.class(), ErrorClass::Conflict);

        let failure = Error::from(MongoError::custom("unavailable"));
        assert!(matches!(failure, Error::RepositoryError(_)));
        assert_eq!(failure.class(), ErrorClass::Internal);
    }

    // 验证瞬态事务冲突和提交结果不明分别保留错误分类，供调用方决定重试或先核查结果。
    #[test]
    fn transaction_failures_preserve_retry_and_unknown_outcome() {
        let transient =
            Error::from(persistence_core::Error::TransientTransactionConflict(MongoError::custom("retry")));
        assert!(matches!(transient, Error::TransientTransaction(_)));
        assert_eq!(transient.class(), ErrorClass::Conflict);

        let unknown =
            Error::from(persistence_core::Error::CommitOutcomeUnknown(MongoError::custom("unknown")));
        assert!(matches!(unknown, Error::OutcomeUnknown(_)));
        assert_eq!(unknown.class(), ErrorClass::Internal);
    }
}
