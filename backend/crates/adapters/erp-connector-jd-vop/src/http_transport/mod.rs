//! 将类型化业务请求、受控令牌和官方签名连接到单次 HTTP 发送，不自行启用生产账号。
use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, FixedOffset, Utc};
use config::JdVopConfig;
use erp_core::common::time::Instant;
use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::{ConnectorError, ConnectorResult};
use sender::ReqwestSender;
use serde_json::value::RawValue;

use super::error;
use super::request_encoding::{JdVopRequestContext, read_payload, write_payload};
use super::signing::encode_raw;
use super::token::{JdVopTokenProvider, token_error};
use super::transport::{JdVopReadRequest, JdVopReadTransport, JdVopWriteRequest, JdVopWriteTransport};

mod sender;
#[cfg(test)]
mod tests;
const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;

struct HttpReply {
    status: u16,
    body: Vec<u8>,
}
enum HttpFailure {
    Transport,
    Oversized,
}
#[async_trait]
trait HttpSender: Send + Sync {
    async fn send(&self, endpoint: &str, encoded: String) -> Result<HttpReply, HttpFailure>;
}
trait Clock: Send + Sync {
    fn now(&self) -> Instant;
}
struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// 独立、受信注入的京东 HTTP 传输；不接入业务配置的自动启用开关，不提供 Debug。
pub struct JdVopHttpTransport {
    settings: JdVopConfig,
    context: JdVopRequestContext,
    tokens: Arc<dyn JdVopTokenProvider>,
    sender: Arc<dyn HttpSender>,
    clock: Arc<dyn Clock>,
    #[cfg(feature = "test-support")]
    read_fixture_endpoint: Option<String>,
}

impl JdVopHttpTransport {
    /// 应用可用受控配置和令牌提供者装配京东协议传输：业务渠道取自配置，签名时间固定按 UTC+8 编码，发送不跟随重定向、不重试。
    /// 构造时检查配置、渠道与 HTTP 客户端是否有效，不发请求，也不能代替真实账号验收。
    pub fn new(settings: JdVopConfig, tokens: Arc<dyn JdVopTokenProvider>) -> ConnectorResult<Self> {
        settings.validate().map_err(|_| crate::errors::protocol::connection_incomplete())?;
        if !settings.enabled {
            return Err(crate::errors::protocol::connection_invalid());
        }
        let context = JdVopRequestContext::new(settings.source_type)?;
        let sender = ReqwestSender::new(settings.timeout_seconds)
            .map_err(|_| crate::errors::protocol::connection_unavailable())?;
        Ok(Self {
            settings,
            context,
            tokens,
            sender: Arc::new(sender),
            clock: Arc::new(SystemClock),
            #[cfg(feature = "test-support")]
            read_fixture_endpoint: None,
        })
    }

    /// Route signed read requests to an isolated loopback vendor. The fixture cannot send writes.
    #[cfg(feature = "test-support")]
    pub fn with_read_fixture(
        settings: JdVopConfig,
        tokens: Arc<dyn JdVopTokenProvider>,
        port: u16,
    ) -> ConnectorResult<Self> {
        let mut transport = Self::new(settings, tokens)?;
        let sender = ReqwestSender::loopback(transport.settings.timeout_seconds)
            .map_err(|_| crate::errors::protocol::connection_unavailable())?;
        transport.sender = Arc::new(sender);
        transport.read_fixture_endpoint = Some(format!("http://127.0.0.1:{port}/routerjson"));
        Ok(transport)
    }

    async fn execute(&self, method: &str, payload: Box<RawValue>, write: bool) -> ConnectorResult<Vec<u8>> {
        let token =
            self.tokens.access_token(&self.settings.credential_id).await.map_err(|_| token_error())?;
        let now = self.clock.now();
        let access_token = token.value_for(&self.settings.account_scope, now)?;

        let timestamp = DateTime::<Utc>::from_timestamp(now.unix_secs(), 0)
            .ok_or_else(crate::errors::protocol::request_time_unavailable)?
            // 本应用采用固定 UTC+8，不从宿主机时区或账号参数推导。
            .with_timezone(&FixedOffset::east_opt(8 * 3600).expect("固定UTC+8位于合法时区范围"))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        let parameters = BTreeMap::from([
            ("method".into(), method.into()),
            ("app_key".into(), self.settings.app_key.clone()),
            ("access_token".into(), access_token.into()),
            ("timestamp".into(), timestamp),
            ("format".into(), "json".into()),
            ("v".into(), "2.0".into()),
        ]);
        let encoded = encode_raw(parameters, payload.as_ref(), &self.settings.app_secret)?;

        let endpoint = self.settings.gateway_url.as_str();
        #[cfg(feature = "test-support")]
        let endpoint = match self.read_fixture_endpoint.as_deref() {
            Some(_) if write => return Err(crate::errors::protocol::connection_unavailable()),
            Some(loopback) => loopback,
            None => endpoint,
        };
        let reply = self.sender.send(endpoint, encoded.into_string()).await;
        Self::response(reply).map_err(|failure| if write { unknown_write(failure) } else { failure })
    }

    fn response(reply: Result<HttpReply, HttpFailure>) -> ConnectorResult<Vec<u8>> {
        let reply = reply.map_err(|failure| match failure {
            HttpFailure::Transport => crate::errors::protocol::http_transport_failed(),
            HttpFailure::Oversized => crate::errors::protocol::data_read_unreadable(),
        })?;
        if reply.body.len() > RESPONSE_LIMIT {
            return Err(crate::errors::protocol::data_read_unreadable());
        }

        let status = reply.status;
        if (200..300).contains(&status) {
            return Ok(reply.body);
        }

        Err(crate::errors::protocol::read_http_failure(status))
    }
}

fn unknown_write(failure: ConnectorError) -> ConnectorError {
    error(
        SupplierFailureClass::ResultUnknown,
        &failure.code,
        crate::errors::protocol::CONFIRMATION_RESULT_FAILED,
    )
}

#[async_trait]
impl JdVopReadTransport for JdVopHttpTransport {
    async fn read(&self, request: &JdVopReadRequest) -> ConnectorResult<Vec<u8>> {
        self.execute(request.method(), read_payload(request, &self.context)?, false).await
    }
}
#[async_trait]
impl JdVopWriteTransport for JdVopHttpTransport {
    async fn write(&self, request: &JdVopWriteRequest) -> ConnectorResult<Vec<u8>> {
        self.execute(request.method(), write_payload(request, &self.context)?, true).await
    }
}
