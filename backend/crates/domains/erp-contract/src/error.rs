//! 领域使用统一业务错误，本模块维护所属业务错误构造和文案。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

pub use erp_query_error::duplicate::contract as known_duplicate_index_message;

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use super::Error;

    #[test]
    fn contract_number_duplicate_index_maps_to_contract_message() {
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_contracts_contract_no")),
            "合同编号已存在"
        );
        let generic = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(generic.class(), ErrorClass::Conflict);
        assert_eq!(generic.to_string(), "数据冲突: 数据已存在，请勿重复提交");
    }

    #[test]
    fn optimistic_lock_maps_to_stable_retry_conflict() {
        let error = Error::from(persistence_core::Error::OptimisticLockingError);
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 当前资料已有更新版本，请刷新核对后再试");
    }

    #[test]
    fn known_duplicate_export_keeps_exact_owned_index_matrix() {
        let cases = [("uk_contracts_contract_no", "合同编号已存在")];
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
