//! 面向测试场景的回环 HTTP 客户端与槽位租约守卫。

use std::io::{BufRead, BufReader, Read, Take};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use ureq::http::{HeaderMap, Method, Request, Uri, header};
use ureq::{Agent, AsSendBody, BodyReader, SendBody};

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

pub struct HttpResponse {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

#[derive(Debug, Deserialize)]
pub struct StockFixture {
    pub balance_id: String,
    pub movement_id: Option<String>,
    pub version: String,
}

pub struct NotificationStream {
    pub headers: HeaderMap,
    reader: BufReader<Take<BodyReader<'static>>>,
}

#[derive(Debug, Default)]
pub struct NotificationEvent {
    pub event: Option<String>,
    pub data: String,
    pub comment: Option<String>,
}

impl NotificationStream {
    pub fn next_event(&mut self) -> Result<Option<NotificationEvent>> {
        let mut event = NotificationEvent::default();
        let mut line = String::new();
        loop {
            line.clear();
            if self.reader.read_line(&mut line)? == 0 {
                return Ok(None);
            }
            let line = line.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                if event.event.is_some() || event.comment.is_some() || !event.data.is_empty() {
                    return Ok(Some(event));
                }
                continue;
            }
            let Some((field, raw)) = line.split_once(':') else { continue };
            let value = raw.strip_prefix(' ').unwrap_or(raw);
            match field {
                "event" => event.event = Some(value.to_owned()),
                "data" => {
                    if !event.data.is_empty() {
                        event.data.push('\n');
                    }
                    event.data.push_str(value);
                },
                "" => event.comment = Some(value.to_owned()),
                _ => {},
            }
        }
    }
}

impl HttpResponse {
    pub fn json(&self) -> Result<Value> {
        Ok(serde_json::from_slice(&self.body)?)
    }

    pub fn expect_status(&self, method: &str, path: &str, expected: u16) -> Result<()> {
        if self.status != expected {
            let detail =
                self.json().ok().filter(|body| body["success"] == false).map_or_else(String::new, |body| {
                    let code = body["code"].as_str().unwrap_or("ERROR");
                    let message: String =
                        body["errorMessage"].as_str().unwrap_or_default().chars().take(200).collect();
                    format!(" ({code}: {message})")
                });
            return Err(format!(
                "{method} {path}: expected HTTP {expected}, received {}{detail}",
                self.status
            )
            .into());
        }
        Ok(())
    }
}

impl TestSession {
    pub fn admin_password(&self) -> &str {
        &self.admin_password
    }

    /// 按租约配置供应商替身。固定地址仅存在于测试宿主。
    pub fn supplier_fixture_setup(&self, mode: &str, supplier_id: &str, actor_id: &str) -> Result<Value> {
        let body = serde_json::to_vec(&json!({"mode":mode,"supplier_id":supplier_id,"actor_id":actor_id}))?;
        self.request_supplier_fixture("POST", Some(&body))
    }

    /// 读取当前租约的外部调用计数、接收记录及测试协议报文。
    pub fn supplier_fixture_status(&self) -> Result<Value> {
        self.request_supplier_fixture("GET", None)
    }

    /// 在测试采购目录登记基线关联或推进一次接收记录处理。
    pub fn supplier_catalog_fixture(&self, command: Value) -> Result<Value> {
        self.post_fixture("supplier/catalog", command)
    }

    fn request_supplier_fixture(&self, method: &str, body: Option<&[u8]>) -> Result<Value> {
        let path = format!("/__erp_it/leases/{}/fixtures/supplier", self.lease_id);
        let response = self.send(
            method,
            &path,
            &[(CONTROL_HEADER, self.host.control_token()), ("content-type", "application/json")],
            body,
        )?;
        let response_body = response.json()?;
        if response.status != 200 || response_body["ok"] != true {
            let detail = response_body["error"].as_str().unwrap_or("missing fixture error details");
            return Err(
                format!("supplier fixture request failed (HTTP {}): {detail}", response.status).into()
            );
        }
        Ok(response_body)
    }

    /// 向本租约独占的生产路由发送原始请求并保留响应头和字节正文。
    pub fn send(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        payload: Option<&[u8]>,
    ) -> Result<HttpResponse> {
        self.send_with_timeout(method, path, headers, payload, REQUEST_TIMEOUT)
    }

    /// 使用单项超时覆盖运行耗时较长的批量请求。
    pub fn send_with_timeout(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        payload: Option<&[u8]>,
        timeout: Duration,
    ) -> Result<HttpResponse> {
        match payload {
            Some(body) => self.send_body(method, path, headers, body, timeout),
            None => self.send_body(method, path, headers, (), timeout),
        }
    }

    /// Deliver a chunked request so an early server rejection can be read from the connection.
    pub fn send_stream(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        payload: &mut dyn Read,
    ) -> Result<HttpResponse> {
        self.send_body(method, path, headers, SendBody::from_reader(payload), REQUEST_TIMEOUT)
    }

    fn send_body<B: AsSendBody>(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        payload: B,
        timeout: Duration,
    ) -> Result<HttpResponse> {
        if !path.starts_with('/') || path.starts_with("//") {
            return Err("expected a relative path within the ERP test host".into());
        }
        let method = Method::from_bytes(method.as_bytes())?;
        let url = format!("{}{path}", self.host.base_url);
        let mut builder = Request::builder()
            .method(&method)
            .uri(&url)
            .header(header::CONNECTION, "close")
            .header(LEASE_HEADER, &self.lease_id);
        for &(name, value) in headers {
            builder = builder.header(name, value);
        }

        let mut response = self.send_configured(builder.body(payload)?, timeout)?;
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = read_bounded(response.body_mut().as_reader())?;
        Ok(HttpResponse { status, headers, body })
    }

    fn send_configured<B: AsSendBody>(
        &self,
        request: Request<B>,
        timeout: Duration,
    ) -> Result<ureq::http::Response<ureq::Body>> {
        let agent = &self.host.agent;
        let request = agent.configure_request(request).timeout_global(Some(timeout)).build();
        Ok(agent.run(request)?)
    }

    /// 发送 JSON 请求并校验 HTTP 状态和 JSON 信封的状态字段。
    pub fn request(
        &self,
        method: &str,
        path: &str,
        bearer: Option<&str>,
        payload: Option<&Value>,
        expected_status: u16,
    ) -> Result<Value> {
        let mut headers = Vec::new();
        let authorization;
        if let Some(token) = bearer {
            authorization = format!("Bearer {token}");
            headers.push(("authorization", authorization.as_str()));
        }
        let encoded = payload.map(serde_json::to_vec).transpose()?;
        if encoded.is_some() {
            headers.push(("content-type", "application/json"));
        }
        let response = self.send(method, path, &headers, encoded.as_deref())?;
        response.expect_status(method, path, expected_status)?;
        let body = response.json()?;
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
        Ok(self.tick_worker("resource-grants", "")?["processed"].as_bool().unwrap_or(false))
    }

    /// Run a selection preparation pass against this lease's database.
    pub fn tick_sales_selection(&self) -> Result<u64> {
        self.tick_worker("sales-selection", "")?["processed"]
            .as_u64()
            .ok_or_else(|| "selection preparation did not return a batch count".into())
    }

    /// Recompute due delivery coverage through the production worker process in this lease.
    pub fn tick_delivery_coverage(&self) -> Result<u64> {
        self.tick_worker("delivery-coverage", "")?["processed"]
            .as_u64()
            .ok_or_else(|| "delivery coverage refresh did not return a batch count".into())
    }

    /// Enable the production demo routes for this lease's disposable database.
    pub fn enable_demo_master_data(&self) -> Result<()> {
        self.post_fixture("demo/master-data", Value::Null)?;
        Ok(())
    }

    /// Count physical documents in the current enabled demo fixture database.
    pub fn demo_document_count(&self) -> Result<u64> {
        self.post_fixture("demo/document-count", Value::Null)?
            .as_u64()
            .ok_or_else(|| "demo fixture returned no document count".into())
    }

    /// Start the production MongoDB-backed notification source for this lease.
    pub fn enable_notification_feed(&self) -> Result<()> {
        self.post_fixture("notification-feed/start", Value::Null)?;
        Ok(())
    }

    /// Stop the source so existing SSE subscribers observe the production unavailable event.
    pub fn disable_notification_feed(&self) -> Result<()> {
        self.post_fixture("notification-feed/stop", Value::Null)?;
        Ok(())
    }

    /// Open the real notification endpoint without reading the connection until EOF.
    pub fn open_notification_events(&self, bearer: &str, timeout: Duration) -> Result<NotificationStream> {
        let url = format!("{}/account/notifications/events", self.host.base_url);
        let request = Request::builder()
            .method(Method::GET)
            .uri(url)
            .header(header::CONNECTION, "close")
            .header(LEASE_HEADER, &self.lease_id)
            .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
            .header(header::ACCEPT, "text/event-stream")
            .body(())?;
        let response = self.send_configured(request, timeout)?;
        if response.status().as_u16() != 200 {
            return Err(format!("opening notification stream returned HTTP {}", response.status()).into());
        }
        let headers = response.headers().clone();
        let reader = BufReader::new(response.into_body().into_reader().take(RESPONSE_LIMIT));
        Ok(NotificationStream { headers, reader })
    }

    /// Seed unread notices with the same creation second in this lease.
    pub fn seed_notifications(&self, recipient_id: &str, count: u32) -> Result<Vec<String>> {
        let data =
            self.post_fixture("notifications", json!({"recipient_id": recipient_id, "count": count}))?;
        Ok(serde_json::from_value(data)?)
    }

    /// Make only this recipient's MongoDB inbox contain an unreadable record.
    pub fn seed_invalid_notification(&self, recipient_id: &str) -> Result<()> {
        self.post_fixture("notifications/storage-error", json!({"recipient_id": recipient_id}))?;
        Ok(())
    }

    /// Execute one batch of due file-transfer jobs against the lease's application and storage.
    pub fn tick_data_transfer(&self) -> Result<u64> {
        self.tick_worker("data-transfer", "")?["processed"]
            .as_u64()
            .ok_or_else(|| "data-transfer worker did not return a batch count".into())
    }

    pub fn tick_brand_import(&self) -> Result<u64> {
        self.tick_import("brand")
    }

    /// Run the real brand import with a bounded number of committed rows.
    pub fn tick_brand_import_slice(&self, max_rows: u64) -> Result<u64> {
        self.tick_worker("import/brand", &format!("?max_rows={max_rows}"))?["processed"]
            .as_u64()
            .ok_or_else(|| "brand import did not return a batch count".into())
    }

    pub fn tick_customer_import(&self) -> Result<u64> {
        self.tick_import("customer")
    }

    pub fn tick_product_import(&self) -> Result<u64> {
        self.tick_import("product")
    }

    pub fn tick_supplier_import(&self) -> Result<u64> {
        self.tick_import("supplier")
    }

    fn tick_import(&self, kind: &str) -> Result<u64> {
        self.tick_worker(&format!("import/{kind}"), "")?["processed"]
            .as_u64()
            .ok_or_else(|| format!("{kind} import did not return a batch count").into())
    }

    /// Upload one part to a signed URL generated by the loopback object-storage fixture.
    pub fn upload_fixture_part(&self, presigned_url: &str, bytes: &[u8]) -> Result<String> {
        let uri: Uri = presigned_url.parse()?;
        if uri.scheme_str() != Some("http")
            || uri.host() != Some("127.0.0.1")
            || uri.port_u16().is_none()
            || !uri.path().starts_with("/erp-integration/erp_it_")
        {
            return Err("expected a presigned URL for the loopback object-storage fixture".into());
        }
        let request = Request::builder()
            .method(Method::PUT)
            .uri(uri)
            .header(header::CONNECTION, "close")
            .body(bytes)?;
        let response = self.host.agent.run(request)?;
        if response.status().as_u16() != 200 {
            return Err(format!("fixture part upload failed with HTTP {}", response.status()).into());
        }
        response
            .headers()
            .get(header::ETAG)
            .and_then(|value| value.to_str().ok())
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| "fixture part upload returned no ETag".into())
    }

    /// Seed a stock balance in this lease through the domain repositories.
    pub fn seed_stock(&self, warehouse_id: &str, sku_id: &str, quantity: &str) -> Result<StockFixture> {
        let data = self.post_fixture(
            "stock",
            json!({"warehouse_id": warehouse_id, "sku_id": sku_id, "quantity": quantity}),
        )?;
        Ok(serde_json::from_value(data)?)
    }

    /// Create an existing supplier-deposit account for downstream cases in this lease.
    pub fn seed_supplier_deposit_account(&self, supplier_id: &str, payer_party_id: &str) -> Result<String> {
        self.post_fixture(
            "finance/deposit-account",
            json!({"supplier_id": supplier_id, "payer_party_id": payer_party_id}),
        )?["account_id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "supplier deposit fixture returned no account ID".into())
    }

    /// Count complete objects in this lease's object-storage prefix.
    pub fn object_count(&self) -> Result<u64> {
        self.post_fixture("objects/count", Value::Null)?
            .as_u64()
            .ok_or_else(|| "object fixture returned no count".into())
    }

    /// Supply a synthetic external recognition result for an uploaded contract in this lease.
    pub fn seed_contract_recognition(&self, id: &str, fields: &Value) -> Result<()> {
        self.post_fixture("contract-recognition", json!({"id": id, "fields": fields}))?;
        Ok(())
    }

    /// Enable outbound contract recognition against the test host's loopback provider pair.
    pub fn enable_contract_recognition_provider(&self) -> Result<()> {
        self.post_fixture("contract-recognition/provider", Value::Null)?;
        Ok(())
    }

    /// Bind a real commerce object to an allowed historical state in this lease.
    pub fn seed_commerce_history(&self, kind: &str, id: &str, unix_seconds: Option<u64>) -> Result<()> {
        self.post_fixture("commerce-history", json!({"kind": kind, "id": id, "unix_seconds": unix_seconds}))?;
        Ok(())
    }

    /// Override the stored bytes for a known logical key in this lease only.
    pub fn replace_fixture_object(&self, key: &str, bytes: &[u8]) -> Result<()> {
        self.post_fixture("objects/replace", json!({"key": key, "bytes": bytes}))?;
        Ok(())
    }

    /// Return a non-retryable S3 error for the next PUT in this lease.
    pub fn fail_next_fixture_put(&self) -> Result<()> {
        self.post_fixture("objects/fail-next-put", Value::Null)?;
        Ok(())
    }

    /// Return one S3 GET error for this file asset's existing object in the current lease.
    pub fn fail_next_fixture_get(&self, file_asset_id: &str) -> Result<()> {
        self.post_fixture("objects/fail-next-get", json!({"file_asset_id": file_asset_id}))?;
        Ok(())
    }

    /// Advance an existing owned job or snapshot to an allowed fixture checkpoint.
    pub fn change_job_fixture(&self, operation: &str, record_id: &str, owner_id: &str) -> Result<()> {
        self.post_fixture(
            "job",
            json!({"operation": operation, "record_id": record_id, "owner_id": owner_id}),
        )?;
        Ok(())
    }

    /// Reproduce one supported historical approval state in this lease.
    pub fn change_approval_history_fixture(
        &self,
        operation: &str,
        record_id: &str,
        owner_id: &str,
    ) -> Result<()> {
        self.post_fixture(
            "approval-history",
            json!({"operation": operation, "record_id": record_id, "owner_id": owner_id}),
        )?;
        Ok(())
    }

    pub fn change_access_history_fixture(
        &self,
        operation: &str,
        record_id: &str,
        owner_id: &str,
    ) -> Result<()> {
        self.post_fixture(
            "access-history",
            json!({"operation": operation, "record_id": record_id, "owner_id": owner_id}),
        )?;
        Ok(())
    }

    pub fn seed_audit_history(&self, scenario: &str) -> Result<Value> {
        self.post_fixture("audit-history", json!({"scenario": scenario}))
    }

    pub fn seed_integration_history(&self, payload: Value) -> Result<Value> {
        self.post_fixture("integration-history", payload)
    }

    pub fn seed_purchase_fulfillment_history(&self, payload: Value) -> Result<Value> {
        self.post_fixture("purchase-fulfillment-history", payload)
    }

    /// Reproduce an allowed historical master-data state in this lease.
    pub fn change_master_history_fixture(&self, operation: &str, record_id: &str) -> Result<()> {
        self.read_master_history_fixture(operation, record_id)?;
        Ok(())
    }

    /// Read a supported projection from the master-data historical fixture.
    pub fn read_master_history_fixture(&self, operation: &str, record_id: &str) -> Result<Value> {
        self.post_fixture("master-history", json!({"operation": operation, "record_id": record_id}))
    }

    pub fn finance_scenario(&self, payload: Value) -> Result<Value> {
        self.post_fixture("finance/scenario", payload)
    }

    pub fn setup_purchase_mail_fixture(&self) -> Result<Value> {
        self.post_fixture("purchase-mail", Value::Null)
    }

    pub fn purchase_mail_fixture_messages(&self) -> Result<Value> {
        self.fixture_control(Method::GET, "purchase-mail", Vec::new())
    }

    pub fn change_transfer_storage_fixture(&self, payload: Value) -> Result<Value> {
        self.post_fixture("transfer-storage", payload)
    }

    pub fn change_platform_fixture(&self, payload: Value) -> Result<Value> {
        self.post_fixture("platform", payload)
    }

    pub fn change_identity_gate_fixture(&self, payload: Value) -> Result<Value> {
        self.post_fixture("identity-gate", payload)
    }

    pub fn seed_sales_return_credit_history(&self, case_id: &str, receipt_id: &str) -> Result<Value> {
        self.post_fixture("sales-return-history", json!({"case_id": case_id, "receipt_id": receipt_id}))
    }

    pub fn seed_supplier_pause_task(&self, offering_id: &str) -> Result<Value> {
        self.post_fixture("supplier-pause-task", json!({"offering_id": offering_id}))
    }

    /// Restore legacy approval metadata before executing the real warehouse outbound command.
    pub fn prepare_legacy_purchase_return_outbound(
        &self,
        order_id: &str,
        expected_version: u64,
    ) -> Result<u64> {
        self.post_fixture(
            "purchase-return/prepare-legacy-outbound",
            json!({"order_id": order_id, "expected_version": expected_version}),
        )?
        .as_u64()
        .ok_or_else(|| "purchase-return fixture omitted the prepared version".into())
    }

    /// Read the evidence reference from a confirmed fulfillment in this lease.
    pub fn read_fulfillment_evidence(&self, kind: &str, record_id: &str) -> Result<Option<String>> {
        let evidence =
            self.post_fixture("fulfillment-evidence", json!({"kind": kind, "record_id": record_id}))?;
        Ok(serde_json::from_value(evidence)?)
    }

    /// Construct a documented historical file-task condition inside this lease.
    pub fn change_data_transfer_fixture(&self, owner: &str, job: &str, operation: &str) -> Result<()> {
        self.post_fixture(
            "data-transfer",
            json!({"owner_id": owner, "job_id": job, "operation": operation}),
        )?;
        Ok(())
    }

    fn post_fixture(&self, fixture: &str, payload: Value) -> Result<Value> {
        self.fixture_control(Method::POST, fixture, serde_json::to_vec(&payload)?)
    }

    fn fixture_control(&self, method: Method, fixture: &str, payload: Vec<u8>) -> Result<Value> {
        let url = format!("{}/__erp_it/leases/{}/fixtures/{fixture}", self.host.base_url, self.lease_id);
        let request = Request::builder()
            .method(method)
            .uri(url)
            .header(header::CONNECTION, "close")
            .header(header::CONTENT_TYPE, "application/json")
            .header(CONTROL_HEADER, &self.host.control_token)
            .body(payload)?;
        let mut response = self.host.agent.run(request)?;
        let status = response.status().as_u16();
        let mut body: Value = serde_json::from_slice(&read_bounded(response.body_mut().as_reader())?)?;
        if status != 200 || body["ok"] != true {
            let error = body["error"].as_str().unwrap_or("unknown fixture error");
            return Err(format!("{fixture} fixture failed (HTTP {status}): {error}").into());
        }
        Ok(body["data"].take())
    }

    fn tick_worker(&self, worker: &str, query_suffix: &str) -> Result<Value> {
        let url = format!(
            "{}/__erp_it/leases/{}/worker/{worker}/tick{query_suffix}",
            self.host.base_url, self.lease_id
        );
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
            return Err(format!("{worker} tick failed: {body}").into());
        }
        Ok(body)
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
