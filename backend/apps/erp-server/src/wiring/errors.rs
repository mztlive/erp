//! 应用边界拥有的错误类型；领域错误载荷与命令恢复分类保持冻结合同。

pub(crate) mod adapters;
pub(crate) mod authorization;
pub(crate) mod workflow;

use application_core::{ErrorClass, ValidationIssues};
use erp_audit::AuditAttemptResult;
use erp_audit::execution::AuditFailure;
use erp_workflow::ErrorCode as WorkflowErrorCode;

/// 应用边界结果，不通过旧 services 或另一应用边界定义别名。
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("系统内部错误: {0}")]
    Internal(String),

    #[error("数据不存在: {0}")]
    NotFound(String),

    #[error("参数验证失败: {0}")]
    ValidationError(String),

    /// 字段校验明细，跨边界不得压成字符串。
    #[error(transparent)]
    InvalidInput(#[from] ValidationIssues),

    #[error("业务逻辑错误: {0}")]
    BusinessLogicError(String),

    #[error("数据冲突: {0}")]
    ConflictError(String),

    #[error("数据冲突: 数据已存在，请勿重复提交")]
    ReceiptDuplicate(#[source] persistence_core::Error),

    #[error("数据冲突: 并发事务冲突，请重试")]
    TransientTransaction(#[source] persistence_core::Error),

    #[error("权限不足: {0}")]
    Forbidden(String),

    #[error("认证失败: {0}")]
    Unauthenticated(String),

    #[error(transparent)]
    Logic(#[from] erp_core::Error),

    #[error("RBAC 错误: {0}")]
    Rbac(String),

    #[error("操作结果暂无法确认，请查询当前状态后再决定是否重试")]
    OutcomeUnknown(#[source] persistence_core::Error),

    /// 业务提交已确定完成，仅返回结果暂不可读取。
    #[error("操作已提交，但当前无法读取结果，请稍后查询处理状态")]
    CommittedResultUnavailable(String),

    #[error("数据库错误：{0}")]
    RepositoryError(persistence_core::Error),

    #[error("{0}")]
    Coded(WorkflowErrorCode),
}

impl From<application_core::Error> for Error {
    // 为组合层接入共享应用合同错误，按原分类保留失败载荷交上层处理。
    fn from(error: application_core::Error) -> Self {
        match error {
            application_core::Error::Internal(message) => Self::Internal(message),
            application_core::Error::ValidationError(message) => Self::ValidationError(message),
            application_core::Error::InvalidInput(message) => Self::InvalidInput(message),
        }
    }
}

// 同构提供方只做穷尽载荷移动；非同构场景 adapter 继续在各自调用点处理。
macro_rules! from_domain {
    ($provider:ident $(, $extra:ident)*) => {
        impl From<$provider::Error> for Error {
            fn from(error: $provider::Error) -> Self {
                match error {
                    $provider::Error::Internal(payload) => Self::Internal(payload),
                    $provider::Error::NotFound(payload) => Self::NotFound(payload),
                    $provider::Error::ValidationError(payload) => Self::ValidationError(payload),
                    $provider::Error::InvalidInput(payload) => Self::InvalidInput(payload),
                    $provider::Error::BusinessLogicError(payload) => Self::BusinessLogicError(payload),
                    $provider::Error::ConflictError(payload) => Self::ConflictError(payload),
                    $provider::Error::ReceiptDuplicate(payload) => Self::ReceiptDuplicate(payload),
                    $provider::Error::TransientTransaction(payload) => Self::TransientTransaction(payload),
                    $provider::Error::Forbidden(payload) => Self::Forbidden(payload),
                    $provider::Error::Unauthenticated(payload) => Self::Unauthenticated(payload),
                    $provider::Error::Logic(payload) => Self::Logic(payload),
                    $provider::Error::OutcomeUnknown(payload) => Self::OutcomeUnknown(payload),
                    $provider::Error::RepositoryError(payload) => Self::RepositoryError(payload),
                    $( $provider::Error::$extra(payload) => Self::$extra(payload), )*
                }
            }
        }
    };
}

from_domain!(erp_identity, Rbac);
from_domain!(erp_data_import, Rbac, Coded, CommittedResultUnavailable);
from_domain!(erp_supplier_catalog, Rbac, Coded);
from_domain!(erp_approval_runtime, Rbac, Coded);
from_domain!(erp_file_assets);
from_domain!(erp_workflow, Rbac, Coded);
from_domain!(erp_party);
from_domain!(erp_customer);
from_domain!(erp_supplier);
from_domain!(erp_support);
from_domain!(erp_audit);
from_domain!(erp_catalog);
from_domain!(erp_warehouse);
from_domain!(erp_contract);
from_domain!(erp_inventory);
from_domain!(erp_finance);
from_domain!(erp_integration);
from_domain!(erp_supply);
from_domain!(erp_returns);
impl From<erp_fulfillment::Error> for Error {
    // 跨域履约失败时保留原类别；唯一键冲突在履约域已按索引归为 `ConflictError`，不再依赖 `ReceiptDuplicate`。
    fn from(error: erp_fulfillment::Error) -> Self {
        match error {
            erp_fulfillment::Error::Internal(payload) => Self::Internal(payload),
            erp_fulfillment::Error::NotFound(payload) => Self::NotFound(payload),
            erp_fulfillment::Error::ValidationError(payload) => Self::ValidationError(payload),
            erp_fulfillment::Error::InvalidInput(payload) => Self::InvalidInput(payload),
            erp_fulfillment::Error::BusinessLogicError(payload) => Self::BusinessLogicError(payload),
            erp_fulfillment::Error::ConflictError(payload) => Self::ConflictError(payload),
            erp_fulfillment::Error::TransientTransaction(payload) => Self::TransientTransaction(payload),
            erp_fulfillment::Error::Forbidden(payload) => Self::Forbidden(payload),
            erp_fulfillment::Error::Unauthenticated(payload) => Self::Unauthenticated(payload),
            erp_fulfillment::Error::Logic(payload) => Self::Logic(payload),
            erp_fulfillment::Error::OutcomeUnknown(payload) => Self::OutcomeUnknown(payload),
            erp_fulfillment::Error::RepositoryError(payload) => Self::RepositoryError(payload),
        }
    }
}
from_domain!(erp_procurement);
from_domain!(erp_import);

impl From<erp_sales::Error> for Error {
    // 将销售业务失败交给组合层时，将选品专用错误归到既有冲突、业务或内部类别。
    fn from(error: erp_sales::Error) -> Self {
        match error {
            erp_sales::Error::Internal(payload) => Self::Internal(payload),
            erp_sales::Error::NotFound(payload) => Self::NotFound(payload),
            erp_sales::Error::ValidationError(payload) => Self::ValidationError(payload),
            erp_sales::Error::InvalidInput(payload) => Self::InvalidInput(payload),
            erp_sales::Error::BusinessLogicError(payload) => Self::BusinessLogicError(payload),
            erp_sales::Error::ConflictError(payload) => Self::ConflictError(payload),
            erp_sales::Error::SelectionConflict(payload) => Self::ConflictError(payload),
            erp_sales::Error::SelectionEnded(payload) => Self::BusinessLogicError(payload),
            erp_sales::Error::SelectionLimitExceeded(payload) => Self::BusinessLogicError(payload),
            erp_sales::Error::SelectionPrepareFailed(payload) => Self::BusinessLogicError(payload),
            erp_sales::Error::SelectionPendingCheck(payload) => Self::Internal(payload),
            erp_sales::Error::ReceiptDuplicate(payload) => Self::ReceiptDuplicate(payload),
            erp_sales::Error::TransientTransaction(payload) => Self::TransientTransaction(payload),
            erp_sales::Error::Forbidden(payload) => Self::Forbidden(payload),
            erp_sales::Error::Unauthenticated(payload) => Self::Unauthenticated(payload),
            erp_sales::Error::Logic(payload) => Self::Logic(payload),
            erp_sales::Error::OutcomeUnknown(payload) => Self::OutcomeUnknown(payload),
            erp_sales::Error::RepositoryError(payload) => Self::RepositoryError(payload),
        }
    }
}

impl From<persistence_core::Error> for Error {
    // 跨域命令失败后保留原持久化分类及错误，仅归档索引交 HTTP 兼容层生成旧提示。
    fn from(error: persistence_core::Error) -> Self {
        match error {
            error @ persistence_core::Error::DuplicateKey(_) => {
                if historical_http_index(error.duplicate_index_name()) {
                    // 这三个索引无活动生产者。保留 typed DuplicateKey，不能伪装成回执重复。
                    Self::RepositoryError(error)
                } else {
                    Self::ConflictError(duplicate_key_conflict_message(&error))
                }
            },
            persistence_core::Error::OptimisticLockingError => {
                Self::ConflictError("当前资料已有更新版本，请刷新核对后再试".to_string())
            },
            error @ persistence_core::Error::TransientTransactionConflict(_) => {
                Self::TransientTransaction(error)
            },
            error @ persistence_core::Error::CommitOutcomeUnknown(_) => Self::OutcomeUnknown(error),
            other => Self::RepositoryError(other),
        }
    }
}

// 保留三个已归档的 HTTP 索引供原协议兼容；识别不决定文案，也不授予命令恢复资格。
fn historical_http_index(index_name: Option<&str>) -> bool {
    matches!(
        index_name,
        Some("uk_procurement_confirmation_lines_confirmation_line")
            | Some("uk_procurement_confirmation_lines_active_confirmation_line")
            | Some("uk_product_publication_revisions_publication_revision")
    )
}

fn duplicate_key_conflict_message(error: &persistence_core::Error) -> String {
    duplicate_index_conflict_message(error.duplicate_index_name())
}

// 按数据库索引的拥有域查已知冲突提示；未命名或未知索引继续使用通用文案。
fn duplicate_index_conflict_message(index_name: Option<&str>) -> String {
    index_name
        .and_then(|name| {
            erp_party::known_duplicate_index_message(name)
                .or_else(|| erp_supplier::known_duplicate_index_message(name))
                .or_else(|| erp_supply::known_duplicate_index_message(name))
                .or_else(|| erp_contract::known_duplicate_index_message(name))
                .or_else(|| erp_procurement::known_duplicate_index_message(name))
                .or_else(|| erp_customer::known_duplicate_index_message(name))
                .or_else(|| erp_workflow::known_duplicate_index_message(name))
        })
        .unwrap_or("数据已存在，请勿重复提交")
        .to_string()
}

impl From<validator::ValidationErrors> for Error {
    // 把请求字段验证失败转换为编排层 `InvalidInput`，供上层按字段返回校验问题。
    fn from(err: validator::ValidationErrors) -> Self {
        Error::InvalidInput(err.into())
    }
}

impl Error {
    /// 判断失败后服务端是否仍可能已经提交。
    /// 已提交但结果不可读、提交结果未知、重复回执或瞬态事务冲突时返回 `true`。
    pub fn command_may_have_committed(&self) -> bool {
        matches!(
            self,
            Self::CommittedResultUnavailable(_)
                | Self::OutcomeUnknown(_)
                | Self::ReceiptDuplicate(_)
                | Self::TransientTransaction(_)
        )
    }
    /// 把合同冻结的审批稳定码原样包成 `Error::Coded`，不在此处改写类别。
    ///
    /// 类别仍由稳定码自身决定：`APPROVAL_POLICY_NOT_REGISTERED` 为内部错误，
    /// 未指派给操作人为拒绝，定义非法与驳回原因必填为业务规则，其余为冲突。
    /// `code` 为合同冻结的结构化错误码。
    /// 返回已带该稳定码的应用错误。
    pub const fn from_approval_code(code: WorkflowErrorCode) -> Self {
        Self::Coded(code)
    }

    /// 返回结构化应用错误码。
    /// 仅 `Coded` 返回稳定码；普通业务文案返回 `None`，不得被反向解析。
    pub const fn code(&self) -> Option<WorkflowErrorCode> {
        match self {
            Self::Coded(code) => Some(*code),
            _ => None,
        }
    }
}

impl AuditFailure for Error {
    fn audit_attempt_result(&self) -> AuditAttemptResult {
        match self {
            Self::OutcomeUnknown(_) => AuditAttemptResult::Unknown,
            Self::ValidationError(_)
            | Self::BusinessLogicError(_)
            | Self::NotFound(_)
            | Self::Forbidden(_)
            | Self::Unauthenticated(_) => AuditAttemptResult::Rejected,
            Self::Coded(code) if code.class() != ErrorClass::Internal => AuditAttemptResult::Rejected,
            _ => AuditAttemptResult::Failed,
        }
    }
    fn outcome_unknown(&self) -> bool {
        matches!(self, Self::OutcomeUnknown(_))
    }
}

// Process 调用读模型时按全部 14 个 variant 穷尽接收；读模型没有反向依赖。
from_domain!(erp_read_models, Rbac, Coded);
impl erp_approval_runtime::approval_recovery::ApprovalCommandFailure for Error {
    fn command_may_have_committed(&self) -> bool {
        self.command_may_have_committed()
    }
}

from_domain!(erp_master_data, Rbac);

from_domain!(erp_supplier_orders, Rbac, Coded);

from_domain!(erp_order_to_cash, Rbac, Coded, CommittedResultUnavailable);

from_domain!(erp_procure_to_pay, Rbac, Coded);

from_domain!(erp_fulfillment_execution, Rbac, Coded);

from_domain!(erp_finance_posting, Rbac, Coded, CommittedResultUnavailable);

from_domain!(erp_reverse_flow, Rbac, Coded);

from_domain!(erp_supply_settlement, Rbac, Coded);

from_domain!(erp_demo_data, Rbac, Coded);

impl Error {
    pub(crate) fn supplier_batch_scope_required() -> Self {
        Self::Forbidden("门户仅支持本供应商批量任务".into())
    }

    pub(crate) fn supplier_order_execution_setup_missing() -> Self {
        Self::NotFound("此订单尚未配置自动下单接入，请先完善供应商连接设置".into())
    }

    pub(crate) fn supplier_agreement_required() -> Self {
        Self::BusinessLogicError("供应商协议尚未配置".into())
    }

    pub(crate) fn supplier_agreement_missing() -> Self {
        Self::NotFound("供应商协议尚未配置".into())
    }

    pub(crate) fn authoritative_approval_order_missing() -> Self {
        Self::Internal("审批订单缺少权威来源".into())
    }

    pub(crate) fn workflow_event_unregistered() -> Self {
        Self::ValidationError("工作流业务事件未登记".into())
    }

    pub(crate) fn workflow_event_command_mismatch() -> Self {
        Self::ValidationError("工作流业务事件与命令不一致".into())
    }
}

#[cfg(test)]
mod tests {
    use application_core::ErrorClass;
    use erp_workflow::ErrorCode;
    use mongodb::error::Error as MongoError;

    use super::{Error, WorkflowErrorCode, duplicate_index_conflict_message};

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
    fn optimistic_locking_error_maps_to_conflict() {
        let error = Error::from(persistence_core::Error::OptimisticLockingError);

        assert!(matches!(error, Error::ConflictError(_)));
    }

    #[test]
    fn duplicate_key_error_maps_to_conflict() {
        let error = Error::from(persistence_core::Error::DuplicateKey(MongoError::custom("duplicate key")));

        assert!(matches!(error, Error::ConflictError(_)));
        assert_eq!(error.to_string(), "数据冲突: 数据已存在，请勿重复提交");
    }

    #[test]
    fn known_party_duplicate_index_maps_to_field_message() {
        let message = duplicate_index_conflict_message(Some("uk_parties_party_no"));

        assert_eq!(message, "主体编号已存在");
    }

    #[test]
    fn contract_number_duplicate_index_maps_to_contract_message() {
        let message = duplicate_index_conflict_message(Some("uk_contracts_contract_no"));

        assert_eq!(message, "合同编号已存在");
    }

    #[test]
    fn fulfillment_open_task_duplicate_maps_to_refresh_message() {
        let message = duplicate_index_conflict_message(Some("uk_work_items_open_fulfillment_object"));

        assert_eq!(message, "该履约对象已存在待办任务，请刷新后重试");
    }

    #[test]
    fn customer_acceptance_open_task_duplicate_maps_to_refresh_message() {
        let message = duplicate_index_conflict_message(Some("uk_work_items_open_customer_acceptance_object"));

        assert_eq!(message, "该销售单已存在待办客户验收任务，请刷新后重试");
    }

    #[test]
    fn transient_transaction_error_maps_to_conflict() {
        let error = Error::from(persistence_core::Error::TransientTransactionConflict(MongoError::custom(
            "write conflict",
        )));

        assert!(matches!(&error, Error::TransientTransaction(_)));
        assert_eq!(error.to_string(), "数据冲突: 并发事务冲突，请重试");
        assert!(std::error::Error::source(&error).is_some());
    }

    #[test]
    fn receipt_duplicate_keeps_source_and_existing_conflict_wire_message() {
        let error = Error::ReceiptDuplicate(persistence_core::Error::DuplicateKey(MongoError::custom(
            "duplicate receipt",
        )));

        assert_eq!(error.to_string(), "数据冲突: 数据已存在，请勿重复提交");
        assert!(std::error::Error::source(&error).is_some());
    }

    #[test]
    fn other_database_error_remains_repository_error() {
        let error =
            Error::from(persistence_core::Error::DatabaseError(MongoError::custom("connection failed")));

        assert!(matches!(error, Error::RepositoryError(_)));
    }

    #[test]
    fn unknown_commit_outcome_has_dedicated_service_semantics() {
        let error =
            Error::from(persistence_core::Error::CommitOutcomeUnknown(MongoError::custom("unknown commit")));

        assert!(matches!(&error, Error::OutcomeUnknown(_)));
        assert_eq!(error.to_string(), "操作结果暂无法确认，请查询当前状态后再决定是否重试");
    }

    #[test]
    fn approval_policy_not_registered_is_internal() {
        let error = Error::from_approval_code(ErrorCode::ApprovalPolicyNotRegistered);
        assert_eq!(error.code(), Some(ErrorCode::ApprovalPolicyNotRegistered));
        assert_eq!(error.code().expect("code").class(), ErrorClass::Internal);
    }

    #[test]
    fn contract_unprocessable_codes_are_business_logic_not_validation() {
        for code in [ErrorCode::ApprovalDefinitionInvalid, ErrorCode::ApprovalRejectReasonRequired] {
            let error = Error::from_approval_code(code);
            assert_eq!(code.class(), ErrorClass::BusinessRule, "{code} 必须是 422 语义");
            assert_eq!(error.code(), Some(code));
        }
    }

    #[test]
    fn approval_stable_codes_are_exhaustive() {
        assert_eq!(ErrorCode::ALL.len(), 22);
        assert!(ErrorCode::ALL.iter().all(|code| code.as_str().starts_with("APPROVAL_")
            || *code == ErrorCode::ResourceAuthorizationNotReady));
    }
    #[test]
    fn historical_indexes_keep_typed_duplicate_for_http() {
        for index in [
            "uk_procurement_confirmation_lines_confirmation_line",
            "uk_procurement_confirmation_lines_active_confirmation_line",
            "uk_product_publication_revisions_publication_revision",
        ] {
            let error = Error::from(named_duplicate(index));
            assert!(!matches!(&error, Error::ReceiptDuplicate(_)));
            let Error::RepositoryError(source) = error else {
                panic!("historical duplicate must remain typed until HTTP");
            };
            assert!(matches!(&source, persistence_core::Error::DuplicateKey(_)));
            assert_eq!(source.duplicate_index_name(), Some(index));
        }
    }

    #[test]
    fn unknown_duplicate_and_similar_historical_name_remain_ordinary_conflict() {
        for index in ["unknown_index", "uk_product_publication_revisions_publication_revision_extra"] {
            let error = Error::from(named_duplicate(index));
            assert!(matches!(&error, Error::ConflictError(message) if message == "数据已存在，请勿重复提交"));
        }
    }

    #[test]
    fn validator_conversion_preserves_field_path() {
        let mut source = validator::ValidationErrors::new();
        source.add("field", validator::ValidationError::new("invalid"));
        assert!(
            matches!(Error::from(source), Error::InvalidInput(issues) if issues.fields().contains_key("field"))
        );
    }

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

    #[test]
    fn only_commit_related_variants_allow_command_receipt_recovery() {
        let cases = [
            (Error::Internal("x".to_string()), false),
            (Error::NotFound("x".to_string()), false),
            (Error::ValidationError("x".to_string()), false),
            (Error::BusinessLogicError("x".to_string()), false),
            (Error::ConflictError("x".to_string()), false),
            (Error::ReceiptDuplicate(persistence_core::Error::DuplicateKey(MongoError::custom("x"))), true),
            (
                Error::TransientTransaction(persistence_core::Error::TransientTransactionConflict(
                    MongoError::custom("x"),
                )),
                true,
            ),
            (Error::Forbidden("x".to_string()), false),
            (Error::Unauthenticated("x".to_string()), false),
            (Error::Logic(erp_core::Error::from("x")), false),
            (Error::Rbac("x".to_string()), false),
            (
                Error::OutcomeUnknown(persistence_core::Error::CommitOutcomeUnknown(MongoError::custom("x"))),
                true,
            ),
            (Error::RepositoryError(persistence_core::Error::EntityMetadataOutOfRange("x")), false),
            (Error::Coded(WorkflowErrorCode::ApprovalTaskVersionConflict), false),
        ];
        for (error, expected) in cases {
            assert_eq!(error.command_may_have_committed(), expected, "{error:?}");
        }
    }

    #[test]
    fn read_model_bridge_preserves_typed_errors_and_workflow_code() {
        let error = Error::from(erp_read_models::Error::ReceiptDuplicate(named_duplicate("receipt-index")));
        assert!(
            matches!(&error, Error::ReceiptDuplicate(source) if source.duplicate_index_name() == Some("receipt-index"))
        );
        assert!(error.command_may_have_committed());
        let code = WorkflowErrorCode::ApprovalAlreadyStarted;
        assert!(
            matches!(Error::from(erp_read_models::Error::Coded(code)), Error::Coded(actual) if actual == code)
        );
        assert!(
            matches!(Error::from(erp_read_models::Error::Rbac("rbac".to_string())), Error::Rbac(message) if message == "rbac")
        );
    }
}

#[cfg(test)]
mod orchestration_error_tests {
    use super::*;

    #[test]
    fn committed_result_preserves_recovery_without_claiming_unknown_commit() {
        let error = Error::from(erp_finance_posting::Error::CommittedResultUnavailable(
            "private read failure".into(),
        ));
        assert!(error.command_may_have_committed());
        assert!(!error.outcome_unknown());
        assert!(!error.to_string().contains("private read failure"));
        assert!(
            matches!(error, Error::CommittedResultUnavailable(message) if message == "private read failure")
        );
    }

    #[test]
    fn orchestration_bridges_preserve_field_payloads_stable_codes_and_unknown_sources() {
        macro_rules! check {
            ($provider:ident) => {
                let issues = ValidationIssues::field("lines[0].quantity", "必须大于零");
                assert!(matches!(Error::from($provider::Error::InvalidInput(issues.clone())), Error::InvalidInput(actual) if actual == issues));
                assert!(matches!(Error::from($provider::Error::Rbac("rbac-payload".into())), Error::Rbac(actual) if actual == "rbac-payload"));
                let code = WorkflowErrorCode::ApprovalTaskVersionConflict;
                assert!(matches!(Error::from($provider::Error::Coded(code)), Error::Coded(actual) if actual == code));
                let original = persistence_core::Error::CommitOutcomeUnknown(mongodb::error::Error::custom("orchestration-commit"));
                let Error::OutcomeUnknown(persistence_core::Error::CommitOutcomeUnknown(source)) = Error::from($provider::Error::OutcomeUnknown(original)) else { panic!("unknown outcome must retain typed source"); };
                assert_eq!(source.get_custom::<&str>(), Some(&"orchestration-commit"));
            };
        }
        check!(erp_supplier_orders);
        check!(erp_order_to_cash);
        check!(erp_procure_to_pay);
        check!(erp_fulfillment_execution);
        check!(erp_finance_posting);
        check!(erp_reverse_flow);
        check!(erp_supply_settlement);
        check!(erp_demo_data);
    }
}
