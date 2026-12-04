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
    fn external_identity_unique_conflicts_keep_conflict_class() {
        let error = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom(
            "E11000 duplicate key error collection: erp.external_identity_maps index: uk_external_identity_maps_identity",
        )));
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_external_identity_maps_identity")),
            "外部身份映射已存在，请勿重复提交"
        );
    }

    #[test]
    fn known_conflict_indexes_map_to_specific_messages() {
        let conflict = |index: &str| erp_query_error::duplicate::conflict_message(Some(index));
        assert_eq!(conflict("uk_background_jobs_request_id"), "相同请求已提交，请勿重复提交");
        assert_eq!(conflict("uk_background_jobs_no"), "任务编号已存在，请勿重复提交");
        assert_eq!(conflict("uk_file_assets_storage_key"), "同一文件已登记，请勿重复提交");
        assert_eq!(erp_query_error::duplicate::conflict_message(None), "数据已存在，请勿重复提交");
    }

    #[test]
    fn unknown_conflict_index_falls_back_to_generic_message() {
        let error = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom(
            "E11000 duplicate key error collection: erp.jobs index: uk_some_future_index",
        )));
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 数据已存在，请勿重复提交");
    }
}
