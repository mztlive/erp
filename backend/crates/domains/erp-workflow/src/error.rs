//! 工作流用例使用标准业务错误和冻结的审批错误码。

pub(crate) mod formatting;
pub(crate) mod messages;

pub use erp_query_error::WorkflowErrorCode as ErrorCode;
pub use erp_query_error::duplicate::workflow as known_duplicate_index_message;
pub use erp_query_error::{Error, Result};

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;

    use crate::{Error, ErrorCode};

    #[test]
    fn public_conflict_constructors_preserve_variant_and_message() {
        let version = Error::version_conflict(String::from("任务"));
        assert!(
            matches!(version, Error::ConflictError(message) if message == "任务版本已变化，请刷新后重试")
        );
        assert!(matches!(
            Error::concurrent_modification(),
            Error::ConflictError(message) if message == "当前资料已有更新版本，请刷新核对后再试"
        ));
    }

    #[test]
    fn from_approval_code_preserves_stable_code() {
        let error = Error::from_approval_code(ErrorCode::ApprovalPolicyNotRegistered);
        assert_eq!(error.code(), Some(ErrorCode::ApprovalPolicyNotRegistered));
        assert_eq!(error.class(), ErrorClass::Internal);
    }

    #[test]
    fn frozen_error_codes_cover_contract_set() {
        assert_eq!(ErrorCode::ALL.len(), 22);
        assert!(ErrorCode::ALL.contains(&ErrorCode::ApprovalGenericWorkItemMutationForbidden));
    }

    #[test]
    fn known_duplicate_export_keeps_exact_owned_index_matrix() {
        let cases = [
            ("uk_work_items_open_fulfillment_object", "该履约对象已存在待办任务，请刷新后重试"),
            ("uk_work_items_open_customer_acceptance_object", "该销售单已存在待办客户验收任务，请刷新后重试"),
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
