//! 有界、无重试 HTTP 传输。
use std::future::Future;
use std::time::Duration;

use bytes::Bytes;
use reqwest::redirect::Policy;
use reqwest::{Client, Request, Response, retry};

use super::diagnostics::Diagnostics;
use super::rejection::Rejection;

pub(super) const MAX_RESPONSE: usize = 1_048_576;

pub(super) use crate::errors::openai::{Failure, TimeoutSource};

#[derive(Debug)]
pub(super) enum RequestError {
    Rejected(u16),
    Transport(Failure),
}

pub(super) trait ResponsesTransport {
    fn send(
        &self,
        request: Request,
        diagnostics: &Diagnostics,
    ) -> impl Future<Output = Result<Bytes, RequestError>> + Send;
}

pub(super) struct BoundedHttp(Client);

impl BoundedHttp {
    // 连接限时 5 秒、整次请求使用传入的时限，禁用重定向和自动重试。
    pub(super) fn new(timeout: Duration) -> Result<Self, Failure> {
        Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(timeout)
            .redirect(Policy::none())
            .retry(retry::never())
            .build()
            .map(Self)
            .map_err(|_| Failure::Unavailable)
    }
}

impl ResponsesTransport for BoundedHttp {
    async fn send(&self, request: Request, diagnostics: &Diagnostics) -> Result<Bytes, RequestError> {
        let response = self.0.execute(request).await.map_err(|error| {
            diagnostics.error(&error);
            RequestError::Transport(transport_error(&error, TimeoutSource::ResponseHeaders))
        })?;
        receive(response, diagnostics).await
    }
}

pub(super) async fn receive(response: Response, diagnostics: &Diagnostics) -> Result<Bytes, RequestError> {
    let status = response.status();
    diagnostics.response(status.as_u16(), response.headers());
    if !status.is_success() {
        // 完整读取错误文本供任务日志使用，失败分类仍由已收到的 HTTP 状态决定。
        let rejection = match response.text().await {
            Ok(body) => Rejection::parse(body),
            Err(error) => Rejection::read_failed(format!("{error:?}")),
        };
        diagnostics.rejection(rejection);
        return Err(RequestError::Rejected(status.as_u16()));
    }

    let body = read_body(response, diagnostics).await.map_err(RequestError::Transport)?;
    diagnostics.body(&body);
    Ok(body)
}

async fn read_body(mut response: Response, diagnostics: &Diagnostics) -> Result<Bytes, Failure> {
    if response.content_length().is_some_and(|length| length > MAX_RESPONSE as u64) {
        return Err(Failure::ResponseSize);
    }

    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        diagnostics.error(&error);
        transport_error(&error, TimeoutSource::ResponseBody)
    })? {
        append(&mut bytes, &chunk)?;
    }
    Ok(Bytes::from(bytes))
}

fn append(bytes: &mut Vec<u8>, chunk: &[u8]) -> Result<(), Failure> {
    if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE {
        return Err(Failure::ResponseSize);
    }
    bytes.extend_from_slice(chunk);
    Ok(())
}

fn transport_error(error: &reqwest::Error, stage: TimeoutSource) -> Failure {
    if error.is_timeout() {
        Failure::Timeout(if error.is_connect() { TimeoutSource::Connect } else { stage })
    } else {
        Failure::Unavailable
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use serde_json::json;

    use super::super::tests::{capture, event};
    use super::super::{Result as ExtractResult, invalid_output, status_failure};
    use super::*;
    #[test]
    fn rejects_chunked_overflow_before_appending() {
        let mut bytes = vec![0; MAX_RESPONSE - 1];
        append(&mut bytes, &[1]).unwrap();
        assert!(append(&mut bytes, &[2]).is_err());
        assert_eq!(bytes.len(), MAX_RESPONSE);
        assert_eq!(bytes[MAX_RESPONSE - 1], 1);
    }

    #[tokio::test]
    async fn http_400_logs_complete_body_beyond_success_response_limit() {
        let message = format!("json_schema is not supported: {}", "错误详情".repeat(MAX_RESPONSE / 6));
        let body = json!({"error": {"type": "vendor.custom", "code": 400,
            "param": "response_format.type", "message": message}})
        .to_string();
        assert!(body.len() > MAX_RESPONSE);
        let response = http::Response::builder()
            .status(400)
            .header("x-vendor-detail", "original-detail")
            .body(body.clone())
            .unwrap();
        let diagnostics = Diagnostics::default();
        let (result, logs) = capture(async {
            let error = receive(response.into(), &diagnostics).await.unwrap_err();
            let RequestError::Rejected(status) = error else { panic!("{error:?}") };
            let (error, source) = status_failure(status);
            let result: Result<(), _> = Err(error);
            diagnostics.finish(Instant::now(), &result, source);
            result
        })
        .await;
        assert_eq!(result.unwrap_err().code, "AI_REJECTED");

        let fields = &event(&logs, "contract_ai_finished")["fields"];
        assert_eq!(fields["http_status"], 400);
        assert_eq!(fields["provider_error_body_state"], "received");
        assert_eq!(fields["provider_error_body"].as_str(), Some(body.as_str()));
        assert_eq!(fields["provider_error_type"], "vendor.custom");
        assert_eq!(fields["provider_error_code"], "400");
        assert_eq!(fields["provider_error_param"], "response_format.type");
        assert_eq!(fields["provider_error_message"].as_str(), Some(message.as_str()));
        assert!(fields["provider_response_headers"].as_str().unwrap().contains("original-detail"));
    }

    #[tokio::test]
    async fn http_200_retains_original_body_when_output_is_rejected() {
        let body =
            json!({"status": "completed", "output": [], "vendor_extra": "完整正文".repeat(4096)}).to_string();
        let response = http::Response::builder()
            .status(200)
            .header("x-ds-trace-id", "deepseek-trace-123")
            .body(body.clone())
            .unwrap();
        let diagnostics = Diagnostics::default();
        let (_, logs) = capture(async {
            let response = receive(response.into(), &diagnostics).await.unwrap();
            assert_eq!(response.as_ref(), body.as_bytes());
            let result: ExtractResult<()> = Err(invalid_output());
            diagnostics.finish(Instant::now(), &result, None);
        })
        .await;

        let fields = &event(&logs, "contract_ai_finished")["fields"];
        assert_eq!(fields["provider_response_body"], body);
        assert_eq!(fields["http_status"], 200);
        assert_eq!(fields["provider_request_id"], "deepseek-trace-123");
    }

    #[tokio::test]
    async fn success_response_still_uses_existing_body_limit() {
        let response = http::Response::builder().status(200).body("ok").unwrap();
        let response = receive(response.into(), &Diagnostics::default()).await.unwrap();
        assert_eq!(response, Bytes::from_static(b"ok"));

        let response = http::Response::builder().status(200).body(vec![b'x'; MAX_RESPONSE + 1]).unwrap();
        let result = receive(response.into(), &Diagnostics::default()).await;
        assert!(matches!(result, Err(RequestError::Transport(Failure::ResponseSize))));
    }
}
