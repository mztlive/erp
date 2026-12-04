//! OpenAI Responses API 到合同全文提取 Port 的适配。
mod diagnostics;
mod output;
mod rejection;
#[cfg(test)]
mod tests;
mod transport;

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use diagnostics::Diagnostics;
use erp_contract::entity::recognition::{ContractExtraction, ImportFailure, OcrDocument};
use erp_contract::ports::recognition::ContractExtractor;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use reqwest::{Method, Request, Url};
use serde_json::{Value, json};
use tokio::time::timeout;

use crate::errors::openai::{
    ai_invalid_output as invalid_output, ai_timeout as timeout_error, ai_unavailable as unavailable,
};
use transport::{BoundedHttp, Failure, RequestError, ResponsesTransport};

type Result<T> = std::result::Result<T, ImportFailure>;
const PROMPT_VERSION: &str = "contract-v4";
const INSTRUCTIONS: &str = concat!(
    "You are an AI assistant whose purpose is to extract structured data from the provided text.\n",
    "You will have access to a `submit` function that defines the structure of the data to extract from the provided text.\n",
    "Use the `submit` function to submit the structured data.\n",
    "Be sure to fill out every field and ALWAYS CALL THE `submit` function, even with default values!!!.\n",
    "\n=============== ADDITIONAL INSTRUCTIONS ===============\n",
    include_str!("prompt.txt"),
);
static SUBMIT_SCHEMA: LazyLock<Value> = LazyLock::new(|| schemars::schema_for!(output::Output).to_value());

/// 每个任务冻结配置；仅允许 submit 输出，无业务工具及主数据访问权限，不自动重试。
pub struct OpenAiContractExtractor {
    provider_id: String,
    base_url: String,
    api_key: String,
    model: String,
    timeout: Duration,
    max_output_tokens: u64,
}

impl OpenAiContractExtractor {
    /// 应用装配合同字段提取器时传入 SafeConfig 已校验的兼容服务地址、凭据、模型、超时和输出 token 上限。
    /// 非敏感的 `provider_id` 随提取证据保留；这里不创建客户端或发请求，相关失败由识别任务报告。
    pub fn new(
        provider_id: String,
        base_url: String,
        api_key: String,
        model: String,
        timeout_seconds: u64,
        max_output_tokens: u64,
    ) -> Self {
        Self {
            provider_id,
            base_url,
            api_key,
            model,
            timeout: Duration::from_secs(timeout_seconds),
            max_output_tokens,
        }
    }

    fn request(&self, document: &OcrDocument) -> Result<Request> {
        let count = u32::try_from(document.pages.len()).map_err(|_| invalid_output())?;
        document.validate(count)?;
        let prompt = serde_json::to_string(&document.pages).map_err(|_| invalid_output())?;
        let url = Url::parse(&format!("{}/responses", self.base_url.trim_end_matches('/')))
            .map_err(|_| unavailable())?;
        let mut authorization =
            HeaderValue::from_str(&format!("Bearer {}", self.api_key)).map_err(|_| unavailable())?;
        authorization.set_sensitive(true);
        let mut request = Request::new(Method::POST, url);
        request.headers_mut().insert(AUTHORIZATION, authorization);
        request.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        let body = json!({
            "model": self.model,
            "instructions": INSTRUCTIONS,
            "input": [{"type": "message", "role": "user", "content": [{"type": "input_text", "text": prompt}]}],
            "tools": [{
                "type": "function",
                "name": "submit",
                "description": "Submit the structured data you extracted from the provided text.",
                "parameters": &*SUBMIT_SCHEMA,
                "strict": true,
            }],
            "tool_choice": "required",
            "max_output_tokens": self.max_output_tokens,
            "store": false,
            "parallel_tool_calls": false,
        });
        *request.body_mut() = Some(serde_json::to_vec(&body).map_err(|_| invalid_output())?.into());
        Ok(request)
    }

    #[tracing::instrument(name = "contract_ai", skip_all, fields(
        provider_id = %self.provider_id, page_count = document.pages.len(),
        model = %self.model, base_url = %self.base_url,
        protocol = "responses", extraction_method = "responses_tool", output_tool = "submit",
        prompt_version = PROMPT_VERSION,
        timeout_seconds = self.timeout.as_secs(), max_output_tokens = self.max_output_tokens
    ))]
    async fn extract_with(
        &self,
        document: &OcrDocument,
        http: impl ResponsesTransport,
        diagnostics: Diagnostics,
    ) -> Result<ContractExtraction> {
        let request = self.request(document)?;
        let start = Instant::now();
        tracing::info!(event = "contract_ai_started", "开始提取合同字段");
        let (result, timeout_source) = match timeout(self.timeout, http.send(request, &diagnostics)).await {
            Err(_) => {
                let (error, source) = deadline_failure(&diagnostics);
                (Err(error), source)
            },
            Ok(Err(error)) => {
                let (error, source) = match error {
                    RequestError::Rejected(status) => status_failure(status),
                    RequestError::Transport(failure) => transport_failure(failure),
                };
                (Err(error), source)
            },
            Ok(Ok(body)) => {
                let result = self.decode(&body, &diagnostics).map_err(|error| {
                    diagnostics.output_error(&error);
                    invalid_output()
                });
                (result, None)
            },
        };

        diagnostics.finish(start, &result, timeout_source);
        result
    }

    fn decode(
        &self,
        body: &[u8],
        diagnostics: &Diagnostics,
    ) -> std::result::Result<ContractExtraction, output::DecodeError> {
        let response: Value = serde_json::from_slice(body).map_err(output::DecodeError::Deserialize)?;
        let finish_reason = output::finish_reason(&response);
        let result = output::decode(&response, finish_reason.as_deref(), &self.model, &self.provider_id);
        diagnostics.output(response, finish_reason);
        result
    }
}

#[async_trait]
impl ContractExtractor for OpenAiContractExtractor {
    async fn extract(&self, document: &OcrDocument) -> Result<ContractExtraction> {
        let http = BoundedHttp::new(self.timeout).map_err(|_| unavailable())?;
        self.extract_with(document, http, Diagnostics::default()).await
    }
}

fn status_failure(status: u16) -> (ImportFailure, Option<&'static str>) {
    let error = match status {
        401 | 403 => crate::errors::openai::ai_unauthorized(),
        429 => crate::errors::openai::ai_throttled(),
        408 | 504 => return (timeout_error(), Some("upstream_http")),
        500..=599 => unavailable(),
        _ => crate::errors::openai::ai_rejected(),
    };
    (error, None)
}

fn deadline_failure(diagnostics: &Diagnostics) -> (ImportFailure, Option<&'static str>) {
    // 已知 HTTP 拒绝优先；诊断正文未读完不能把 400/401 等改报成 AI_TIMEOUT。
    if let Some(status) = diagnostics.status().filter(|status| !(200..300).contains(status)) {
        return status_failure(status);
    }
    (timeout_error(), Some("application_deadline"))
}

fn transport_failure(failure: Failure) -> (ImportFailure, Option<&'static str>) {
    match failure {
        Failure::Timeout(source) => (timeout_error(), Some(source.as_str())),
        Failure::ResponseSize => (invalid_output(), None),
        Failure::Unavailable => (unavailable(), None),
    }
}
