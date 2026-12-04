use erp_query_error::{Error, WorkflowErrorCode};
use mongodb::error::Error as MongoError;

#[test]
fn domain_conversions_preserve_all_declared_payload_variants() {
    macro_rules! check_domain {
        ($provider:ident) => {
            check_domain!($provider, include_receipt_duplicate);
        };
        ($provider:ident, include_receipt_duplicate) => {
            check_domain!($provider, common_variants);
            let source = persistence_core::Error::DuplicateKey(MongoError::custom("receipt payload"));
            let error = Error::from($provider::Error::ReceiptDuplicate(source));
            assert!(std::error::Error::source(&error).is_some());
            assert!(matches!(error, Error::ReceiptDuplicate(persistence_core::Error::DuplicateKey(_))));
        };
        ($provider:ident, common_variants) => {
            assert!(matches!(Error::from($provider::Error::Internal("payload".to_string())), Error::Internal(value) if value == "payload"));
            assert!(matches!(Error::from($provider::Error::NotFound("payload".to_string())), Error::NotFound(value) if value == "payload"));
            assert!(matches!(Error::from($provider::Error::ValidationError("payload".to_string())), Error::ValidationError(value) if value == "payload"));
            assert!(matches!(Error::from($provider::Error::BusinessLogicError("payload".to_string())), Error::BusinessLogicError(value) if value == "payload"));
            assert!(matches!(Error::from($provider::Error::ConflictError("payload".to_string())), Error::ConflictError(value) if value == "payload"));
            assert!(matches!(Error::from($provider::Error::Forbidden("payload".to_string())), Error::Forbidden(value) if value == "payload"));
            assert!(matches!(Error::from($provider::Error::Unauthenticated("payload".to_string())), Error::Unauthenticated(value) if value == "payload"));
            assert!(matches!(Error::from($provider::Error::Logic(erp_core::Error::from("logic"))), Error::Logic(_)));
            let source = persistence_core::Error::TransientTransactionConflict(MongoError::custom("transient payload"));
            let error = Error::from($provider::Error::TransientTransaction(source));
            assert!(std::error::Error::source(&error).is_some());
            assert!(matches!(error, Error::TransientTransaction(persistence_core::Error::TransientTransactionConflict(_))));
            let source = persistence_core::Error::CommitOutcomeUnknown(MongoError::custom("unknown payload"));
            let error = Error::from($provider::Error::OutcomeUnknown(source));
            assert!(std::error::Error::source(&error).is_some());
            assert!(matches!(error, Error::OutcomeUnknown(persistence_core::Error::CommitOutcomeUnknown(_))));
            let source = persistence_core::Error::EntityMetadataOutOfRange("field-marker");
            let error = Error::from($provider::Error::RepositoryError(source));
            assert!(std::error::Error::source(&error).is_none());
            assert!(matches!(error, Error::RepositoryError(persistence_core::Error::EntityMetadataOutOfRange("field-marker"))));
        };
    }

    check_domain!(erp_identity);
    check_domain!(erp_workflow);
    check_domain!(erp_party);
    check_domain!(erp_customer);
    check_domain!(erp_supplier);
    check_domain!(erp_support);
    check_domain!(erp_audit);
    check_domain!(erp_catalog);
    check_domain!(erp_warehouse);
    check_domain!(erp_contract);
    check_domain!(erp_inventory);
    check_domain!(erp_finance);
    check_domain!(erp_sales);
    check_domain!(erp_integration);
    check_domain!(erp_supply);
    check_domain!(erp_returns);
    // 履约域已删除 `ReceiptDuplicate`（唯一冲突按 `uk_*` 索引名细化为 `ConflictError` 并携带具体文案），
    // 只覆盖其余同构变体；冲突文案路径由仓储单测覆盖。
    check_domain!(erp_fulfillment, common_variants);
    check_domain!(erp_procurement);
    check_domain!(erp_import);

    assert!(
        matches!(Error::from(erp_identity::Error::Rbac("identity".to_string())), Error::Rbac(message) if message == "identity")
    );
    assert!(
        matches!(Error::from(erp_workflow::Error::Rbac("workflow".to_string())), Error::Rbac(message) if message == "workflow")
    );

    for code in WorkflowErrorCode::ALL {
        assert!(
            matches!(Error::from(erp_workflow::Error::Coded(code)), Error::Coded(actual) if actual == code)
        );
    }
}
