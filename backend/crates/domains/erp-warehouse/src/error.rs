//! 领域使用统一业务错误，本模块维护所属业务错误构造和文案。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use erp_identity::Error as IdentityError;

    use super::Error;

    #[test]
    fn warehouse_unique_conflicts_keep_original_messages() {
        let generic = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(generic.class(), ErrorClass::Conflict);
        assert_eq!(generic.to_string(), "数据冲突: 数据已存在，请勿重复提交");

        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_warehouses_warehouse_code")),
            "仓库代码重复，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_warehouse_revisions_revision")),
            "仓库修订序号重复，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_warehouse_sku_policies_start")),
            "仓库SKU预警策略已存在，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_unknown_index")),
            "数据已存在，请勿重复提交"
        );
        assert_eq!(erp_query_error::duplicate::conflict_message(None), "数据已存在，请勿重复提交");
    }

    #[test]
    fn identity_denials_and_facility_failures_keep_their_error_class() {
        let denial = IdentityError::Forbidden("对象无权访问".into());
        assert_eq!(denial.class(), ErrorClass::Forbidden);
        assert!(matches!(denial, Error::Forbidden(message) if message == "对象无权访问"));
        let facility = IdentityError::Rbac("策略读取失败".into());
        assert_eq!(facility.class(), ErrorClass::Internal);
        assert!(matches!(facility, Error::Rbac(message) if message == "策略读取失败"));
    }

    #[test]
    fn optimistic_lock_maps_to_conflict_refresh_message() {
        let error = Error::from(persistence_core::Error::OptimisticLockingError);
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 当前资料已有更新版本，请刷新核对后再试");
    }
}
