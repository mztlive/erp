mod attachments;
pub use attachments::UploadError;
mod imports;
pub mod request_rejection;
pub mod requests;

use std::collections::BTreeMap;

use application_core::ValidationIssues;
use axum::Json;
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, StatusCode};
use axum::response::IntoResponse;
use erp_identity::Permission;
use erp_query_error::{Error as BusinessError, WorkflowErrorCode};

use super::response::ApiResponse;

mod diagnostics;

const TECHNICAL_MESSAGE_TERMS: &[&str] = &[
    "multipart",
    "json",
    "http",
    "url",
    "token",
    "mongo",
    "sql",
    "database",
    "password",
    "secret",
    "validation error",
    "数据库",
    "水位",
    "乐观锁",
];

pub const INTERNAL_FAILURE_MESSAGE: &str = "系统暂时无法完成操作，请稍后重试；如仍失败，请联系支持人员";
pub const AUTHENTICATION_EXPIRED_MESSAGE: &str = "登录状态已失效，请重新登录";
pub const PERMISSION_DENIED_MESSAGE: &str = "当前账号没有执行此操作的权限，请联系管理员或有权限的同事";

pub fn missing_permission_message(permission: &Permission) -> String {
    format!("缺少功能权限：{permission}，请联系管理员授权后重试")
}

const CONCURRENT_OPERATION_MESSAGE: &str = "相关资料正在被其他操作更新，请刷新并核对后再试";

const USER_ACTION_MARKERS: &[&str] = &["请", "可以", "可在", "重新", "刷新", "稍后", "联系", "返回"];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("系统处理异常: {0}")]
    Internal(String),

    #[error("填写内容不符合要求: {0}")]
    BadRequest(String),

    #[error("未找到相关资料: {0}")]
    NotFound(String),

    #[error("资料状态冲突: {0}")]
    Conflict(String),

    #[error("暂不满足业务条件: {0}")]
    Unprocessable(String),

    #[error("权限不足: {0}")]
    Forbidden(String),

    #[error("登录认证失效: {0}")]
    Unauthorized(String),

    #[error("操作结果暂无法确认，请查询当前状态后再决定是否重试")]
    OutcomeUnknown(#[source] persistence_core::Error),

    /// 操作确定已提交；内部读取诊断不得进入公开响应。
    #[error("操作已提交，但当前无法读取结果，请稍后查询处理状态")]
    CommittedResultUnavailable(String),

    #[error(transparent)]
    RateLimited(#[from] crate::http::rate_limit::Error),

    #[error(transparent)]
    Logic(erp_core::Error),

    #[error(transparent)]
    Validation(validator::ValidationErrors),

    #[error(transparent)]
    InvalidInput(ValidationIssues),

    #[error("{0}")]
    Coded(WorkflowErrorCode),
}

impl<E: Into<BusinessError>> From<E> for Error {
    fn from(error: E) -> Self {
        let error = error.into();
        match error {
            BusinessError::ValidationError(message) => Self::BadRequest(message),
            BusinessError::InvalidInput(issues) => Self::InvalidInput(issues),
            BusinessError::NotFound(message) => Self::NotFound(message),
            BusinessError::ConflictError(message) => Self::Conflict(message),
            BusinessError::ReceiptDuplicate(_) => {
                Self::Conflict(erp_query_error::duplicate::conflict_message(None).to_owned())
            },
            BusinessError::TransientTransaction(_) => Self::Conflict(CONCURRENT_OPERATION_MESSAGE.into()),
            BusinessError::BusinessLogicError(message) => Self::Unprocessable(message),
            BusinessError::Forbidden(message) => Self::Forbidden(message),
            BusinessError::Unauthenticated(message) => Self::Unauthorized(message),
            BusinessError::Logic(error) => Self::Logic(error),
            BusinessError::Internal(message) => Self::Internal(message),
            BusinessError::OutcomeUnknown(error) => Self::OutcomeUnknown(error),
            BusinessError::CommittedResultUnavailable(detail) => Self::CommittedResultUnavailable(detail),
            BusinessError::Coded(code) => Self::Coded(code),
            BusinessError::Rbac(_) | BusinessError::RepositoryError(_) => Self::Internal(error.to_string()),
        }
    }
}

impl IntoResponse for Error {
    // 转换为 HTTP 响应。
    fn into_response(self) -> axum::response::Response {
        let retry_after_secs = match &self {
            Error::RateLimited(error) => error.retry_after_secs(),
            _ => None,
        };
        let http_status = self.http_status();
        let message = self.user_message();
        let code = self.error_code().to_string();
        let field_errors = self.field_errors();
        let retryable = self.retryable();
        let diagnostic = diagnostics::Diagnostic::from_error(&self);
        tracing::warn!(
            target: "http_error", code = %code, status = http_status.as_u16(),
            error_kind = diagnostic.kind, cause_category = diagnostic.category,
            cause_fingerprint = %diagnostic.fingerprint,
            public_message = %message, fields = ?field_errors.as_ref().map(|fields| fields.keys().collect::<Vec<_>>()),
            "Request rejected"
        );

        let body = ApiResponse::<()> {
            status: http_status.as_u16(),
            message,
            code: Some(code),
            required_permission: self.required_permission(),
            field_errors,
            retryable: Some(retryable),
            data: None,
            success: false,
        };

        let mut response = (http_status, Json(body)).into_response();
        if http_status == StatusCode::TOO_MANY_REQUESTS
            && let Some(retry_after_secs) = retry_after_secs
            && let Ok(value) = HeaderValue::try_from(retry_after_secs.to_string())
        {
            response.headers_mut().insert(RETRY_AFTER, value);
        }
        response
    }
}

impl Error {
    // 形成拒绝响应时，只交付授权层明确报告的单项权限；不由对象不可见或范围不足反推出功能权限。
    fn required_permission(&self) -> Option<String> {
        let Self::Forbidden(message) = self else {
            return None;
        };
        let key = message.strip_prefix("当前账号缺少 ")?.strip_suffix(" 权限")?;
        Permission::parse(key).ok().map(|permission| permission.to_string())
    }

    // 返回稳定的 HTTP 状态码。
    // 返回与错误分类对应的协议状态码。
    pub fn http_status(&self) -> StatusCode {
        match self {
            Error::Internal(_) | Error::OutcomeUnknown(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Error::CommittedResultUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            Error::BadRequest(_) | Error::Validation(_) | Error::InvalidInput(_) => StatusCode::BAD_REQUEST,
            Error::NotFound(_) => StatusCode::NOT_FOUND,
            Error::Conflict(_) => StatusCode::CONFLICT,
            Error::Unprocessable(_) | Error::Logic(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Error::Forbidden(_) => StatusCode::FORBIDDEN,
            Error::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Error::RateLimited(error) if error.retry_after_secs().is_some() => StatusCode::TOO_MANY_REQUESTS,
            Error::RateLimited(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Error::Coded(code) => match code.class() {
                application_core::ErrorClass::Internal => StatusCode::INTERNAL_SERVER_ERROR,
                application_core::ErrorClass::Conflict => StatusCode::CONFLICT,
                application_core::ErrorClass::BusinessRule => StatusCode::UNPROCESSABLE_ENTITY,
                application_core::ErrorClass::Forbidden => StatusCode::FORBIDDEN,
            },
        }
    }

    // 为响应信封选取客户端可稳定分支的错误码；可变的用户提示不参与错误分类。
    pub fn error_code(&self) -> &'static str {
        match self {
            Error::Internal(_) => "INTERNAL_ERROR",
            Error::BadRequest(_) | Error::Validation(_) | Error::InvalidInput(_) => "INVALID_REQUEST",
            Error::NotFound(_) => "NOT_FOUND",
            Error::Conflict(message) if data_scope_changed_user_message(message).is_some() => {
                "DATA_SCOPE_CHANGED"
            },
            Error::Conflict(_) => "CONFLICT",
            Error::Unprocessable(_) | Error::Logic(_) => "BUSINESS_RULE_BLOCKED",
            Error::Forbidden(_) => "PERMISSION_DENIED",
            Error::Unauthorized(_) => "UNAUTHENTICATED",
            Error::OutcomeUnknown(_) => "OUTCOME_UNKNOWN",
            Error::CommittedResultUnavailable(_) => "COMMITTED_RESULT_UNAVAILABLE",
            Error::RateLimited(_) => "RATE_LIMITED",
            Error::Coded(code) => code.as_str(),
        }
    }

    // 返回可直接展示给业务用户的错误说明。
    //
    // 内部错误和包含实现术语的消息必须在 HTTP 边界替换为安全说明；
    // 已经是业务语言的消息保留原原因，并在缺少恢复指引时补充下一步。
    // 返回不包含底层实现细节的中文错误说明。
    pub fn user_message(&self) -> String {
        match self {
            Error::Internal(_) => INTERNAL_FAILURE_MESSAGE.to_string(),
            Error::OutcomeUnknown(_) => {
                "操作结果暂无法确认，请先查询当前状态，确认未处理后再决定是否重试".to_string()
            },
            Error::CommittedResultUnavailable(_) => {
                "操作已提交，但当前无法读取结果，请稍后查询处理状态".to_string()
            },
            Error::BadRequest(message) => {
                user_message_or(message, "提交内容不符合要求，请检查后重试", "请修改后重试")
            },
            Error::Validation(_) | Error::InvalidInput(_) => "请修改标记的字段后重新提交".to_string(),
            Error::NotFound(message) => {
                user_message_or(message, "没有找到所需资料，请刷新后重新选择", "请刷新后重新选择")
            },
            Error::Conflict(message) => user_message_or(
                data_scope_changed_user_message(message).unwrap_or(message),
                "当前资料状态不允许继续操作，请刷新后核对",
                "请核对当前资料后再操作",
            ),
            Error::Unprocessable(message) => user_message_or(
                message,
                "当前业务条件不允许继续操作，请核对相关资料后重试",
                "请核对相关业务条件后再操作",
            ),
            Error::Logic(erp_core::Error::InvalidStateTransition { .. }) => {
                "当前状态无法执行此操作，请刷新详情并确认下一步操作".to_string()
            },
            Error::Logic(erp_core::Error::Validation { message, .. }) => {
                user_message_or(message, "填写内容有误，请核对后重试", "请修改后重试")
            },
            Error::Logic(error) => user_message_or(
                &error.to_string(),
                "当前业务条件不允许继续操作，请核对相关资料后重试",
                "请核对相关业务条件后再操作",
            ),
            Error::Forbidden(_) if self.required_permission().is_some() => {
                "当前账号没有这项操作权限，请联系管理员开通".to_string()
            },
            Error::Forbidden(message) => {
                user_message_or(message, PERMISSION_DENIED_MESSAGE, "请联系管理员或有权限的同事")
            },
            Error::Unauthorized(_) => AUTHENTICATION_EXPIRED_MESSAGE.to_string(),
            Error::RateLimited(error) if error.retry_after_secs().is_some() => {
                "操作过于频繁，请稍等片刻再试".to_string()
            },
            Error::RateLimited(_) => INTERNAL_FAILURE_MESSAGE.to_string(),
            Error::Coded(code) => approval_message(*code).to_string(),
        }
    }

    // 返回字段级校验说明。
    // 字段校验错误返回完整字段路径与公开提示；
    // 其它错误返回 `None`。
    pub fn field_errors(&self) -> Option<BTreeMap<String, String>> {
        let issues = match self {
            Self::InvalidInput(issues) => issues.clone(),
            Self::Validation(errors) => ValidationIssues::from(errors.clone()),
            _ => return None,
        };
        let fields = issues
            .fields()
            .iter()
            .map(|(path, message)| {
                let safe = if user_message_is_safe(message) {
                    message.as_str()
                } else {
                    "该字段填写不符合要求"
                };
                (path.clone(), safe.to_string())
            })
            .collect::<BTreeMap<_, _>>();
        (!fields.is_empty()).then_some(fields)
    }

    // 返回前端能否安全提供原操作重试入口。
    // 仅网络外的临时系统失败和限流允许直接重试；业务冲突、结果未知
    // 与已提交但结果不可读必须先核对当前状态。
    pub fn retryable(&self) -> bool {
        matches!(self, Error::Internal(_) | Error::RateLimited(_))
            || matches!(self, Error::Coded(code) if code.retryable())
    }
}

// 从冲突文案中取出范围变化的用户说明。
// `message` 为领域冲突原因，可能以内部稳定码开头。
// 命中 `DATA_SCOPE_CHANGED` 时返回去掉内部码的中文说明。
//
// HTTP `code` 必须输出稳定码；用户文案不得再携带会被消毒的内部码。
fn data_scope_changed_user_message(message: &str) -> Option<&str> {
    const CODE: &str = "DATA_SCOPE_CHANGED";
    let message = message.trim();
    if message == CODE {
        return Some("数据范围已变化，请从第一页刷新");
    }
    message
        .strip_prefix("DATA_SCOPE_CHANGED：")
        .or_else(|| message.strip_prefix("DATA_SCOPE_CHANGED:"))
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

// 向客户端公开业务失败前筛选原因，保留安全且能指导下一步的说明，否则使用预设提示。
fn user_message_or(message: &str, fallback: &str, next_step: &str) -> String {
    if !user_message_is_safe(message) {
        return fallback.to_string();
    }
    let message = message.trim().trim_end_matches(['。', '；', '，']);
    if USER_ACTION_MARKERS.iter().any(|marker| message.contains(marker)) {
        return message.to_string();
    }
    format!("{message}，{next_step}")
}

// 校验一条错误原因能否用于用户界面，避免把内部信息直接放进 HTTP 响应。
fn user_message_is_safe(message: &str) -> bool {
    let message = message.trim();
    if message.is_empty() || !message.chars().any(|character| ('\u{3400}'..='\u{9fff}').contains(&character))
    {
        return false;
    }
    let normalized = message.to_ascii_lowercase();
    if TECHNICAL_MESSAGE_TERMS.iter().any(|term| normalized.contains(&term.to_ascii_lowercase())) {
        return false;
    }
    !message
        .split(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .any(is_internal_code_token)
}

// 检查候选提示里的 ASCII 词是否像内部稳定码或枚举，用于拦截不适合展示的错误原因。
fn is_internal_code_token(token: &str) -> bool {
    if matches!(
        token,
        "SKU"
            | "SPU"
            | "API"
            | "ERP"
            | "PDF"
            | "CSV"
            | "JPG"
            | "JPEG"
            | "PNG"
            | "WEBP"
            | "GIF"
            | "BMP"
            | "SVG"
            | "XLS"
            | "XLSX"
            | "DOC"
            | "DOCX"
            | "ZIP"
    ) || token.len() < 2
    {
        return false;
    }
    token.chars().any(|character| character.is_ascii_uppercase())
        && token
            .chars()
            .all(|character| character.is_ascii_uppercase() || character.is_ascii_digit() || character == '_')
}

pub mod approval;
use approval::approval_message;

pub type Result<T> = std::result::Result<ApiResponse<T>, Error>;

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use axum::http::StatusCode;
    use axum::http::header::RETRY_AFTER;
    use axum::response::IntoResponse;
    use serde_json::Value;

    use super::{BusinessError, CONCURRENT_OPERATION_MESSAGE, Error};

    #[test]
    fn nested_permission_diagnostic_requires_explicit_valid_permission() {
        let missing = Error::Forbidden("当前账号缺少 purchase_order:submit 权限".into());
        assert_eq!(missing.required_permission().as_deref(), Some("purchase_order:submit"));
        for message in
            ["单据不在当前数据范围内", "所需操作权限未由同一有效角色授予", "当前账号缺少 invalid 权限"]
        {
            assert!(Error::Forbidden(message.into()).required_permission().is_none());
        }
    }

    #[test]
    fn maps_service_error_with_semantics() {
        let not_found: Error = BusinessError::NotFound("x".into()).into();
        let conflict: Error = BusinessError::ConflictError("x".into()).into();
        let validation: Error = BusinessError::ValidationError("x".into()).into();
        let business: Error = BusinessError::BusinessLogicError("x".into()).into();
        let forbidden: Error = BusinessError::Forbidden("x".into()).into();
        let unauthorized: Error = BusinessError::Unauthenticated("x".into()).into();
        let logic: Error = BusinessError::Logic(erp_core::Error::from("x")).into();
        let outcome_unknown: Error = BusinessError::from(persistence_core::Error::CommitOutcomeUnknown(
            mongodb::error::Error::custom("unknown"),
        ))
        .into();
        let receipt_duplicate: Error = BusinessError::ReceiptDuplicate(
            persistence_core::Error::DuplicateKey(mongodb::error::Error::custom("duplicate receipt source")),
        )
        .into();
        let transient: Error = BusinessError::from(persistence_core::Error::TransientTransactionConflict(
            mongodb::error::Error::custom("transient source"),
        ))
        .into();

        assert!(matches!(not_found, Error::NotFound(_)));
        assert!(matches!(conflict, Error::Conflict(_)));
        assert!(matches!(validation, Error::BadRequest(_)));
        assert!(matches!(business, Error::Unprocessable(_)));
        assert!(matches!(forbidden, Error::Forbidden(_)));
        assert!(matches!(unauthorized, Error::Unauthorized(_)));
        assert!(matches!(logic, Error::Logic(_)));
        assert!(matches!(outcome_unknown, Error::OutcomeUnknown(_)));
        assert!(
            matches!(receipt_duplicate, Error::Conflict(message) if message == "数据已存在，请勿重复提交")
        );
        assert!(matches!(transient, Error::Conflict(message) if message == CONCURRENT_OPERATION_MESSAGE));
    }

    #[test]
    fn maps_optimistic_locking_error_to_conflict() {
        let error: Error = persistence_core::Error::OptimisticLockingError.into();

        assert!(matches!(error, Error::Conflict(_)));
    }

    #[test]
    fn duplicate_key_race_maps_to_http_conflict() {
        let repository_error =
            persistence_core::Error::DuplicateKey(mongodb::error::Error::custom("duplicate key"));
        let service_error = BusinessError::from(repository_error);
        let response = Error::from(service_error).into_response();

        assert_eq!(response.status(), StatusCode::CONFLICT);
    }

    #[test]
    fn maps_http_status_code_correctly() {
        let cases = [
            (Error::BadRequest("x".into()), StatusCode::BAD_REQUEST, "INVALID_REQUEST"),
            (Error::NotFound("x".into()), StatusCode::NOT_FOUND, "NOT_FOUND"),
            (Error::Conflict("x".into()), StatusCode::CONFLICT, "CONFLICT"),
            (Error::Unprocessable("x".into()), StatusCode::UNPROCESSABLE_ENTITY, "BUSINESS_RULE_BLOCKED"),
            (Error::Forbidden("x".into()), StatusCode::FORBIDDEN, "PERMISSION_DENIED"),
            (Error::Unauthorized("x".into()), StatusCode::UNAUTHORIZED, "UNAUTHENTICATED"),
            (
                Error::RateLimited(crate::http::rate_limit::Error::ConcurrencyExceeded),
                StatusCode::TOO_MANY_REQUESTS,
                "RATE_LIMITED",
            ),
            (
                Error::Logic(erp_core::Error::from("x")),
                StatusCode::UNPROCESSABLE_ENTITY,
                "BUSINESS_RULE_BLOCKED",
            ),
            (Error::Internal("x".into()), StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR"),
            (
                Error::OutcomeUnknown(persistence_core::Error::CommitOutcomeUnknown(
                    mongodb::error::Error::custom("unknown"),
                )),
                StatusCode::INTERNAL_SERVER_ERROR,
                "OUTCOME_UNKNOWN",
            ),
        ];

        for (err, expected_status, expected_code) in cases {
            assert_eq!(err.error_code(), expected_code);
            let response = err.into_response();
            assert_eq!(response.status(), expected_status);
        }
    }

    #[tokio::test]
    async fn internal_error_does_not_expose_underlying_message() {
        let response = Error::Internal("database password leaked".into()).into_response();
        let body =
            to_bytes(response.into_body(), usize::MAX).await.expect("response body should be readable");
        let body: Value = serde_json::from_slice(&body).expect("response body should be valid JSON");

        assert_eq!(body["status"], 500);
        assert_eq!(body["errorMessage"], "系统暂时无法完成操作，请稍后重试；如仍失败，请联系支持人员");
        assert_eq!(body["retryable"], true);
        assert_eq!(body["success"], false);
        assert!(!body.to_string().contains("database password leaked"));
    }

    #[tokio::test]
    async fn unknown_commit_outcome_has_stable_non_sensitive_response() {
        let response = Error::OutcomeUnknown(persistence_core::Error::CommitOutcomeUnknown(
            mongodb::error::Error::custom("driver details"),
        ))
        .into_response();
        let body =
            to_bytes(response.into_body(), usize::MAX).await.expect("response body should be readable");
        let body: Value = serde_json::from_slice(&body).expect("response body should be valid JSON");

        assert_eq!(body["status"], 500);
        assert_eq!(body["errorMessage"], "操作结果暂无法确认，请先查询当前状态，确认未处理后再决定是否重试");
        assert_eq!(body["retryable"], false);
        assert!(!body.to_string().contains("driver details"));
    }

    #[tokio::test]
    async fn committed_result_unavailable_preserves_commit_and_hides_unreadable_content() {
        let error = Error::from(BusinessError::CommittedResultUnavailable(
            "private invoice customer total=123 account scope revoked".into(),
        ));
        let response = error.into_response();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["status"], 503);
        assert_eq!(body["code"], "COMMITTED_RESULT_UNAVAILABLE");
        assert_eq!(body["errorMessage"], "操作已提交，但当前无法读取结果，请稍后查询处理状态");
        assert_eq!(body["retryable"], false);
        assert_eq!(body["success"], false);
        assert!(body["data"].is_null());
        assert!(body["requiredPermission"].is_null());
        assert!(!body.to_string().contains("private invoice"));
        assert!(!body.to_string().contains("OUTCOME_UNKNOWN"));
    }

    #[tokio::test]
    async fn business_error_keeps_reason_and_adds_next_step() {
        let response = Error::Conflict("主体编号已存在".into()).into_response();
        let body =
            to_bytes(response.into_body(), usize::MAX).await.expect("response body should be readable");
        let body: Value = serde_json::from_slice(&body).expect("response body should be valid JSON");

        assert_eq!(body["errorMessage"], "主体编号已存在，请核对当前资料后再操作");
        assert_eq!(body["retryable"], false);
    }

    #[tokio::test]
    async fn data_scope_changed_conflict_uses_stable_http_code() {
        let sources = [
            Error::from(BusinessError::ConflictError(
                "DATA_SCOPE_CHANGED：数据范围已变化，请从第一页刷新".into(),
            )),
            Error::from(BusinessError::ConflictError("DATA_SCOPE_CHANGED：请从第一页刷新后继续查询".into())),
        ];
        for error in sources {
            assert_eq!(error.error_code(), "DATA_SCOPE_CHANGED");
            let response = error.into_response();
            assert_eq!(response.status(), StatusCode::CONFLICT);
            let body =
                to_bytes(response.into_body(), usize::MAX).await.expect("response body should be readable");
            let body: Value = serde_json::from_slice(&body).expect("response body should be valid JSON");
            assert_eq!(body["status"], 409);
            assert_eq!(body["code"], "DATA_SCOPE_CHANGED");
            let message = body["errorMessage"].as_str().unwrap();
            assert!(message.contains("请"));
            assert!(!message.contains("DATA_SCOPE_CHANGED"));
            assert_eq!(body["retryable"], false);
        }
    }

    #[tokio::test]
    async fn structured_domain_error_does_not_show_internal_fields_or_states() {
        let cases = [
            (
                erp_core::Error::validation("bank_routing_number", "联行号必须为 12 位数字"),
                "联行号必须为 12 位数字，请修改后重试",
            ),
            (
                erp_core::Error::InvalidStateTransition { from: "Draft".into(), to: "Effective".into() },
                "当前状态无法执行此操作，请刷新详情并确认下一步操作",
            ),
        ];
        for (source, message) in cases {
            let response = Error::from(source).into_response();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["errorMessage"], message);
            assert_eq!(body["code"], "BUSINESS_RULE_BLOCKED");
            assert_eq!(body["retryable"], false);
        }
    }

    #[tokio::test]
    async fn missing_permission_keeps_code_separate_from_user_message() {
        let error = Error::Forbidden("当前账号缺少 purchase_order:submit 权限".into());
        let response = error.into_response();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["errorMessage"], "当前账号没有这项操作权限，请联系管理员开通");
        assert_eq!(body["requiredPermission"], "purchase_order:submit");
        assert_eq!(body["code"], "PERMISSION_DENIED");
    }

    #[tokio::test]
    async fn technical_business_error_uses_safe_fallback() {
        let response = Error::Logic(erp_core::Error::from("同步水位不得回退")).into_response();
        let body =
            to_bytes(response.into_body(), usize::MAX).await.expect("response body should be readable");
        let body: Value = serde_json::from_slice(&body).expect("response body should be valid JSON");

        assert_eq!(body["errorMessage"], "当前业务条件不允许继续操作，请核对相关资料后重试");
        assert!(!body.to_string().contains("水位"));
    }

    #[tokio::test]
    async fn serialized_validation_details_use_safe_fallback() {
        let response = Error::BadRequest("customer_id: Validation error: required [客户不能为空]".into())
            .into_response();
        let body =
            to_bytes(response.into_body(), usize::MAX).await.expect("response body should be readable");
        let body: Value = serde_json::from_slice(&body).expect("response body should be valid JSON");

        assert_eq!(body["errorMessage"], "提交内容不符合要求，请检查后重试");
        assert!(!body.to_string().contains("customer_id"));
    }

    #[tokio::test]
    async fn business_abbreviations_remain_readable() {
        let response = Error::Unprocessable("SKU 已停用".into()).into_response();
        let body =
            to_bytes(response.into_body(), usize::MAX).await.expect("response body should be readable");
        let body: Value = serde_json::from_slice(&body).expect("response body should be valid JSON");

        assert_eq!(body["errorMessage"], "SKU 已停用，请核对相关业务条件后再操作");
    }

    #[test]
    fn rate_limit_error_sets_429_and_retry_after() {
        let response =
            Error::RateLimited(crate::http::rate_limit::Error::KeyExceeded { retry_after_secs: 12 })
                .into_response();

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(response.headers().get(RETRY_AFTER).unwrap(), "12");
    }

    #[test]
    fn unavailable_rate_limit_state_fails_as_internal_error() {
        let response = Error::RateLimited(crate::http::rate_limit::Error::Unavailable).into_response();

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(response.headers().get(RETRY_AFTER).is_none());
    }
    #[tokio::test]
    async fn extended_technical_terms_use_safe_fallback_while_ordinary_terms_stay_readable() {
        for raw in [
            "Multipart 表单无效",
            "无法解析 json 请求",
            "http 协议错误",
            "url 格式错误",
            "token 已失效",
            "乐观锁版本冲突",
        ] {
            let response = Error::BadRequest(raw.into()).into_response();
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["errorMessage"], "提交内容不符合要求，请检查后重试", "{raw}");
        }

        for business in [
            "实体商品已下架",
            "订单快照已过期，请刷新后重试",
            "外部接口未开通，请联系管理员",
            "当前事务状态不可撤回",
        ] {
            let response = Error::Unprocessable(business.into()).into_response();
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            let expected = if business.contains('请') {
                business.to_string()
            } else {
                format!("{business}，请核对相关业务条件后再操作")
            };
            assert_eq!(body["errorMessage"], expected, "{business}");
        }
    }
}

#[cfg(test)]
mod cutover_tests;
