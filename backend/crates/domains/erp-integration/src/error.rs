//! 集成用例共用标准业务错误，乐观锁提示由本模块保存。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::{Error, Result};

pub fn optimistic_lock_conflict() -> Error {
    Error::ConflictError(OPTIMISTIC_LOCK_CONFLICT_MESSAGE.to_string())
}

pub(crate) fn integration_detail_authorization_model_mismatch() -> Error {
    Error::ValidationError("集成详情授权模型与仓储不匹配".into())
}

pub(crate) fn integration_object_not_visible() -> Error {
    Error::NotFound("集成对象不存在或无权查看".into())
}

pub const OPTIMISTIC_LOCK_CONFLICT_MESSAGE: &str = "当前资料已有更新版本，请刷新核对后再试";

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use mongodb::error::Error as MongoError;

    use super::Error;

    #[test]
    fn integration_unique_conflicts_keep_original_messages() {
        let generic = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));
        assert_eq!(generic.class(), ErrorClass::Conflict);
        assert_eq!(generic.to_string(), "数据冲突: 数据已存在，请勿重复提交");

        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_inbox_messages_identity")),
            "入站消息已存在，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_integration_error_tasks_message_class")),
            "该消息的错误任务已存在，请勿重复提交"
        );
        assert_eq!(
            erp_query_error::duplicate::conflict_message(Some("uk_reconciliation_differences_object")),
            "该对象的对账差异已存在，请勿重复提交"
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
