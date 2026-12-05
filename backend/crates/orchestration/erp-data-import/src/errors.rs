pub use erp_query_error::{Error, Result};

pub(crate) mod formatting;
pub(crate) mod messages;

#[cfg(test)]
mod tests {
    use mongodb::error::Error as MongoError;

    use super::Error;

    fn named_duplicate(index: &str) -> persistence_core::Error {
        use mongodb::error::{ErrorKind, WriteError, WriteFailure};
        let write: WriteError = serde_json::from_value(serde_json::json!({
            "code": 11000,
            "codeName": "DuplicateKey",
            "errmsg": format!("E11000 duplicate key error index: {index} dup key: {{}}"),
            "errInfo": null,
        }))
        .expect("Mongo write error fixture");
        persistence_core::Error::from(MongoError::from(ErrorKind::Write(WriteFailure::WriteError(write))))
    }

    #[test]
    fn export_read_preserves_procurement_duplicate_messages() {
        for (index, expected) in [
            ("uk_purchase_orders_creation_basis", "该采购来源已生成采购单"),
            (
                "uk_procurement_responsibility_active_selector",
                "同一匹配条件只能启用一个负责人池，请编辑现有规则添加人员",
            ),
        ] {
            let error = Error::from(named_duplicate(index));
            assert!(matches!(error, Error::ConflictError(message) if message == expected));
        }
    }
}
