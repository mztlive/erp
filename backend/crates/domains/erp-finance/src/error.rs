//! 财务用例使用标准错误，场景文案由本域维护。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use application_core::{ErrorClass, ValidationIssues};
    use erp_identity::Error as IdentityError;
    use mongodb::bson::{deserialize_from_document, doc};
    use mongodb::error::{Error as MongoError, ErrorKind, WriteError, WriteFailure};

    use super::Error;

    #[test]
    fn authorization_errors_preserve_their_original_classification() {
        assert!(
            matches!(Error::from(IdentityError::Forbidden("denied".into())), Error::Forbidden(value) if value == "denied")
        );
        assert!(
            matches!(Error::from(IdentityError::ConflictError("expired".into())), Error::ConflictError(value) if value == "expired")
        );
        assert!(
            matches!(Error::from(IdentityError::ValidationError("wrong model".into())), Error::ValidationError(value) if value == "wrong model")
        );
        let rbac_error = Error::from(IdentityError::Rbac("unavailable".into()));
        assert_eq!(rbac_error.class(), ErrorClass::Internal);
        assert!(matches!(rbac_error, Error::Rbac(value) if value == "unavailable"));
    }

    #[test]
    fn finance_unique_conflicts_keep_original_messages() {
        for index in [
            "uk_customer_receipts_no",
            "uk_receivable_accounts_sales_order",
            "uk_invoices_coded",
            "uk_unknown_index",
        ] {
            let write_error: WriteError = deserialize_from_document(doc! {
                "code": 11000,
                "codeName": "DuplicateKey",
                "errmsg": format!("E11000 duplicate key collection: erp.finance index: {index} dup key: {{ id: 1 }}"),
                "errInfo": null,
            })
            .expect("唯一键错误样本应可反序列化");
            let mongo_error: MongoError = ErrorKind::Write(WriteFailure::WriteError(write_error)).into();
            let repository_error = persistence_core::Error::from(mongo_error);
            assert_eq!(repository_error.duplicate_index_name(), Some(index));
            let error = Error::from(repository_error);
            assert_eq!(error.class(), ErrorClass::Conflict);
            assert_eq!(error.to_string(), "数据冲突: 数据已存在，请勿重复提交");
        }

        let error = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 数据已存在，请勿重复提交");
    }

    #[test]
    fn optimistic_lock_maps_to_conflict_refresh_message() {
        let error = Error::from(persistence_core::Error::OptimisticLockingError);
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 当前资料已有更新版本，请刷新核对后再试");
    }

    #[test]
    fn standard_domain_classification_keeps_every_variant_category() {
        let database = || persistence_core::Error::DatabaseError(MongoError::custom("database"));
        let cases = [
            (Error::Internal("internal".into()), ErrorClass::Internal),
            (Error::Logic(erp_core::Error::from("rule")), ErrorClass::Internal),
            (Error::RepositoryError(database()), ErrorClass::Internal),
            (Error::OutcomeUnknown(database()), ErrorClass::Internal),
            (Error::ConflictError("conflict".into()), ErrorClass::Conflict),
            (Error::ReceiptDuplicate(database()), ErrorClass::Conflict),
            (Error::TransientTransaction(database()), ErrorClass::Conflict),
            (Error::BusinessLogicError("rule".into()), ErrorClass::BusinessRule),
            (Error::ValidationError("required".into()), ErrorClass::BusinessRule),
            (
                Error::InvalidInput(ValidationIssues::field("amount", "金额必须大于零")),
                ErrorClass::BusinessRule,
            ),
            (Error::NotFound("missing".into()), ErrorClass::BusinessRule),
            (Error::Forbidden("scope".into()), ErrorClass::Forbidden),
            (Error::Unauthenticated("account".into()), ErrorClass::Forbidden),
        ];
        for (error, expected) in cases {
            assert_eq!(error.class(), expected, "{error}");
        }
    }

    #[test]
    fn transaction_conversion_preserves_source_and_public_instructions() {
        let transient =
            persistence_core::Error::TransientTransactionConflict(MongoError::custom("transient-source"));
        let error = Error::from(transient);
        assert!(matches!(error, Error::TransientTransaction(_)));
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 并发事务冲突，请重试");
        let source = error.source().unwrap().downcast_ref::<persistence_core::Error>().unwrap();
        let persistence_core::Error::TransientTransactionConflict(mongo) = source else {
            panic!("source 必须保留瞬态事务原始类型");
        };
        assert_eq!(mongo.get_custom::<&str>().copied(), Some("transient-source"));

        let unknown = persistence_core::Error::CommitOutcomeUnknown(MongoError::custom("unknown-source"));
        let error = Error::from(unknown);
        assert!(matches!(error, Error::OutcomeUnknown(_)));
        assert_eq!(error.class(), ErrorClass::Internal);
        assert_eq!(error.to_string(), "操作结果暂无法确认，请查询当前状态后再决定是否重试");
        let source = error.source().unwrap().downcast_ref::<persistence_core::Error>().unwrap();
        let persistence_core::Error::CommitOutcomeUnknown(mongo) = source else {
            panic!("source 必须保留提交结果未知原始类型");
        };
        assert_eq!(mongo.get_custom::<&str>().copied(), Some("unknown-source"));
    }

    #[test]
    fn structured_application_validation_survives_domain_conversion() {
        let issues = ValidationIssues::field("allocations[0].amount", "金额必须大于零");
        let error = Error::from(application_core::Error::InvalidInput(issues.clone()));
        assert_eq!(error.class(), ErrorClass::BusinessRule);
        assert_eq!(error.to_string(), "请修改标记的字段后重新提交");
        let Error::InvalidInput(actual) = error else {
            panic!("字段错误不得转为字符串");
        };
        assert_eq!(actual, issues);
    }
}
