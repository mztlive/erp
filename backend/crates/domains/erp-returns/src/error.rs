//! 领域使用统一业务错误，本模块维护所属业务错误构造和文案。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use super::Error;

    #[test]
    fn returns_unique_conflicts_keep_original_messages() {
        let generic = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(generic.class(), ErrorClass::Conflict);
        assert_eq!(generic.to_string(), "数据冲突: 数据已存在，请勿重复提交");

        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_sales_return_cases_no")),
            "数据已存在，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_customer_refunds_no")),
            "数据已存在，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_payment_reversals_no")),
            "数据已存在，请勿重复提交"
        );
    }

    #[test]
    fn optimistic_lock_maps_to_conflict_refresh_message() {
        let error = Error::from(persistence_core::Error::OptimisticLockingError);
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 当前资料已有更新版本，请刷新核对后再试");
    }

    // 验证错误分类对照表：唯一冲突/乐观锁/瞬态事务恒为 Conflict，业务类恒为 BusinessRule。
    #[test]
    fn error_class_truth_table() {
        use persistence_core::Error as StoreError;

        let duplicate = Error::from(StoreError::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(duplicate.class(), ErrorClass::Conflict);
        assert!(matches!(duplicate, Error::ConflictError(_)));

        let transient =
            Error::from(StoreError::TransientTransactionConflict(MongoError::custom("transient")));
        assert_eq!(transient.class(), ErrorClass::Conflict);
        assert!(matches!(transient, Error::TransientTransaction(_)));

        for error in [
            Error::BusinessLogicError("规则".to_string()),
            Error::ValidationError("参数".to_string()),
            Error::NotFound("缺失".to_string()),
        ] {
            assert_eq!(error.class(), ErrorClass::BusinessRule);
        }

        for error in [Error::Forbidden("禁".to_string()), Error::Unauthenticated("未认证".to_string())] {
            assert_eq!(error.class(), ErrorClass::Forbidden);
        }

        assert_eq!(Error::Internal("内部".to_string()).class(), ErrorClass::Internal);
    }
}
