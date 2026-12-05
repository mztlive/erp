//! 审计失败使用标准业务错误，审计写入保留重复键来源。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

pub(crate) fn audit_write_error(error: persistence_core::Error) -> Error {
    match error {
        error @ persistence_core::Error::DuplicateKey(_) => Error::ReceiptDuplicate(error),
        other => other.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use erp_identity::Error as IdentityError;

    use super::{Error, audit_write_error};

    #[test]
    fn authorization_errors_preserve_access_and_storage_classification() {
        assert!(matches!(
            IdentityError::Forbidden("denied".into()),
            Error::Forbidden(reason) if reason == "denied"
        ));
        assert!(matches!(
            IdentityError::Unauthenticated("disabled".into()),
            Error::Unauthenticated(reason) if reason == "disabled"
        ));
        assert!(matches!(
            IdentityError::Rbac("unavailable".into()),
            Error::Rbac(reason) if reason == "unavailable"
        ));

        let source = persistence_core::Error::DuplicateKey(MongoError::custom("identity-source"));
        let error = IdentityError::ReceiptDuplicate(source);
        assert_eq!(error.class(), ErrorClass::Conflict);
        let source = error.source().unwrap().downcast_ref::<persistence_core::Error>().unwrap();
        let persistence_core::Error::DuplicateKey(mongo) = source else {
            panic!("授权持久化来源必须保留");
        };
        assert_eq!(mongo.get_custom::<&str>().copied(), Some("identity-source"));
    }

    #[test]
    fn audit_duplicate_conversion_keeps_the_receipt_source() {
        let source = persistence_core::Error::DuplicateKey(MongoError::custom("receipt-source"));
        let error = audit_write_error(source);
        assert!(matches!(error, Error::ReceiptDuplicate(_)));
        assert_eq!(error.class(), ErrorClass::Conflict);
        assert_eq!(error.to_string(), "数据冲突: 数据已存在，请勿重复提交");

        let source = error.source().unwrap().downcast_ref::<persistence_core::Error>().unwrap();
        let persistence_core::Error::DuplicateKey(mongo) = source else {
            panic!("审计回执必须保留唯一键 source 类型");
        };
        assert_eq!(mongo.get_custom::<&str>().copied(), Some("receipt-source"));
    }
}
