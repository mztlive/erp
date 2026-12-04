use erp_contract::entity::recognition::{ContractField, ImportFailure};
use serde_json::Value;

pub(crate) fn ai_invalid_output() -> ImportFailure {
    ImportFailure::new(
        "AI_INVALID_OUTPUT",
        "未能识别完整的合同要素，请确认文件清晰后重新识别；如仍失败，请联系管理员",
    )
}

pub(crate) fn ai_unavailable() -> ImportFailure {
    ImportFailure::new("AI_UNAVAILABLE", "字段提取服务暂不可用，请稍后重试")
}

pub(crate) fn ai_timeout() -> ImportFailure {
    ImportFailure::new("AI_TIMEOUT", "合同字段提取超时，请稍后重试")
}

pub(crate) fn ai_unauthorized() -> ImportFailure {
    ImportFailure::new("AI_UNAUTHORIZED", "字段提取服务凭据无效或未授权，请联系管理员")
}

pub(crate) fn ai_throttled() -> ImportFailure {
    ImportFailure::new("AI_THROTTLED", "当前等待识别的合同较多，请稍后重新识别")
}

pub(crate) fn ai_rejected() -> ImportFailure {
    ImportFailure::new("AI_REJECTED", "合同要素识别服务未接受本次处理，请联系管理员核对识别服务")
}

pub(crate) fn response_envelope() -> DecodeError {
    DecodeError::Shape("invalid Responses API envelope")
}

pub(crate) fn output_array() -> DecodeError {
    DecodeError::Shape("output must be an array")
}

pub(crate) fn submit_arguments_string() -> DecodeError {
    DecodeError::Shape("submit arguments must be a string")
}

pub(crate) fn output_missing_submit_call() -> DecodeError {
    DecodeError::Shape("output is missing a submit call")
}

pub(crate) const VALUE_EMPTY: &str = "value is empty";

pub(crate) const PAGE_WITHIN: &str = "page must be within 1..=200";

#[derive(Debug, thiserror::Error)]
pub(crate) enum DecodeError {
    #[error("finish_reason: expected ToolCalls, received {0:?}")]
    FinishReason(Option<String>),
    #[error("response_state: status={status}, error={error}, incomplete_details={incomplete}")]
    ResponseState { status: Box<Value>, error: Box<Value>, incomplete: Box<Value> },
    #[error("response_shape: {0}")]
    Shape(&'static str),
    #[error("output_item: index={index}, type={kind}, status={status}")]
    OutputItem { index: usize, kind: Box<Value>, status: Box<Value> },
    #[error("DeserializationError: {0}")]
    Deserialize(serde_json::Error),
    #[error("json_encode: {0}")]
    Json(#[from] serde_json::Error),
    #[error("reported_model: invalid model {0:?}")]
    Model(String),
    #[error("output_limit: {path}={actual}, maximum={maximum}")]
    Limit { path: &'static str, actual: usize, maximum: usize },
    #[error("invalid_field: field={field:?}, reason={reason}")]
    Field { field: ContractField, reason: &'static str },
    #[error("duplicate_field: {0:?}")]
    Duplicate(ContractField),
}

#[derive(Debug, Clone, Copy, thiserror::Error)]
pub(crate) enum Failure {
    #[error("AI request timed out")]
    Timeout(TimeoutSource),
    #[error("AI transport unavailable")]
    Unavailable,
    #[error("AI response too large")]
    ResponseSize,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum TimeoutSource {
    Connect,
    ResponseHeaders,
    ResponseBody,
}

impl TimeoutSource {
    // 把底层 HTTP 超时阶段映射到任务日志的稳定字段值：connect、response_headers 或 response_body。
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Connect => "connect",
            Self::ResponseHeaders => "response_headers",
            Self::ResponseBody => "response_body",
        }
    }
}
