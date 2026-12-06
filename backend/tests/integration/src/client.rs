//! 面向测试场景的回环 HTTP 客户端与槽位租约守卫。

use std::io::Read;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use ureq::Agent;
use ureq::http::{Method, Request, header};

use crate::fixture::Result;

const LEASE_HEADER: &str = "x-erp-it-lease";
const CONTROL_HEADER: &str = "x-erp-it-control";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const RESPONSE_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Clone)]
pub struct HostClient {
    agent: Agent,
    base_url: String,
    control_token: String,
}

#[derive(Debug, Deserialize)]
pub struct HealthStatus {
    pub ok: bool,
    pub fingerprint: String,
    pub slots: usize,
    pub active_leases: usize,
}

#[derive(Debug, Deserialize)]
struct LeaseGrant {
    ok: bool,
    lease_id: Option<String>,
    admin_password: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReleaseStats {
    pub ok: bool,
    #[serde(default)]
    pub dirty_collections: usize,
    #[serde(default)]
    pub tainted: bool,
    #[serde(default)]
    pub reset_ms: f64,
    pub error: Option<String>,
}

impl HostClient {
    pub fn new(base_url: impl Into<String>, control_token: impl Into<String>) -> Self {
        // Loopback test traffic must bypass ambient HTTP_PROXY variables and avoid HTTP/1.1
        // idle socket reuse races (`Peer disconnected`) across concurrent test threads.
        let config = Agent::config_builder()
            .proxy(None)
            .max_idle_connections(0)
            .http_status_as_error(false)
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build();
        Self {
            agent: config.into(),
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            control_token: control_token.into(),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn control_token(&self) -> &str {
        &self.control_token
    }

    pub fn health(&self) -> Result<HealthStatus> {
        let url = format!("{}/__erp_it/health", self.base_url);
        let req = Request::builder()
            .method(Method::GET)
            .uri(&url)
            .header(header::CONNECTION, "close")
            .header(CONTROL_HEADER, &self.control_token)
            .body(())?;
        let mut resp = self.agent.run(req)?;
        if resp.status().as_u16() != 200 {
            return Err(format!("host health returned HTTP {}", resp.status()).into());
        }
        Ok(serde_json::from_slice(&read_bounded(resp.body_mut().as_reader())?)?)
    }

    pub fn shutdown(&self, force: bool) -> Result<()> {
        let suffix = if force { "?force=true" } else { "" };
        let url = format!("{}/__erp_it/shutdown{suffix}", self.base_url);
        let req = Request::builder()
            .method(Method::POST)
            .uri(&url)
            .header(header::CONNECTION, "close")
            .header(CONTROL_HEADER, &self.control_token)
            .body(())?;
        let mut resp = self.agent.run(req)?;
        let status = resp.status().as_u16();
        let body: Value =
            serde_json::from_slice(&read_bounded(resp.body_mut().as_reader())?).unwrap_or_else(|_| json!({}));
        if status != 200 {
            let err = body["error"].as_str().unwrap_or("shutdown rejected");
            return Err(format!("host shutdown failed (HTTP {status}): {err}").into());
        }
        Ok(())
    }

    pub fn acquire_session(&self) -> Result<TestSession> {
        let url = format!("{}/__erp_it/leases", self.base_url);
        let req = Request::builder()
            .method(Method::POST)
            .uri(&url)
            .header(header::CONNECTION, "close")
            .header(CONTROL_HEADER, &self.control_token)
            .body(())?;
        let mut resp = self.agent.run(req)?;
        let status = resp.status().as_u16();
        let grant: LeaseGrant = serde_json::from_slice(&read_bounded(resp.body_mut().as_reader())?)?;
        if status != 200 || !grant.ok {
            let detail = grant.error.unwrap_or_else(|| format!("HTTP {status}"));
            return Err(format!("failed to acquire test slot lease: {detail}").into());
        }
        Ok(TestSession {
            host: self.clone(),
            lease_id: grant.lease_id.ok_or("missing lease_id")?,
            admin_password: grant.admin_password.ok_or("missing admin_password")?,
            released: false,
        })
    }

    fn release_lease(&self, lease_id: &str) -> Result<ReleaseStats> {
        let url = format!("{}/__erp_it/leases/{lease_id}/release", self.base_url);
        let req = Request::builder()
            .method(Method::POST)
            .uri(&url)
            .header(header::CONNECTION, "close")
            .header(CONTROL_HEADER, &self.control_token)
            .body(())?;
        let mut resp = self.agent.run(req)?;
        let status = resp.status().as_u16();
        let stats: ReleaseStats = serde_json::from_slice(&read_bounded(resp.body_mut().as_reader())?)?;
        if status != 200 || !stats.ok {
            let detail = stats.error.unwrap_or_else(|| format!("HTTP {status}"));
            return Err(format!("slot release & reset failed: {detail}").into());
        }
        Ok(stats)
    }
}

/// 单条用例独占的数据库与生产 Router 租约会话。
pub struct TestSession {
    host: HostClient,
    lease_id: String,
    admin_password: String,
    released: bool,
}

impl TestSession {
    pub fn admin_password(&self) -> &str {
        &self.admin_password
    }

    /// 发送真实 HTTP 请求到本租约独占的生产 Router 槽位。
    /// `payload == None` 时不附带请求体或 `Content-Type`，可覆盖认证先于正文提取的边界。
    pub fn request(
        &self,
        method: &str,
        path: &str,
        bearer: Option<&str>,
        payload: Option<&Value>,
        expected_status: u16,
    ) -> Result<Value> {
        let method = Method::from_bytes(method.as_bytes())?;
        let url = format!("{}{path}", self.host.base_url);
        let mut builder = Request::builder()
            .method(&method)
            .uri(&url)
            .header(header::CONNECTION, "close")
            .header(LEASE_HEADER, &self.lease_id);
        if let Some(token) = bearer {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }

        let mut response = match payload {
            Some(body) => {
                let encoded = serde_json::to_vec(body)?;
                let req = builder.header(header::CONTENT_TYPE, "application/json").body(encoded)?;
                self.host.agent.run(req)?
            },
            None => {
                let req = builder.body(())?;
                self.host.agent.run(req)?
            },
        };

        let actual_status = response.status().as_u16();
        let raw = read_bounded(response.body_mut().as_reader())?;
        if actual_status != expected_status {
            let preview = String::from_utf8_lossy(&raw);
            return Err(format!(
                "{method} {path}: expected HTTP {expected_status}, received {actual_status} ({preview})"
            )
            .into());
        }
        let body: Value = serde_json::from_slice(&raw)?;
        if body.get("status") != Some(&json!(expected_status)) {
            return Err(format!(
                "{method} {path}: expected body.status == {expected_status}, got {}",
                body.get("status").unwrap_or(&Value::Null)
            )
            .into());
        }
        Ok(body)
    }

    pub fn login(&self, account: &str, password: &str) -> Result<String> {
        let body = self.request(
            "POST",
            "/login",
            None,
            Some(&json!({
                "account": account,
                "account_kind": "admin",
                "password": password,
            })),
            200,
        )?;
        body["data"]["token"]
            .as_str()
            .filter(|token| !token.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| "ERP login did not return a non-empty token".into())
    }

    pub fn login_admin(&self) -> Result<String> {
        self.login("admin", &self.admin_password)
    }

    /// 驱动一次本槽位的 `ResourceGrantRuntime::tick`，供授权后台事件消费场景使用。
    pub fn tick_resource_grants(&self) -> Result<bool> {
        let url =
            format!("{}/__erp_it/leases/{}/worker/resource-grants/tick", self.host.base_url, self.lease_id);
        let req = Request::builder()
            .method(Method::POST)
            .uri(&url)
            .header(header::CONNECTION, "close")
            .header(CONTROL_HEADER, &self.host.control_token)
            .body(())?;
        let mut resp = self.host.agent.run(req)?;
        let status = resp.status().as_u16();
        let body: Value = serde_json::from_slice(&read_bounded(resp.body_mut().as_reader())?)?;
        if status != 200 || body.get("ok") != Some(&json!(true)) {
            return Err(format!("resource_grants tick failed: {body}").into());
        }
        Ok(body["processed"].as_bool().unwrap_or(false))
    }

    /// 显式归还槽位并校验脏集合重置成功。
    pub fn finish(mut self) -> Result<ReleaseStats> {
        self.released = true;
        self.host.release_lease(&self.lease_id)
    }
}

impl Drop for TestSession {
    fn drop(&mut self) {
        if !self.released {
            let _ = self.host.release_lease(&self.lease_id);
        }
    }
}

fn read_bounded(reader: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(RESPONSE_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > RESPONSE_LIMIT {
        return Err("HTTP response exceeded 8 MiB limit".into());
    }
    Ok(bytes)
}
