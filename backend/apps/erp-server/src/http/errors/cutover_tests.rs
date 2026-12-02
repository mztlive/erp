//! 阶段 17 HTTP 黄金矩阵：只构造内存错误，实际经过 From 与 IntoResponse。

use axum::body::to_bytes;
use axum::http::header::{CONTENT_TYPE, RETRY_AFTER};
use axum::response::IntoResponse;
use erp_workflow::ErrorCode;
use mongodb::bson::{deserialize_from_document, doc};
use mongodb::error::{Error as MongoError, ErrorKind, WriteError, WriteFailure};
use serde_json::{Value, json};

use super::{Error, wiring_errors};

const INTERNAL_MESSAGE: &str = "系统暂时无法完成操作，请稍后重试；如仍失败，请联系支持人员";
const UNKNOWN_MESSAGE: &str = "操作结果暂无法确认，请先查询当前状态，确认未处理后再决定是否重试";
const CONCURRENT_MESSAGE: &str = "相关资料正在被其他操作更新，请刷新并核对后再试";
const DUPLICATE_MESSAGE: &str = "数据已存在，请勿重复提交";

struct Expected {
    status: u16,
    code: &'static str,
    message: String,
    retryable: bool,
    field_errors: Option<Value>,
    retry_after: Option<&'static str>,
}

impl Expected {
    fn new(status: u16, code: &'static str, message: &str, retryable: bool) -> Self {
        Self { status, code, message: message.into(), retryable, field_errors: None, retry_after: None }
    }

    fn internal() -> Self {
        Self::new(500, "INTERNAL_ERROR", INTERNAL_MESSAGE, true)
    }

    fn conflict(message: &'static str) -> Self {
        Self::new(409, "CONFLICT", message, false)
    }
}

// 按独立期望值断言实际状态、完整 JSON 信封及响应头，避免用同一映射函数同时生成预期和实际结果。
async fn assert_response(label: &str, error: Error, expected: Expected) {
    let response = error.into_response();
    assert_eq!(response.status().as_u16(), expected.status, "{label}: HTTP status");
    assert_eq!(
        response.headers().get(CONTENT_TYPE).and_then(|value| value.to_str().ok()),
        Some("application/json"),
        "{label}: Content-Type"
    );
    assert_eq!(
        response.headers().get(RETRY_AFTER).and_then(|value| value.to_str().ok()),
        expected.retry_after,
        "{label}: Retry-After"
    );
    let bytes = to_bytes(response.into_body(), usize::MAX).await.expect("HTTP body");
    let actual: Value = serde_json::from_slice(&bytes).expect("HTTP JSON");
    let mut body = json!({
        "status": expected.status,
        "errorMessage": expected.message,
        "code": expected.code,
        "retryable": expected.retryable,
        "data": null,
        "success": false,
    });
    if let Some(fields) = expected.field_errors {
        body["fieldErrors"] = fields;
    }
    assert_eq!(actual, body, "{label}: complete response envelope");
}

fn duplicate(index: Option<&str>) -> persistence_core::Error {
    let message = match index {
        Some(name) => {
            format!("E11000 duplicate key error collection: erp.fixture index: {name} dup key: {{}}")
        },
        None => "E11000 duplicate key without an index name".to_string(),
    };
    let write: WriteError = deserialize_from_document(doc! {
        "code": 11000, "codeName": "DuplicateKey", "errmsg": message, "errInfo": null,
    })
    .expect("Mongo write error fixture");
    persistence_core::Error::from(MongoError::from(ErrorKind::Write(WriteFailure::WriteError(write))))
}

fn database_error() -> persistence_core::Error {
    persistence_core::Error::DatabaseError(MongoError::custom("database password leaked"))
}

fn unknown() -> persistence_core::Error {
    persistence_core::Error::CommitOutcomeUnknown(MongoError::custom("driver commit details"))
}

fn transient() -> persistence_core::Error {
    persistence_core::Error::TransientTransactionConflict(MongoError::custom("driver conflict details"))
}

/// 每个条目直接构造实际提供方的 variant，黄金预期与生产 Error 映射解耦。
macro_rules! common_cases {
    ($provider:ident) => {{
        common_cases!($provider, include_receipt_duplicate)
    }};
    ($provider:ident, include_receipt_duplicate) => {{
        use $provider::Error as Source;
        let mut cases = common_cases!($provider, common_variants);
        cases.insert(
            5,
            (
                "ReceiptDuplicate",
                Error::from(Source::ReceiptDuplicate(duplicate(None))),
                Expected::conflict(DUPLICATE_MESSAGE),
            ),
        );
        cases
    }};
    ($provider:ident, common_variants) => {{
        use $provider::Error as Source;
        vec![
            (
                "Internal",
                Error::from(Source::Internal("database password leaked".into())),
                Expected::internal(),
            ),
            (
                "NotFound",
                Error::from(Source::NotFound("该订单不存在，请刷新后重试".into())),
                Expected::new(404, "NOT_FOUND", "该订单不存在，请刷新后重试", false),
            ),
            (
                "ValidationError",
                Error::from(Source::ValidationError("名称不能为空，请填写后重试".into())),
                Expected::new(400, "INVALID_REQUEST", "名称不能为空，请填写后重试", false),
            ),
            (
                "BusinessLogicError",
                Error::from(Source::BusinessLogicError(
                    "金额超过可用余额，请核对后重试".into(),
                )),
                Expected::new(
                    422,
                    "BUSINESS_RULE_BLOCKED",
                    "金额超过可用余额，请核对后重试",
                    false,
                ),
            ),
            (
                "ConflictError",
                Error::from(Source::ConflictError("资料已更新，请刷新后重试".into())),
                Expected::conflict("资料已更新，请刷新后重试"),
            ),
            (
                "TransientTransaction",
                Error::from(Source::TransientTransaction(transient())),
                Expected::conflict(CONCURRENT_MESSAGE),
            ),
            (
                "Forbidden",
                Error::from(Source::Forbidden("当前账号不能查看资料，请联系管理员".into())),
                Expected::new(
                    403,
                    "PERMISSION_DENIED",
                    "当前账号不能查看资料，请联系管理员",
                    false,
                ),
            ),
            (
                "Unauthenticated",
                Error::from(Source::Unauthenticated("token secret leaked".into())),
                Expected::new(401, "UNAUTHENTICATED", "登录状态已失效，请重新登录", false),
            ),
            (
                "Logic",
                Error::from(Source::Logic(erp_core::Error::from("余额不足，请核对后重试"))),
                Expected::new(422, "BUSINESS_RULE_BLOCKED", "余额不足，请核对后重试", false),
            ),
            (
                "OutcomeUnknown",
                Error::from(Source::OutcomeUnknown(unknown())),
                Expected::new(500, "OUTCOME_UNKNOWN", UNKNOWN_MESSAGE, false),
            ),
            (
                "RepositoryError",
                Error::from(Source::RepositoryError(database_error())),
                Expected::internal(),
            ),
        ]
    }};
}

#[tokio::test]
async fn all_nineteen_domain_common_variants_keep_http_contract() {
    let domains = [
        ("identity", common_cases!(erp_identity)),
        ("audit", common_cases!(erp_audit)),
        ("workflow", common_cases!(erp_workflow)),
        ("support", common_cases!(erp_support)),
        ("party", common_cases!(erp_party)),
        ("customer", common_cases!(erp_customer)),
        ("supplier", common_cases!(erp_supplier)),
        ("catalog", common_cases!(erp_catalog)),
        ("warehouse", common_cases!(erp_warehouse)),
        ("contract", common_cases!(erp_contract)),
        ("inventory", common_cases!(erp_inventory)),
        ("finance", common_cases!(erp_finance)),
        ("sales", common_cases!(erp_sales)),
        ("procurement", common_cases!(erp_procurement)),
        // 履约域已删除 `ReceiptDuplicate`（唯一冲突按 `uk_*` 索引名细化为 `ConflictError` 并携带具体文案，
        // 由 `ConflictError` 用例覆盖）；其余同构变体照常覆盖。
        ("fulfillment", common_cases!(erp_fulfillment, common_variants)),
        ("returns", common_cases!(erp_returns)),
        ("integration", common_cases!(erp_integration)),
        ("supply", common_cases!(erp_supply)),
        ("import", common_cases!(erp_import)),
    ];
    for (domain, cases) in domains {
        let expected_len = if domain == "fulfillment" { 11 } else { 12 };
        assert_eq!(cases.len(), expected_len, "{domain}: common variant count");
        for (variant, error, expected) in cases {
            assert_response(&format!("{domain}::{variant}"), error, expected).await;
        }
    }
}

#[tokio::test]
async fn orchestration_and_read_model_common_variants_keep_http_contract() {
    for (boundary, cases) in [
        ("wiring", common_cases!(wiring_errors)),
        ("read_model", common_cases!(erp_read_models)),
        ("erp_approval_runtime", common_cases!(erp_approval_runtime)),
        ("erp_data_import", common_cases!(erp_data_import)),
        ("erp_demo_data", common_cases!(erp_demo_data)),
        ("erp_file_assets", common_cases!(erp_file_assets)),
        ("erp_finance_posting", common_cases!(erp_finance_posting)),
        ("erp_fulfillment_execution", common_cases!(erp_fulfillment_execution)),
        ("erp_master_data", common_cases!(erp_master_data)),
        ("erp_order_to_cash", common_cases!(erp_order_to_cash)),
        ("erp_procure_to_pay", common_cases!(erp_procure_to_pay)),
        ("erp_reverse_flow", common_cases!(erp_reverse_flow)),
        ("erp_supplier_catalog", common_cases!(erp_supplier_catalog)),
        ("erp_supplier_orders", common_cases!(erp_supplier_orders)),
        ("erp_supply_settlement", common_cases!(erp_supply_settlement)),
    ] {
        for (variant, error, expected) in cases {
            assert_response(&format!("{boundary}::{variant}"), error, expected).await;
        }
    }
}

#[tokio::test]
async fn rbac_errors_remain_internal_at_every_real_provider() {
    for (label, error) in [
        ("identity", Error::from(erp_identity::Error::Rbac("secret policy details".into()))),
        ("workflow", Error::from(erp_workflow::Error::Rbac("secret policy details".into()))),
        ("process", Error::from(wiring_errors::Error::Rbac("secret policy details".into()))),
        (
            "erp_approval_runtime",
            Error::from(erp_approval_runtime::Error::Rbac("secret policy details".into())),
        ),
        ("erp_data_import", Error::from(erp_data_import::Error::Rbac("secret policy details".into()))),
        ("erp_demo_data", Error::from(erp_demo_data::Error::Rbac("secret policy details".into()))),
        (
            "erp_finance_posting",
            Error::from(erp_finance_posting::Error::Rbac("secret policy details".into())),
        ),
        (
            "erp_fulfillment_execution",
            Error::from(erp_fulfillment_execution::Error::Rbac("secret policy details".into())),
        ),
        ("erp_master_data", Error::from(erp_master_data::Error::Rbac("secret policy details".into()))),
        ("erp_order_to_cash", Error::from(erp_order_to_cash::Error::Rbac("secret policy details".into()))),
        ("erp_procure_to_pay", Error::from(erp_procure_to_pay::Error::Rbac("secret policy details".into()))),
        ("erp_reverse_flow", Error::from(erp_reverse_flow::Error::Rbac("secret policy details".into()))),
        (
            "erp_supplier_catalog",
            Error::from(erp_supplier_catalog::Error::Rbac("secret policy details".into())),
        ),
        (
            "erp_supplier_orders",
            Error::from(erp_supplier_orders::Error::Rbac("secret policy details".into())),
        ),
        (
            "erp_supply_settlement",
            Error::from(erp_supply_settlement::Error::Rbac("secret policy details".into())),
        ),
        ("read_model", Error::from(erp_read_models::Error::Rbac("secret policy details".into()))),
    ] {
        assert_response(label, error, Expected::internal()).await;
    }
}

/// 审批冻结黄金值，不调用 ErrorCode::class/as_str/retryable 计算预期。
const APPROVAL_CODES: [(ErrorCode, &str, u16, bool); 21] = [
    (ErrorCode::ApprovalPolicyNotRegistered, "APPROVAL_POLICY_NOT_REGISTERED", 500, false),
    (ErrorCode::ApprovalProcessNotConfigured, "APPROVAL_PROCESS_NOT_CONFIGURED", 409, false),
    (ErrorCode::ApprovalDraftSourceNotAvailable, "APPROVAL_DRAFT_SOURCE_NOT_AVAILABLE", 409, false),
    (ErrorCode::ApprovalDefinitionNotDraft, "APPROVAL_DEFINITION_NOT_DRAFT", 409, false),
    (ErrorCode::ApprovalDefinitionVersionConflict, "APPROVAL_DEFINITION_VERSION_CONFLICT", 409, true),
    (ErrorCode::ApprovalDefinitionInvalid, "APPROVAL_DEFINITION_INVALID", 422, false),
    (ErrorCode::ApprovalDefinitionBindingCorrupted, "APPROVAL_DEFINITION_BINDING_CORRUPTED", 409, false),
    (ErrorCode::ApprovalAlreadyStarted, "APPROVAL_ALREADY_STARTED", 409, false),
    (ErrorCode::ApprovalTaskNotOpen, "APPROVAL_TASK_NOT_OPEN", 409, false),
    (ErrorCode::ApprovalTaskNotAssignedToActor, "APPROVAL_TASK_NOT_ASSIGNED_TO_ACTOR", 403, false),
    (ErrorCode::ApprovalTaskVersionConflict, "APPROVAL_TASK_VERSION_CONFLICT", 409, true),
    (ErrorCode::ApprovalInstanceVersionConflict, "APPROVAL_INSTANCE_VERSION_CONFLICT", 409, true),
    (ErrorCode::ApprovalExecutionVersionConflict, "APPROVAL_EXECUTION_VERSION_CONFLICT", 409, true),
    (ErrorCode::ApprovalSubjectVersionConflict, "APPROVAL_SUBJECT_VERSION_CONFLICT", 409, true),
    (ErrorCode::ApprovalRejectReasonRequired, "APPROVAL_REJECT_REASON_REQUIRED", 422, false),
    (ErrorCode::ApprovalInstanceBlocked, "APPROVAL_INSTANCE_BLOCKED", 409, false),
    (ErrorCode::ApprovalResumeNotAllowedForBlocker, "APPROVAL_RESUME_NOT_ALLOWED_FOR_BLOCKER", 409, false),
    (ErrorCode::ApprovalCurrentApproverNotRecovered, "APPROVAL_CURRENT_APPROVER_NOT_RECOVERED", 409, false),
    (ErrorCode::ApprovalBlockedCancelNotAllowed, "APPROVAL_BLOCKED_CANCEL_NOT_ALLOWED", 409, false),
    (
        ErrorCode::ApprovalGenericWorkItemMutationForbidden,
        "APPROVAL_GENERIC_WORK_ITEM_MUTATION_FORBIDDEN",
        409,
        false,
    ),
    (ErrorCode::ApprovalIdempotencyPayloadConflict, "APPROVAL_IDEMPOTENCY_PAYLOAD_CONFLICT", 409, false),
];

#[tokio::test]
async fn all_workflow_codes_keep_http_contract_across_three_boundaries() {
    for (code, text, status, retryable) in APPROVAL_CODES {
        let dedicated = crate::http::handler::approval_instance::error::ApprovalHttpError::coded(
            code,
            "test".into(),
            None,
        )
        .into_response();
        let bytes = to_bytes(dedicated.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        let message = body["errorMessage"].as_str().unwrap();
        for (boundary, error) in [
            ("workflow", Error::from(erp_workflow::Error::Coded(code))),
            ("process", Error::from(wiring_errors::Error::Coded(code))),
            ("erp_approval_runtime", Error::from(erp_approval_runtime::Error::Coded(code))),
            ("erp_data_import", Error::from(erp_data_import::Error::Coded(code))),
            ("erp_demo_data", Error::from(erp_demo_data::Error::Coded(code))),
            ("erp_finance_posting", Error::from(erp_finance_posting::Error::Coded(code))),
            ("erp_fulfillment_execution", Error::from(erp_fulfillment_execution::Error::Coded(code))),
            ("erp_order_to_cash", Error::from(erp_order_to_cash::Error::Coded(code))),
            ("erp_procure_to_pay", Error::from(erp_procure_to_pay::Error::Coded(code))),
            ("erp_reverse_flow", Error::from(erp_reverse_flow::Error::Coded(code))),
            ("erp_supplier_catalog", Error::from(erp_supplier_catalog::Error::Coded(code))),
            ("erp_supplier_orders", Error::from(erp_supplier_orders::Error::Coded(code))),
            ("erp_supply_settlement", Error::from(erp_supply_settlement::Error::Coded(code))),
            ("read_model", Error::from(erp_read_models::Error::Coded(code))),
        ] {
            assert_response(
                &format!("{boundary}::{text}"),
                error,
                Expected::new(status, text, message, retryable),
            )
            .await;
        }
    }
}

const ORIGINAL_INDEXES: [(&str, &str); 17] = [
    ("uk_parties_party_no", "主体编号已存在，请核对当前资料后再操作"),
    ("uk_parties_credit_code", "统一社会信用代码已存在，请核对当前资料后再操作"),
    ("uk_party_bank_accounts_bank_account_no", "银行账户编号已存在，请核对当前资料后再操作"),
    ("uk_party_bank_accounts_party_hmac", "该主体下银行账号已存在，请核对当前资料后再操作"),
    ("uk_supplier_accounts_party", "该主体已绑定供应商角色，请核对当前资料后再操作"),
    ("uk_supplier_accounts_supplier_no", "供应商编号已存在，请核对当前资料后再操作"),
    ("uk_supplier_offerings_supplier_sku", "该供应商 SKU 已登记供给，请核对当前资料后再操作"),
    ("uk_contracts_contract_no", "合同编号已存在，请核对当前资料后再操作"),
    ("uk_purchase_orders_creation_basis", "该采购来源已生成采购单，请核对当前资料后再操作"),
    ("uk_customer_accounts_party", "该主体已绑定客户角色，请核对当前资料后再操作"),
    ("uk_customer_accounts_customer_no", "客户编号已存在，请核对当前资料后再操作"),
    ("uk_procurement_confirmation_lines_confirmation_line", "该采购确认已有相同明细行序号，请刷新后重试"),
    (
        "uk_procurement_confirmation_lines_active_confirmation_line",
        "该采购确认已有相同明细行序号，请刷新后重试",
    ),
    (
        "uk_procurement_responsibility_active_selector",
        "同一匹配条件只能启用一个负责人池，请编辑现有规则添加人员",
    ),
    ("uk_work_items_open_fulfillment_object", "该履约对象已存在待办任务，请刷新后重试"),
    ("uk_work_items_open_customer_acceptance_object", "该销售单已存在待办客户验收任务，请刷新后重试"),
    ("uk_product_publication_revisions_publication_revision", "该发布版本序号已被占用，请刷新后重试"),
];

const HISTORICAL_INDEXES: [(&str, &str); 3] =
    [ORIGINAL_INDEXES[11], ORIGINAL_INDEXES[12], ORIGINAL_INDEXES[16]];

#[tokio::test]
async fn duplicate_indexes_keep_seventeen_messages_and_exact_name_fallbacks() {
    let mut cases: Vec<(Option<String>, &str)> =
        ORIGINAL_INDEXES.iter().map(|(index, message)| (Some((*index).to_string()), *message)).collect();
    cases.push((None, DUPLICATE_MESSAGE));
    cases.push((Some("uk_unregistered_business_key".to_string()), DUPLICATE_MESSAGE));
    for (index, _) in HISTORICAL_INDEXES {
        cases.push((Some(format!("prefix_{index}")), DUPLICATE_MESSAGE));
        cases.push((Some(format!("{index}_suffix")), DUPLICATE_MESSAGE));
    }
    assert_eq!(cases.len(), 25);
    for (index, message) in cases {
        let index = index.as_deref();
        for (boundary, error) in [
            ("direct_persistence", Error::from(duplicate(index))),
            ("process_from_persistence", Error::from(wiring_errors::Error::from(duplicate(index)))),
            ("read_model_from_persistence", Error::from(erp_read_models::Error::from(duplicate(index)))),
        ] {
            assert_response(&format!("{boundary}:{index:?}"), error, Expected::conflict(message)).await;
        }
    }
}

macro_rules! domain_historical_wrapper {
    ($provider:ident, $index:expr) => {
        (stringify!($provider), Error::from($provider::Error::RepositoryError(duplicate(Some($index)))))
    };
}

#[tokio::test]
async fn historical_repository_wrappers_are_special_only_at_application_boundaries() {
    for (index, message) in HISTORICAL_INDEXES {
        for (boundary, error) in [
            ("process", Error::from(wiring_errors::Error::RepositoryError(duplicate(Some(index))))),
            ("read_model", Error::from(erp_read_models::Error::RepositoryError(duplicate(Some(index))))),
        ] {
            assert_response(&format!("{boundary}:{index}"), error, Expected::conflict(message)).await;
        }
        let domain_wrappers = [
            domain_historical_wrapper!(erp_identity, index),
            domain_historical_wrapper!(erp_audit, index),
            domain_historical_wrapper!(erp_workflow, index),
            domain_historical_wrapper!(erp_support, index),
            domain_historical_wrapper!(erp_party, index),
            domain_historical_wrapper!(erp_customer, index),
            domain_historical_wrapper!(erp_supplier, index),
            domain_historical_wrapper!(erp_catalog, index),
            domain_historical_wrapper!(erp_warehouse, index),
            domain_historical_wrapper!(erp_contract, index),
            domain_historical_wrapper!(erp_inventory, index),
            domain_historical_wrapper!(erp_finance, index),
            domain_historical_wrapper!(erp_sales, index),
            domain_historical_wrapper!(erp_procurement, index),
            domain_historical_wrapper!(erp_fulfillment, index),
            domain_historical_wrapper!(erp_returns, index),
            domain_historical_wrapper!(erp_integration, index),
            domain_historical_wrapper!(erp_supply, index),
            domain_historical_wrapper!(erp_import, index),
        ];
        for (boundary, error) in domain_wrappers {
            assert_response(&format!("{boundary}::RepositoryError({index})"), error, Expected::internal())
                .await;
        }
    }
}

macro_rules! ordinary_repository_wrappers {
    ($provider:ident) => {{
        use $provider::Error as Source;
        [
            ("database", Error::from(Source::RepositoryError(database_error()))),
            (
                "optimistic",
                Error::from(Source::RepositoryError(persistence_core::Error::OptimisticLockingError)),
            ),
            ("unknown_commit", Error::from(Source::RepositoryError(unknown()))),
            ("transient", Error::from(Source::RepositoryError(transient()))),
            (
                "known_active_duplicate",
                Error::from(Source::RepositoryError(duplicate(Some("uk_parties_party_no")))),
            ),
            (
                "unknown_duplicate",
                Error::from(Source::RepositoryError(duplicate(Some("uk_unregistered_business_key")))),
            ),
            ("unnamed_duplicate", Error::from(Source::RepositoryError(duplicate(None)))),
        ]
    }};
}

#[tokio::test]
async fn other_application_repository_wrappers_remain_internal() {
    for (boundary, cases) in [
        ("process", ordinary_repository_wrappers!(wiring_errors)),
        ("read_model", ordinary_repository_wrappers!(erp_read_models)),
    ] {
        for (kind, error) in cases {
            assert_response(&format!("{boundary}::RepositoryError({kind})"), error, Expected::internal())
                .await;
        }
    }
    for (historical, _) in HISTORICAL_INDEXES {
        for similar in [format!("prefix_{historical}"), format!("{historical}_suffix")] {
            for (boundary, error) in [
                ("process", Error::from(wiring_errors::Error::RepositoryError(duplicate(Some(&similar))))),
                (
                    "read_model",
                    Error::from(erp_read_models::Error::RepositoryError(duplicate(Some(&similar)))),
                ),
            ] {
                assert_response(
                    &format!("{boundary}::RepositoryError({similar})"),
                    error,
                    Expected::internal(),
                )
                .await;
            }
        }
    }
}

#[tokio::test]
async fn direct_persistence_non_duplicate_errors_keep_http_contract() {
    for (label, error, expected) in [
        (
            "optimistic",
            Error::from(persistence_core::Error::OptimisticLockingError),
            Expected::conflict("当前资料已有更新版本，请刷新核对后再试"),
        ),
        ("transient", Error::from(transient()), Expected::conflict(CONCURRENT_MESSAGE)),
        ("unknown", Error::from(unknown()), Expected::new(500, "OUTCOME_UNKNOWN", UNKNOWN_MESSAGE, false)),
        ("database", Error::from(database_error()), Expected::internal()),
    ] {
        assert_response(label, error, expected).await;
    }
}

fn validation_errors() -> validator::ValidationErrors {
    let mut errors = validator::ValidationErrors::new();
    let mut safe = validator::ValidationError::new("required");
    safe.message = Some("名称不能为空，请填写后重试".into());
    errors.add("name", safe);
    let mut unsafe_message = validator::ValidationError::new("length");
    unsafe_message.message = Some("Mongo password leaked".into());
    errors.add("secret", unsafe_message);
    errors
}

#[tokio::test]
async fn validator_fields_survive_domain_and_application_boundaries() {
    let sources = [
        ("direct", Error::from(validation_errors())),
        ("customer", Error::from(erp_customer::Error::from(validation_errors()))),
        ("process", Error::from(wiring_errors::Error::from(erp_customer::Error::from(validation_errors())))),
        (
            "read_model",
            Error::from(erp_read_models::Error::from(erp_sales::Error::from(validation_errors()))),
        ),
    ];
    for (label, error) in sources {
        let mut expected = Expected::new(400, "INVALID_REQUEST", "请修改标记的字段后重新提交", false);
        expected.field_errors =
            Some(json!({"name":"名称不能为空，请填写后重试","secret":"该字段填写不符合要求"}));
        assert_response(label, error, expected).await;
    }
}

#[tokio::test]
async fn ordinary_file_formats_and_specific_approval_reason_are_preserved() {
    for message in ["请上传 .xlsx 产品报价表", "银行回单仅支持 JPG、PNG 或 WebP 图片"] {
        let expected = if message.starts_with("请") {
            message.to_string()
        } else {
            format!("{message}，请修改后重试")
        };
        assert_response(
            "file_format",
            Error::BadRequest(message.into()),
            Expected::new(400, "INVALID_REQUEST", &expected, false),
        )
        .await;
    }
    assert_response(
        "approval_setup",
        Error::Coded(ErrorCode::ApprovalProcessNotConfigured),
        Expected::new(
            409,
            "APPROVAL_PROCESS_NOT_CONFIGURED",
            "该单据类型尚未配置可用的审批流程，请联系管理员发布流程后重试",
            false,
        ),
    )
    .await;
}

#[tokio::test]
async fn rate_limit_variants_keep_body_status_and_retry_after() {
    use crate::http::rate_limit::Error as RateError;
    for (label, source, status, message, retry_after) in [
        (
            "key",
            RateError::KeyExceeded { retry_after_secs: 12 },
            429,
            "操作过于频繁，请稍等片刻再试",
            Some("12"),
        ),
        (
            "global",
            RateError::GlobalExceeded { retry_after_secs: 29 },
            429,
            "操作过于频繁，请稍等片刻再试",
            Some("29"),
        ),
        ("concurrency", RateError::ConcurrencyExceeded, 429, "操作过于频繁，请稍等片刻再试", Some("1")),
        ("unavailable", RateError::Unavailable, 500, INTERNAL_MESSAGE, None),
    ] {
        let mut expected = Expected::new(status, "RATE_LIMITED", message, true);
        expected.retry_after = retry_after;
        assert_response(label, Error::from(source), expected).await;
    }
}
