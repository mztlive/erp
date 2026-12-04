//! 领域使用统一业务错误，本模块维护所属业务错误构造和文案。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

pub use erp_query_error::duplicate::customer as known_duplicate_index_message;

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::bson::{deserialize_from_document, doc};
    use mongodb::error::{Error as MongoError, ErrorKind, WriteError, WriteFailure};

    use super::Error;

    #[test]
    fn identity_errors_preserve_denial_conflict_and_facility_failures() {
        assert!(
            matches!(erp_identity::Error::Forbidden("denied".into()), Error::Forbidden(message) if message == "denied")
        );
        assert!(
            matches!(erp_identity::Error::ConflictError("DATA_SCOPE_CHANGED".into()), Error::ConflictError(message) if message == "DATA_SCOPE_CHANGED")
        );
        assert!(
            matches!(erp_identity::Error::Rbac("policy".into()), Error::Rbac(message) if message == "policy")
        );
    }

    #[test]
    fn duplicate_key_error_maps_to_conflict() {
        let error = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 数据已存在，请勿重复提交");
    }

    #[test]
    fn known_customer_duplicate_indexes_map_to_field_messages() {
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_customer_accounts_party")),
            "该主体已绑定客户角色"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_customer_accounts_customer_no")),
            "客户编号已存在"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_customer_assignments_window")),
            "数据已存在，请勿重复提交"
        );
    }

    #[test]
    fn repository_conversion_keeps_the_customer_duplicate_index_policy() {
        for (index, expected) in [
            ("uk_customer_accounts_party", "数据冲突: 该主体已绑定客户角色"),
            ("uk_customer_accounts_customer_no", "数据冲突: 客户编号已存在"),
            ("uk_unknown_index", "数据冲突: 数据已存在，请勿重复提交"),
        ] {
            let write: WriteError = deserialize_from_document(doc! {
                "code": 11000,
                "codeName": "DuplicateKey",
                "errmsg": format!("E11000 duplicate key collection: erp.customer index: {index} dup key: {{ id: 1 }}"),
                "errInfo": null,
            })
            .expect("唯一键错误样本必须有效");
            let mongo: MongoError = ErrorKind::Write(WriteFailure::WriteError(write)).into();
            let error = Error::from(persistence_core::Error::from(mongo));
            assert_eq!(error.class(), ErrorClass::Conflict);
            assert_eq!(error.to_string(), expected);
        }
    }

    #[test]
    fn known_duplicate_export_keeps_exact_owned_index_matrix() {
        let cases = [
            ("uk_customer_accounts_party", "该主体已绑定客户角色"),
            ("uk_customer_accounts_customer_no", "客户编号已存在"),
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
