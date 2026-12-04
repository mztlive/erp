//! 领域使用统一业务错误，本模块维护所属业务错误构造和文案。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

pub use erp_query_error::duplicate::party as known_duplicate_index_message;

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use super::Error;

    #[test]
    fn known_party_duplicate_index_maps_to_field_message() {
        let message = erp_query_error::duplicate::conflict_message(Some("uk_parties_party_no"));
        assert_eq!(message, "主体编号已存在");
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_parties_credit_code")),
            "统一社会信用代码已存在"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_party_bank_accounts_bank_account_no")),
            "银行账户编号已存在"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_party_bank_accounts_party_hmac")),
            "该主体下银行账号已存在"
        );
    }

    #[test]
    fn unknown_duplicate_index_keeps_generic_conflict_message() {
        let error = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom(
            "E11000 duplicate key error collection: erp.parties index: uk_unknown",
        )));
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 数据已存在，请勿重复提交");
    }

    #[test]
    fn known_duplicate_export_keeps_exact_owned_index_matrix() {
        let cases = [
            ("uk_parties_party_no", "主体编号已存在"),
            ("uk_parties_credit_code", "统一社会信用代码已存在"),
            ("uk_party_bank_accounts_bank_account_no", "银行账户编号已存在"),
            ("uk_party_bank_accounts_party_hmac", "该主体下银行账号已存在"),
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
