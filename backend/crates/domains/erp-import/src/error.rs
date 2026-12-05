//! 领域使用统一业务错误，本模块维护所属业务错误构造和文案。

pub(crate) mod legacy_import;

pub use erp_query_error::{Error, Result};

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use super::Error;

    #[test]
    fn import_unique_conflicts_keep_original_messages() {
        let generic = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(generic.class(), ErrorClass::Conflict);
        assert_eq!(generic.to_string(), "数据冲突: 数据已存在，请勿重复提交");

        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_legacy_import_batches_batch_no")),
            "导入批次号重复，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_legacy_import_confirmations_scope_trial")),
            "该批次范围的确认已存在，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_legacy_import_confirmations_work_item")),
            "该确认任务已关联确认，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_unknown_index")),
            "数据已存在，请勿重复提交"
        );
        assert_eq!(erp_query_error::duplicate::conflict_message(None), "数据已存在，请勿重复提交");
    }

    #[test]
    fn optimistic_lock_maps_to_conflict_refresh_message() {
        let error = Error::from(persistence_core::Error::OptimisticLockingError);
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 当前资料已有更新版本，请刷新核对后再试");
    }
}
