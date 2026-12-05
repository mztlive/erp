//! 领域使用统一业务错误，本模块维护所属业务错误构造和文案。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

pub use erp_query_error::duplicate::procurement as known_duplicate_index_message;

/// 保留采购授权的公开分类和命令恢复所需的原始事务错误。
pub(crate) fn authorization_failure(error: Error) -> Error {
    match error {
        error if error.command_may_have_committed() => error,
        Error::Forbidden(_) | Error::ConflictError(_) | Error::ValidationError(_) => error,
        Error::RepositoryError(source) => source.into(),
        other => Error::Internal(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use crate::Error;

    #[test]
    fn procurement_unique_conflicts_keep_original_messages() {
        let generic = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(generic.class(), ErrorClass::Conflict);
        assert_eq!(generic.to_string(), "数据冲突: 数据已存在，请勿重复提交");

        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_purchase_orders_purchase_no")),
            "数据已存在，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_purchase_order_submissions_order_no")),
            "数据已存在，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_purchase_change_submissions_order_no")),
            "数据已存在，请勿重复提交"
        );
    }

    #[test]
    fn procurement_special_unique_messages_are_preserved() {
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_purchase_orders_creation_basis")),
            "该采购来源已生成采购单"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some(
                "uk_procurement_responsibility_active_selector"
            )),
            "同一匹配条件只能启用一个负责人池，请编辑现有规则添加人员"
        );
    }

    #[test]
    fn optimistic_lock_maps_to_conflict_refresh_message() {
        let error = Error::from(persistence_core::Error::OptimisticLockingError);
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 当前资料已有更新版本，请刷新核对后再试");
    }

    #[test]
    fn persistence_wrappers_delegate_source_classification() {
        use persistence_core::Error as PersistenceError;

        let duplicate = PersistenceError::DuplicateKey(MongoError::custom("duplicate key"));
        assert_eq!(Error::ReceiptDuplicate(duplicate).class(), ErrorClass::Conflict);

        let transient = PersistenceError::TransientTransactionConflict(MongoError::custom("t"));
        assert_eq!(Error::TransientTransaction(transient).class(), ErrorClass::Conflict);

        let unknown = PersistenceError::CommitOutcomeUnknown(MongoError::custom("u"));
        assert_eq!(Error::OutcomeUnknown(unknown).class(), ErrorClass::Internal);

        for source in [
            PersistenceError::DuplicateKey(MongoError::custom("duplicate key")),
            PersistenceError::OptimisticLockingError,
            PersistenceError::TransientTransactionConflict(MongoError::custom("transient")),
        ] {
            assert_eq!(Error::RepositoryError(source).class(), ErrorClass::Conflict);
        }

        for source in [
            PersistenceError::DatabaseError(MongoError::custom("db")),
            PersistenceError::CommitOutcomeUnknown(MongoError::custom("unknown")),
        ] {
            assert_eq!(Error::RepositoryError(source).class(), ErrorClass::Internal);
        }
    }

    #[test]
    fn named_basis_constructors_keep_original_texts_and_classes() {
        let type_mismatch = Error::basis_purchase_type_mismatch();
        assert_eq!(type_mismatch.to_string(), "参数验证失败: 采购类型与采购来源单据不一致，请核对后重试");
        assert_eq!(type_mismatch.class(), ErrorClass::BusinessRule);

        let term_mismatch = Error::basis_payment_term_mismatch();
        assert_eq!(term_mismatch.to_string(), "参数验证失败: 付款条件与采购来源单据不一致，请核对后重试");
        assert_eq!(term_mismatch.class(), ErrorClass::BusinessRule);

        let delivery = Error::delivery_beyond_sales_due("2026-10-31");
        assert_eq!(delivery.to_string(), "参数验证失败: 预计交付日不能晚于销售承诺期限 2026-10-31");
        assert_eq!(delivery.class(), ErrorClass::BusinessRule);
    }

    #[test]
    fn authorization_failure_keeps_the_existing_public_classification() {
        let denied = super::authorization_failure(Error::Forbidden("denied".into()));
        assert!(matches!(denied, Error::Forbidden(message) if message == "denied"));

        let failure = super::authorization_failure(Error::Unauthenticated("disabled".into()));
        assert!(matches!(failure, Error::Internal(_)));

        let repository = Error::RepositoryError(persistence_core::Error::OptimisticLockingError);
        assert!(matches!(super::authorization_failure(repository), Error::ConflictError(_)));
    }

    #[test]
    fn authorization_failure_preserves_recovery_variants_and_sources() {
        use persistence_core::Error as PersistenceError;

        let source = || MongoError::custom("original driver detail");
        for original in [
            Error::ReceiptDuplicate(PersistenceError::DuplicateKey(source())),
            Error::TransientTransaction(PersistenceError::TransientTransactionConflict(source())),
            Error::OutcomeUnknown(PersistenceError::CommitOutcomeUnknown(source())),
            Error::CommittedResultUnavailable("original read failure".into()),
        ] {
            let variant = std::mem::discriminant(&original);
            let error = super::authorization_failure(original);
            assert_eq!(std::mem::discriminant(&error), variant);
            assert!(error.command_may_have_committed());
            match error {
                Error::ReceiptDuplicate(PersistenceError::DuplicateKey(driver))
                | Error::TransientTransaction(PersistenceError::TransientTransactionConflict(driver))
                | Error::OutcomeUnknown(PersistenceError::CommitOutcomeUnknown(driver)) => {
                    assert_eq!(driver.get_custom::<&str>(), Some(&"original driver detail"));
                },
                Error::CommittedResultUnavailable(detail) => assert_eq!(detail, "original read failure"),
                other => panic!("unexpected procurement recovery error: {other:?}"),
            }
        }
    }

    #[test]
    fn known_duplicate_export_keeps_exact_owned_index_matrix() {
        let cases = [
            ("uk_purchase_orders_creation_basis", "该采购来源已生成采购单"),
            (
                "uk_procurement_responsibility_active_selector",
                "同一匹配条件只能启用一个负责人池，请编辑现有规则添加人员",
            ),
        ];

        for (index, expected) in cases {
            assert_eq!(super::known_duplicate_index_message(index), Some(expected));
            assert_eq!(super::known_duplicate_index_message(&format!("{index}_extra")), None);
            assert_eq!(super::known_duplicate_index_message(&format!(" {index}")), None);
            assert_eq!(super::known_duplicate_index_message(&index.to_ascii_uppercase()), None);
        }
        assert_eq!(super::known_duplicate_index_message(""), None);
        assert_eq!(super::known_duplicate_index_message("unknown_index"), None);
    }
}
