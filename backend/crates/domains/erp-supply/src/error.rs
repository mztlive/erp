//! 领域使用统一业务错误，本模块维护所属业务错误构造和文案。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

pub use erp_query_error::duplicate::supply as known_duplicate_index_message;

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use super::*;

    #[test]
    fn supply_unique_conflicts_keep_original_messages() {
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_supplier_offerings_supplier_sku")),
            "该供应商 SKU 已登记供给"
        );
        for index in [
            None,
            Some("uk_supplier_offerings_supplier_sku_extra"),
            Some("uk_supplier_connection_command_receipts_command"),
        ] {
            assert_eq!(erp_query_error::duplicate::conflict_message(index), "数据已存在，请勿重复提交");
        }

        let error = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 数据已存在，请勿重复提交");
    }

    #[test]
    fn concurrency_errors_keep_recovery_variants_and_messages() {
        let error = Error::from(persistence_core::Error::OptimisticLockingError);
        assert_eq!(error.to_string(), "数据冲突: 当前资料已有更新版本，请刷新核对后再试");
        assert_eq!(error.class(), ErrorClass::Conflict);

        let error = Error::from(persistence_core::Error::TransientTransactionConflict(MongoError::custom(
            "transient",
        )));
        assert!(matches!(error, Error::TransientTransaction(_)));

        let error = Error::from(persistence_core::Error::CommitOutcomeUnknown(MongoError::custom("unknown")));
        assert!(matches!(error, Error::OutcomeUnknown(_)));
        assert_eq!(error.to_string(), "操作结果暂无法确认，请查询当前状态后再决定是否重试");
    }

    // 验证真实公开查询与私有格式化均保留精确命中及未知、缺失名称的原结果。
    #[test]
    fn known_duplicate_export_preserves_exact_match_and_fallback() {
        let cases = [
            (Some("uk_supplier_offerings_supplier_sku"), Some("该供应商 SKU 已登记供给")),
            (Some(""), None),
            (Some("unknown_index"), None),
            (Some("uk_supplier_offerings_supplier_sku_extra"), None),
            (Some("prefix_uk_supplier_offerings_supplier_sku"), None),
            (Some(" uk_supplier_offerings_supplier_sku"), None),
            (Some("UK_SUPPLIER_OFFERINGS_SUPPLIER_SKU"), None),
            (None, None),
        ];
        for (index_name, expected) in cases {
            if let Some(index_name) = index_name {
                assert_eq!(super::known_duplicate_index_message(index_name), expected);
            }
            assert_eq!(
                erp_query_error::duplicate::conflict_message(index_name),
                expected.unwrap_or("数据已存在，请勿重复提交")
            );
        }
    }
}
