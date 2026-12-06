use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::{HttpResponse, TestSession};
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, CaseHandler, RegisteredCase, ScenarioFn, bind_template, expect_field};

const ORIGIN: &str = "https://test.example";
const TRACE_ID: &str = "integration-health-01";
const INBOX: &str = "/admin/integration/inbox-messages";
const ERROR_TASKS: &str = "/admin/integration/error-tasks";
const RUN_ID: &str = "baseline";
const DEMO_DATA: &str = "/admin/demo-master-data";

pub fn cases() -> Vec<RegisteredCase> {
    let probes: &[(&str, &str, ScenarioFn)] = &[
        ("TC_1521", "success=true，status=200，errorMessage=OK，data=null，响应包含 X-Trace-Id", health),
        (
            "TC_1522",
            "请求头 X-Trace-Id: integration-health-01，响应返回相同追踪号且 success=true",
            echo_trace_id,
        ),
        (
            "TC_1523",
            "三项外部端口配置就绪时，success=true，retryable=false，data.supplier_api、supplier_reference_registry、supplier_fulfillment 均为 CONFIGURED",
            readiness_probe,
        ),
        (
            "TC_1524",
            "仅预置所选端口进入 FailClosed，success=false，code=EXTERNAL_CONNECTOR_NOT_READY，retryable=false，缺少配置的能力为 FAIL_CLOSED",
            readiness_probe,
        ),
        ("TC_1525", "Allow 头列出允许的方法，包含 GET", allowed_health_methods),
        (
            "TC_1526",
            "带 Origin: https://test.example、Access-Control-Request-Method: POST 和 Access-Control-Request-Headers: content-type，返回 Access-Control-Allow-Origin: * 并允许请求方法和头",
            login_preflight,
        ),
        ("TC_3380", "使用 Web API 基础地址，响应正文为空，返回 X-Trace-Id", head_health),
        ("TC_3381", "省略 X-Trace-Id，响应 X-Trace-Id 为可解析的 UUID", generate_trace_id),
        (
            "TC_3382",
            "设置 X-Trace-Id 为 129 个普通 ASCII 字符，响应 X-Trace-Id 为新生成的 UUID",
            replace_long_trace_id,
        ),
        (
            "TC_3383",
            "success=false，code=EXTERNAL_CONNECTOR_NOT_READY，supplier_api=FAIL_CLOSED，其余两项为 CONFIGURED",
            readiness_probe,
        ),
        (
            "TC_3384",
            "success=false，code=EXTERNAL_CONNECTOR_NOT_READY，supplier_reference_registry=FAIL_CLOSED，其余两项为 CONFIGURED",
            readiness_probe,
        ),
        (
            "TC_3385",
            "success=false，code=EXTERNAL_CONNECTOR_NOT_READY，supplier_fulfillment=FAIL_CLOSED，其余两项为 CONFIGURED",
            readiness_probe,
        ),
        (
            "TC_3386",
            "请求加 Origin=https://test.example 和测试 X-Trace-Id。Access-Control-Allow-Origin=*，Access-Control-Expose-Headers 包含 x-trace-id，响应回传追踪号",
            expose_trace_id,
        ),
        ("TC_3387", "将路径替换为只含常规字符且未注册的固定测试路径，返回 404", unknown_route),
    ];
    let mut cases: Vec<_> = probes
        .iter()
        .map(|&(id, expected_contract, scenario)| RegisteredCase {
            id,
            module: "web_probes",
            expected_contract,
            handler: CaseHandler::Scenario(scenario),
        })
        .collect();
    cases.extend(INTEGRATION_OPS.iter().map(|&(id, expected_contract)| RegisteredCase {
        id,
        module: "integration_ops",
        expected_contract,
        handler: CaseHandler::Scenario(integration_ops),
    }));
    cases.extend(DEMO_CASES.iter().map(|&(id, expected_contract)| RegisteredCase {
        id,
        module: "demo_master_data",
        expected_contract,
        handler: CaseHandler::Scenario(demo_master_data),
    }));
    cases
}

fn health(case: &Case, session: &TestSession) -> Result<()> {
    let response = request(case, session, &[])?;
    let body = response.json()?;
    expect_field(&body, "success", &json!(true))?;
    expect_field(&body, "status", &json!(case.expected_status))?;
    expect_field(&body, "errorMessage", &json!("OK"))?;
    expect_field(&body, "data", &json!(null))?;
    required_header(&response, "x-trace-id")?;
    Ok(())
}

fn echo_trace_id(case: &Case, session: &TestSession) -> Result<()> {
    let response = request(case, session, &[("x-trace-id", TRACE_ID)])?;
    expect_field(&response.json()?, "success", &json!(true))?;
    expect_header(&response, "x-trace-id", TRACE_ID)
}

fn readiness_probe(case: &Case, session: &TestSession) -> Result<()> {
    let fail_closed = match case.id.as_str() {
        "TC_1523" => "none",
        "TC_3383" => "supplier_api",
        "TC_3384" => "supplier_reference_registry",
        "TC_1524" | "TC_3385" => "supplier_fulfillment",
        _ => return Err(format!("unknown readiness probe case {}", case.id).into()),
    };
    let response = request(case, session, &[("x-erp-it-readiness-fail-closed", fail_closed)])?;
    let body = response.json()?;
    expect_field(&body, "status", &json!(case.expected_status))?;
    expect_field(&body, "success", &json!(fail_closed == "none"))?;
    expect_field(&body, "retryable", &json!(false))?;
    if fail_closed != "none" {
        expect_field(&body, "code", &json!("EXTERNAL_CONNECTOR_NOT_READY"))?;
    }
    for port in ["supplier_api", "supplier_reference_registry", "supplier_fulfillment"] {
        let expected = if port == fail_closed { "FAIL_CLOSED" } else { "CONFIGURED" };
        expect_field(&body["data"], port, &json!(expected))?;
    }
    Ok(())
}

fn allowed_health_methods(case: &Case, session: &TestSession) -> Result<()> {
    let response = request(case, session, &[])?;
    expect_header_token(&response, "allow", "GET", false)
}

fn login_preflight(case: &Case, session: &TestSession) -> Result<()> {
    let response = request(
        case,
        session,
        &[
            ("origin", ORIGIN),
            ("access-control-request-method", "POST"),
            ("access-control-request-headers", "content-type"),
        ],
    )?;
    expect_header(&response, "access-control-allow-origin", "*")?;
    expect_header_token(&response, "access-control-allow-methods", "POST", true)?;
    expect_header_token(&response, "access-control-allow-headers", "content-type", true)
}

fn head_health(case: &Case, session: &TestSession) -> Result<()> {
    let response = request(case, session, &[])?;
    if !response.body.is_empty() {
        return Err(format!("HEAD /health returned a {}-byte body", response.body.len()).into());
    }
    required_header(&response, "x-trace-id")?;
    Ok(())
}

fn generate_trace_id(case: &Case, session: &TestSession) -> Result<()> {
    let response = request(case, session, &[])?;
    expect_uuid_trace_id(&response)
}

fn replace_long_trace_id(case: &Case, session: &TestSession) -> Result<()> {
    let long_trace_id = "a".repeat(129);
    let response = request(case, session, &[("x-trace-id", &long_trace_id)])?;
    expect_uuid_trace_id(&response)
}

fn expose_trace_id(case: &Case, session: &TestSession) -> Result<()> {
    let response = request(case, session, &[("origin", ORIGIN), ("x-trace-id", TRACE_ID)])?;
    expect_header(&response, "access-control-allow-origin", "*")?;
    expect_header_token(&response, "access-control-expose-headers", "x-trace-id", false)?;
    expect_header(&response, "x-trace-id", TRACE_ID)
}

fn unknown_route(case: &Case, session: &TestSession) -> Result<()> {
    let path = bind_template(&case.url, &[("unregistered_test_route", "integration-probe-missing-route")])?;
    let response = session.send(&case.method, &path, &[], None)?;
    response.expect_status(&case.method, &path, case.expected_status)
}

fn request(case: &Case, session: &TestSession, headers: &[(&str, &str)]) -> Result<HttpResponse> {
    let response = session.send(&case.method, &case.url, headers, None)?;
    response.expect_status(&case.method, &case.url, case.expected_status)?;
    Ok(response)
}

fn required_header<'a>(response: &'a HttpResponse, name: &str) -> Result<&'a str> {
    response
        .headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("response lacks a non-empty {name} header").into())
}

fn expect_header(response: &HttpResponse, name: &str, expected: &str) -> Result<()> {
    let value = required_header(response, name)?;
    if value != expected {
        return Err(format!("expected response header {name} = {expected:?}, got {value:?}").into());
    }
    Ok(())
}

fn expect_header_token(response: &HttpResponse, name: &str, token: &str, wildcard: bool) -> Result<()> {
    let value = required_header(response, name)?;
    if !value
        .split(',')
        .map(str::trim)
        .any(|value| value.eq_ignore_ascii_case(token) || wildcard && value == "*")
    {
        return Err(format!("expected response header {name} to include {token:?}, got {value:?}").into());
    }
    Ok(())
}

fn expect_uuid_trace_id(response: &HttpResponse) -> Result<()> {
    let value = required_header(response, "x-trace-id")?;
    let mut parts = value.split('-');
    let is_uuid = [8, 4, 4, 4, 12].iter().all(|&length| {
        parts
            .next()
            .is_some_and(|part| part.len() == length && part.bytes().all(|byte| byte.is_ascii_hexdigit()))
    }) && parts.next().is_none();
    if !is_uuid {
        return Err(format!("expected a generated UUID in x-trace-id, got {value:?}").into());
    }
    Ok(())
}

pub(super) struct AdminClient<'a> {
    session: &'a TestSession,
    pub(super) token: String,
}

impl<'a> AdminClient<'a> {
    pub(super) fn login(session: &'a TestSession) -> Result<Self> {
        Ok(Self { session, token: session.login_admin()? })
    }

    pub(super) fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        status: u16,
    ) -> Result<Value> {
        let response = self.session.request(method, path, Some(&self.token), body, status)?;
        expect_field(&response, "success", &json!(status < 400))?;
        Ok(response)
    }

    pub(super) fn get(&self, path: &str) -> Result<Value> {
        Ok(self.request("GET", path, None, 200)?["data"].clone())
    }

    pub(super) fn post(&self, path: &str, body: &Value) -> Result<Value> {
        Ok(self.request("POST", path, Some(body), 200)?["data"].clone())
    }

    pub(super) fn exercise(&self, case: &Case, vars: &[(&str, &str)]) -> Result<Value> {
        let vars: Vec<_> = vars
            .iter()
            .copied()
            .chain([
                ("run_id", RUN_ID),
                ("missing_source_system_id", ABSENT_FIXTURE_ID),
                ("missing_inbox_message_id", ABSENT_FIXTURE_ID),
                ("missing_error_task_id", ABSENT_FIXTURE_ID),
                ("missing_difference_id", ABSENT_FIXTURE_ID),
            ])
            .collect();
        let path = bind_template(&case.url, &vars)?;
        let payload = if case.payload.is_empty() {
            None
        } else {
            Some(serde_json::from_str(&bind_template(&case.payload, &vars)?)?)
        };
        self.request(&case.method, &path, payload.as_ref(), case.expected_status)
    }

    fn create_source(&self, code: &str) -> Result<String> {
        let source = self.post(
            "/admin/source-systems",
            &json!({
                "code": code, "name": "API integration source", "system_type": "ERP"
            }),
        )?;
        Ok(inbox_text(&source, "id")?.to_owned())
    }

    fn create_message(&self, source: &str, overrides: &Value) -> Result<Value> {
        let mut body = json!({
            "source_system_id": source,
            "source_event_id": format!("IT-EVENT-{RUN_ID}"),
            "message_type": "PAYMENT_SUCCEEDED",
            "business_fact_key": format!("IT-PAYMENT-{RUN_ID}"),
            "payload_schema_version": "v1",
            "payload_reference": format!("it:payment:{RUN_ID}")
        });
        let fields = overrides.as_object().ok_or("expected inbox fixture options")?;
        for (field, value) in fields {
            body[field] = value.clone();
        }
        self.post(INBOX, &body)
    }

    pub(super) fn as_reader(&self, permission: &str) -> Result<Self> {
        let role = self.post(
            "/admin/roles",
            &json!({"name": "Integration fixture reader", "permissions": [permission]}),
        )?;
        let role = role.as_str().ok_or("expected a fixture role ID")?;
        let account = "api-integration-inbox-reader";
        let password = self.session.admin_password();
        self.post("/admin/admins", &json!({
            "account": account, "name": "Integration fixture reader", "password": password, "role_ids": [role]
        }))?;
        let token = self.session.login(account, password)?;
        Ok(Self { session: self.session, token })
    }
}

fn integration_ops(case: &Case, session: &TestSession) -> Result<()> {
    let admin = AdminClient::login(session)?;
    match case.id.as_str() {
        "TC_594" => {
            let source = admin.create_source("IT-INBOX-FIRST")?;
            let other_source = admin.create_source("IT-INBOX-SECOND")?;
            let matching = admin.create_message(&source, &json!({}))?;
            let processed = admin.create_message(
                &source,
                &json!({
                    "source_event_id": "IT-PROCESSED", "business_fact_key": "IT-PROCESSED"
                }),
            )?;
            admin.create_message(&other_source, &json!({"business_fact_key": "IT-OTHER-SOURCE"}))?;
            admin.post(
                &format!("{INBOX}/{}/result", inbox_text(&processed, "id")?),
                &json!({
                    "version": 1, "outcome": "processed"
                }),
            )?;
            let response = admin.exercise(case, &[("source_system_id", &source)])?;
            let page = &response["data"];
            expect_field(page, "page", &json!(1))?;
            expect_field(page, "page_size", &json!(10))?;
            expect_field(page, "total", &json!(1))?;
            let result = items(page)?;
            expect_ids(result, &[inbox_text(&matching, "id")?])?;
            expect_field(&result[0], "source_system_id", &json!(source))?;
            expect_field(&result[0], "status", &json!("received"))
        },
        "TC_596" | "TC_2303" | "TC_2304" => {
            let source = admin.create_source("IT-INBOX-FIRST")?;
            let started = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let body = admin.exercise(case, &[("source_system_id", &source)])?;
            if case.id == "TC_2304" {
                expect_field(&body, "code", &json!("INVALID_REQUEST"))?;
                if body["fieldErrors"]["source_sent_at"].is_null() {
                    return Err(format!("expected source_sent_at field error, got {body}").into());
                }
                return expect_field(&admin.get(INBOX)?, "total", &json!(0));
            }
            let ended = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let message = &body["data"];
            expect_message(message, &source)?;
            if case.id == "TC_2303" {
                expect_field(message, "source_sent_at", &json!(1_700_000_000))?;
                let received_at = inbox_number(message, "received_at")?;
                if !(started..=ended).contains(&received_at) {
                    return Err(format!(
                        "received_at {received_at} is outside request window {started}..={ended}"
                    )
                    .into());
                }
            }
            Ok(())
        },
        "TC_597" | "TC_2302" => {
            let source = admin.create_source("IT-INBOX-FIRST")?;
            let original = admin.create_message(&source, &json!({}))?;
            let body = admin.exercise(case, &[("source_system_id", &source)])?;
            expect_field(&body, "code", &json!("CONFLICT"))?;
            let page = admin.get(INBOX)?;
            expect_field(&page, "total", &json!(1))?;
            expect_ids(items(&page)?, &[inbox_text(&original, "id")?])
        },
        "TC_2338" => {
            let source = admin.create_source("IT-INBOX-FIRST")?;
            let reader = admin.as_reader("inbox_message:list")?;
            let body = reader.exercise(case, &[("source_system_id", &source)])?;
            expect_field(&body, "code", &json!("PERMISSION_DENIED"))?;
            expect_field(&admin.get(INBOX)?, "total", &json!(0))
        },
        "TC_598" | "TC_600" | "TC_608" | "TC_618" | "TC_2308" => {
            let body = admin.exercise(case, &[])?;
            expect_field(&body, "code", &json!("NOT_FOUND"))?;
            if matches!(case.id.as_str(), "TC_598" | "TC_2308") {
                expect_field(&admin.get(INBOX)?, "total", &json!(0))?;
            }
            Ok(())
        },
        "TC_599" | "TC_2339" => {
            let source = admin.create_source("IT-INBOX-FIRST")?;
            let original = admin.create_message(&source, &json!({}))?;
            let id = inbox_text(&original, "id")?;
            if case.id == "TC_2339" {
                let reader = admin.as_reader("inbox_message:list")?;
                let body = reader.exercise(case, &[("inbox_message_id", id)])?;
                return expect_field(&body, "code", &json!("PERMISSION_DENIED"));
            }
            let body = admin.exercise(case, &[("inbox_message_id", id)])?;
            expect_message(&body["data"], &source)?;
            expect_field(&body, "data", &original)
        },
        "TC_601" | "TC_603" | "TC_604" | "TC_2306" | "TC_2307" | "TC_2309" | "TC_2340" => {
            inbox_writeback(case, &admin)
        },
        "TC_606" | "TC_616" => {
            expect_field(&admin.exercise(case, &[])?, "code", &json!("DATA_SCOPE_CHANGED"))
        },
        "TC_2300" => inbox_filter_by_time(case, &admin),
        "TC_2301" => expect_field(&admin.exercise(case, &[])?, "code", &json!("INVALID_REQUEST")),
        "TC_2305" => {
            let first = admin.create_source("IT-INBOX-FIRST")?;
            let second = admin.create_source("IT-INBOX-SECOND")?;
            let original = admin.create_message(&first, &json!({}))?;
            let result = admin.exercise(case, &[("second_source_system_id", &second)])?;
            let message = &result["data"];
            let id = inbox_text(message, "id")?;
            if original["id"] == id {
                return Err("independent event was assigned the original message ID".into());
            }
            expect_field(message, "source_system_id", &json!(second))?;
            expect_field(message, "source_event_id", &original["source_event_id"])?;
            expect_field(message, "business_fact_key", &json!(format!("IT-SECOND-PAYMENT-{RUN_ID}")))?;
            expect_field(&admin.get(&format!("{INBOX}/{id}"))?, "source_system_id", &json!(second))?;
            expect_field(&admin.get(INBOX)?, "total", &json!(2))
        },
        "TC_2337" | "TC_2341" | "TC_2345" => {
            let reader = admin.as_reader("source_system:list")?;
            expect_field(&reader.exercise(case, &[])?, "code", &json!("PERMISSION_DENIED"))
        },
        _ => Err(format!("unknown integration-ops case {}", case.id).into()),
    }
}

fn inbox_writeback(case: &Case, admin: &AdminClient<'_>) -> Result<()> {
    let source = admin.create_source("IT-INBOX-FIRST")?;
    let original = admin.create_message(&source, &json!({"received_at": 1_700_000_000}))?;
    expect_field(&original, "version", &json!(1))?;
    expect_field(&original, "status", &json!("received"))?;
    let id = inbox_text(&original, "id")?.to_owned();
    let path = format!("{INBOX}/{id}");
    let tasks_path = format!("{ERROR_TASKS}?message_id={id}");
    let before_tasks = admin.get(&tasks_path)?;

    if case.id == "TC_2340" {
        let reader = admin.as_reader("inbox_message:detail")?;
        let body = reader.exercise(case, &[("inbox_message_id", &id)])?;
        expect_field(&body, "code", &json!("PERMISSION_DENIED"))?;
        return expect_field(&admin.get(&path)?, "status", &original["status"]);
    }
    let before = if case.id == "TC_604" {
        let processed =
            admin.post(&format!("{path}/result"), &json!({"version": 1, "outcome": "processed"}))?;
        if inbox_number(&processed, "version")? <= 1 {
            return Err("setup did not advance the inbox message version".into());
        }
        processed
    } else {
        original
    };
    let body = admin.exercise(case, &[("inbox_message_id", &id)])?;
    match case.id.as_str() {
        "TC_601" | "TC_2307" => {
            let updated = &body["data"];
            expect_field(updated, "status", &json!("processed"))?;
            let processed_at = inbox_number(updated, "processed_at")?;
            if case.id == "TC_2307" && processed_at != 1_700_000_150 {
                return Err(format!("expected requested processed_at, got {processed_at}").into());
            }
            if inbox_number(updated, "version")? <= inbox_number(&before, "version")? {
                return Err("writeback did not advance the inbox message version".into());
            }
            expect_field(&admin.get(&path)?, "status", &updated["status"])
        },
        "TC_603" | "TC_604" | "TC_2306" | "TC_2309" => {
            let code = if case.id == "TC_604" { "CONFLICT" } else { "INVALID_REQUEST" };
            expect_field(&body, "code", &json!(code))?;
            expect_field(&admin.get(&path)?, "status", &before["status"])?;
            expect_field(&admin.get(&path)?, "version", &before["version"])?;
            expect_field(&admin.get(&tasks_path)?, "items", &before_tasks["items"])
        },
        _ => Err(format!("unknown inbox writeback case {}", case.id).into()),
    }
}

fn inbox_filter_by_time(case: &Case, admin: &AdminClient<'_>) -> Result<()> {
    let source = admin.create_source("IT-INBOX-TIME")?;
    let mut expected = Vec::new();
    for (event, received_at, matches) in [
        ("IT-EVENT-LATER", 1_700_000_090, true),
        ("not-matching", 1_700_000_050, false),
        ("it-event-earlier", 1_700_000_010, true),
        ("IT-EVENT-OUTSIDE", 1_700_000_120, false),
    ] {
        let message = admin.create_message(
            &source,
            &json!({
                "source_event_id": event, "business_fact_key": event, "received_at": received_at
            }),
        )?;
        if matches {
            expected.push(inbox_text(&message, "id")?.to_owned());
        }
    }
    let response = admin.exercise(case, &[])?;
    expect_ids(items(&response["data"])?, &[&expected[1], &expected[0]])
}

fn expect_message(message: &Value, source_id: &str) -> Result<()> {
    inbox_text(message, "id")?;
    expect_field(message, "source_system_id", &json!(source_id))?;
    expect_field(message, "source_event_id", &json!(format!("IT-EVENT-{RUN_ID}")))?;
    expect_field(message, "business_fact_key", &json!(format!("IT-PAYMENT-{RUN_ID}")))?;
    expect_field(message, "status", &json!("received"))?;
    inbox_number(message, "version")?;
    inbox_number(message, "received_at")?;
    Ok(())
}

fn expect_ids(rows: &[Value], expected: &[&str]) -> Result<()> {
    let actual: Vec<&str> = rows.iter().map(|row| inbox_text(row, "id")).collect::<Result<_>>()?;
    if actual != expected {
        return Err(format!("expected inbox record IDs {expected:?}, got {actual:?}").into());
    }
    Ok(())
}

fn items(page: &Value) -> Result<&[Value]> {
    page["items"]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("expected a page of items, got {page}").into())
}

fn inbox_text<'a>(record: &'a Value, field: &str) -> Result<&'a str> {
    record[field]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("missing string {field} in {record}").into())
}

fn inbox_number(record: &Value, field: &str) -> Result<u64> {
    record[field]
        .as_u64()
        .filter(|&value| value > 0)
        .ok_or_else(|| format!("missing positive number {field} in {record}").into())
}

fn demo_master_data(case: &Case, session: &TestSession) -> Result<()> {
    let admin = AdminClient::login(session)?;
    match case.id.as_str() {
        "TC_456" => {
            let response = admin.exercise(case, &[])?;
            let status = &response["data"];
            expect_field(status, "enabled", &json!(false))?;
            for group in ["planned", "active", "removed"] {
                for category in ["unit", "brand", "category", "warehouse", "customer", "supplier", "product"]
                {
                    if !status[group][category].is_u64() {
                        return Err(
                            format!("expected unsigned demo count {group}.{category}, got {status}").into()
                        );
                    }
                }
            }
            Ok(())
        },
        "TC_459" | "TC_460" | "TC_463" | "TC_465" | "TC_2148" => {
            let before = admin.get(DEMO_DATA)?;
            expect_field(&before, "enabled", &json!(false))?;
            let paths: &[&str] = match case.id.as_str() {
                "TC_463" | "TC_465" => &[
                    "/admin/admins",
                    "/admin/procurement-responsibility-rules",
                    "/admin/finance-responsibility-rules",
                ],
                _ => &[],
            };
            let state_before = paths.iter().map(|path| admin.get(path)).collect::<Result<Vec<_>>>()?;
            let body = admin.exercise(case, &[])?;
            let code = if matches!(case.id.as_str(), "TC_460" | "TC_2148") {
                "REQUEST_FIELD_INVALID"
            } else {
                "PERMISSION_DENIED"
            };
            expect_field(&body, "code", &json!(code))?;
            if matches!(case.id.as_str(), "TC_460" | "TC_2148") && body["fieldErrors"]["cursor"].is_null() {
                return Err(format!("expected cursor field validation, got {body}").into());
            }
            if before != admin.get(DEMO_DATA)? {
                return Err("demo counts changed after a rejected command".into());
            }
            for (path, expected) in paths.iter().zip(state_before) {
                if expected != admin.get(path)? {
                    return Err(format!("{path} changed after a rejected demo command").into());
                }
            }
            Ok(())
        },
        "TC_2150" => {
            let reader = admin.as_reader("source_system:list")?;
            expect_field(&reader.exercise(case, &[])?, "code", &json!("PERMISSION_DENIED"))
        },
        _ => Err(format!("unknown demo master data case {}", case.id).into()),
    }
}

const INTEGRATION_OPS: &[(&str, &str)] = &[
    ("TC_594", "success=true，data.items 仅包含匹配来源且状态为 received 的消息，带分页信息"),
    (
        "TC_596",
        "success=true，在已登记来源下返回消息 ID、来源事件、事实键，status=received，received_at 有值",
    ),
    ("TC_597", "success=false，code=CONFLICT，前置该来源事件已经登记，消息记录数不增加"),
    ("TC_598", "success=false，code=NOT_FOUND，来源系统不存在，未登记消息"),
    ("TC_599", "success=true，data.id 与路径一致，返回来源事件、事实键、版本和接收时间"),
    ("TC_600", "success=false，code=NOT_FOUND，入站消息不存在"),
    (
        "TC_601",
        "success=true，前置消息版本为 1 且状态 received，data.status=processed，processed_at 有值，版本递增",
    ),
    ("TC_603", "success=false，code=INVALID_REQUEST，缺少错误分类，未回写或创建任务"),
    ("TC_604", "success=false，code=CONFLICT，前置消息当前版本大于 1，状态未被覆盖"),
    ("TC_606", "success=false，code=DATA_SCOPE_CHANGED，按第一页重新取得范围版本"),
    ("TC_608", "success=false，code=NOT_FOUND，使用全范围授权账号，错误任务不存在"),
    ("TC_616", "success=false，code=DATA_SCOPE_CHANGED，按第一页重新取得范围版本"),
    ("TC_618", "success=false，code=NOT_FOUND，使用全范围授权账号，对账差异不存在"),
    (
        "TC_2300",
        "success=true，预置区间内外消息和大小写不同的事件标识，只返回命中事件及时间区间且按接收时间升序",
    ),
    ("TC_2301", "success=false，code=INVALID_REQUEST，排序字段不在白名单"),
    ("TC_2302", "success=false，code=CONFLICT，前置已保存同一事实键且消息类型一致，惟一业务事实仅登记一次"),
    ("TC_2303", "success=true，未提供 received_at，返回的接收时间位于请求时间窗，source_sent_at 保留输入值"),
    ("TC_2304", "success=false，code=INVALID_REQUEST，fieldErrors.source_sent_at 说明发送时间必须大于 0"),
    ("TC_2305", "success=true，前置同事件 ID 已在其他来源使用且新来源存在，新消息 ID 和来源独立保存"),
    ("TC_2306", "success=false，code=INVALID_REQUEST，成功结果不能携带错误分类，消息和任务均不变"),
    ("TC_2307", "success=true，前置版本 1 的消息，data.processed_at=1700000150"),
    ("TC_2308", "success=false，code=NOT_FOUND，未写入结果"),
    (
        "TC_2309",
        "success=false，code=INVALID_REQUEST，前置消息版本为 1、操作者有回写权限但缺少有效内部组织，消息状态、错误任务和工作项均不变",
    ),
    (
        "TC_2337",
        "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 inbox_message:list，请求被拒绝",
    ),
    (
        "TC_2338",
        "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 inbox_message:register，未生成消息",
    ),
    (
        "TC_2339",
        "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 inbox_message:detail，请求被拒绝",
    ),
    (
        "TC_2340",
        "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 inbox_message:writeback，消息状态不变",
    ),
    (
        "TC_2341",
        "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 integration_error_task:list，请求被拒绝",
    ),
    (
        "TC_2345",
        "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 reconciliation_difference:list，请求被拒绝",
    ),
];

const DEMO_CASES: &[(&str, &str)] = &[
    ("TC_456", "success=true，演示开关关闭，data.enabled=false，仍返回计划和现有计数"),
    ("TC_459", "success=false，code=PERMISSION_DENIED，演示功能关闭，未产生演示数据"),
    ("TC_460", "success=false，code=REQUEST_FIELD_INVALID，cursor 必须为无符号整数"),
    ("TC_463", "success=false，code=PERMISSION_DENIED，演示开关关闭，账号和规则未写入"),
    (
        "TC_465",
        "success=false，code=PERMISSION_DENIED，使用独立临时数据库，演示开关关闭，现有文档计数保持不变",
    ),
    ("TC_2148", "success=false，code=REQUEST_FIELD_INVALID，cursor 超出类型上限，未开始生成"),
    (
        "TC_2150",
        "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 demo_master_data:read，请求被拒绝",
    ),
];
