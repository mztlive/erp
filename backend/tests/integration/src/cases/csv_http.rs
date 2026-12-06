//! Runs HTTP contracts directly from the CSV when their inputs can be built in a clean lease.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::{HttpResponse, TestSession};
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

const NO_CREDENTIALS_CONTRACT: &str = "省略 Authorization 和正文。success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，retryable=false，data=null。";
const QUERY_ERROR_MESSAGE: &str = "查询条件格式不正确";

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Coverage {
    Contract,
    Request,
    Blocked,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Credentials {
    None,
    Admin,
}

pub struct HttpCase<'a> {
    case: &'a Case,
    credentials: Credentials,
    assertions: Vec<Assertion<'a>>,
    no_credentials_contract: bool,
    coverage: Coverage,
}

enum Assertion<'a> {
    Equal(&'a str, Value),
    FieldError(&'a str),
    QueryMessage,
    AuthenticationMessage,
    ReauthenticateMessage,
}

impl<'a> HttpCase<'a> {
    pub fn prepare(case: &'a Case) -> std::result::Result<Self, String> {
        let no_credentials_contract = is_no_credentials_case(case);
        if !no_credentials_contract && matches!(case.expected_status, 401 | 403) && case.url != "/login" {
            return Err("requires the scenario's authentication or permission fixture".into());
        }
        if matches!(case.expected_status, 429 | 500 | 503) {
            return Err("requires a rate-limit or dependency fixture".into());
        }
        let credentials = match case.url.split(['/', '?']).nth(1) {
            _ if no_credentials_contract || matches!(case.url.as_str(), "/login" | "/health" | "/ready") => {
                Credentials::None
            },
            Some("admin" | "account") => Credentials::Admin,
            Some("public" | "callbacks") => Credentials::None,
            Some("supplier-portal") => return Err("requires a supplier portal account or session".into()),
            _ if case.module == "worker_scheduler" => {
                return Err("requires the worker scheduler router".into());
            },
            _ => return Err("requires an explicit router or header fixture".into()),
        };

        let placeholders: BTreeSet<&str> = template_keys(&case.url)
            .chain(template_keys(&case.payload))
            .filter(|&key| !no_credentials_contract && binding(case, key, Some("")).is_none())
            .collect();
        if !placeholders.is_empty() {
            return Err(format!(
                "missing fixtures for {}",
                placeholders.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        if case.payload.contains("\"multipart\"") {
            return Err("requires a multipart request with document fixtures".into());
        }

        let (assertions, complete_text) = assertions(case);
        let parser_rejection = matches!(case.expected_status, 400 | 422)
            && assertions.iter().any(|assertion| matches!(assertion,
                Assertion::Equal("code", value) if value == "QUERY_INVALID" || value == "REQUEST_FIELD_INVALID"))
            && credentials == Credentials::Admin
            && !case.url.contains("${")
            && !case.payload.contains("${");
        let response_only_read = case.method == "GET"
            && case.expected_status == 200
            && credentials == Credentials::Admin
            && !case.url.contains("${")
            && assertions.iter().any(|assertion| {
                matches!(assertion,
                Assertion::Equal(field, _) if field.starts_with("data."))
            });
        let absent_record_read = case.method == "GET"
            && case.expected_status == 404
            && credentials == Credentials::Admin
            && template_keys(&case.url).all(|key| key.starts_with("missing_"))
            && case.url.contains("${missing_")
            && assertions.iter().any(|assertion| {
                matches!(assertion,
                Assertion::Equal("code", value) if value == "NOT_FOUND")
            });
        let coverage = if no_credentials_contract
            || ((parser_rejection || response_only_read || absent_record_read) && complete_text)
        {
            Coverage::Contract
        } else {
            Coverage::Request
        };
        Ok(Self { case, credentials, assertions, no_credentials_contract, coverage })
    }

    pub fn coverage(&self) -> Coverage {
        self.coverage
    }

    pub fn execute(&self, session: &TestSession) -> Result<()> {
        let case = self.case;
        let path = encode_uri(&render(&case.url, |key| self.bind(key, session))?);
        let payload = if case.payload.is_empty() {
            None
        } else if case.payload == "${oversized_login_json}" || case.payload == "${oversized_password_json}" {
            Some(format!(r#"{{"padding":"{}"}}"#, "x".repeat(4096)))
        } else {
            Some(render(&case.payload, |key| self.bind(key, session))?)
        };
        let token = match self.credentials {
            Credentials::None => None,
            Credentials::Admin => Some(format!("Bearer {}", session.login_admin()?)),
        };
        let mut headers = Vec::new();
        if let Some(token) = &token {
            headers.push(("authorization", token.as_str()));
        }
        if payload.is_some() {
            headers.push(("content-type", "application/json"));
        }
        let response = session.send(&case.method, &path, &headers, payload.as_deref().map(str::as_bytes))?;
        self.check_response(&path, &response)
    }

    fn check_response(&self, path: &str, response: &HttpResponse) -> Result<()> {
        response.expect_status(&self.case.method, path, self.case.expected_status)?;
        if !self.assertions.is_empty() {
            let body = response.json()?;
            expect_field(&body, "status", &json!(self.case.expected_status))?;
            for assertion in &self.assertions {
                assertion.evaluate(&body)?;
            }
        }
        Ok(())
    }

    fn bind(&self, key: &str, session: &TestSession) -> Option<String> {
        if self.no_credentials_contract {
            // Authentication happens before the path arguments are read.
            return Some(ABSENT_FIXTURE_ID.to_owned());
        }
        binding(self.case, key, Some(session.admin_password()))
    }
}

pub fn coverage(case: &Case) -> Coverage {
    HttpCase::prepare(case).map_or(Coverage::Blocked, |test| test.coverage())
}

fn is_no_credentials_case(case: &Case) -> bool {
    case.expected_status == 401
        && case.payload.is_empty()
        && (case.expected_result == NO_CREDENTIALS_CONTRACT
            || matches!(
                (case.id.as_str(), case.expected_result.as_str()),
                (
                    "TC_186",
                    "省略 Authorization 请求头，success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null"
                ) | ("TC_1267", "success=false，code=UNAUTHENTICATED，请求不携带后台登录令牌")
                    | (
                        "TC_1434",
                        "success=false，code=UNAUTHENTICATED，请求不带 Authorization。提示重新登录"
                    )
            ))
}

fn assertions(case: &Case) -> (Vec<Assertion<'_>>, bool) {
    let mut checks = Vec::new();
    let mut complete_text = true;
    for clause in
        case.expected_result.split(['，', '；', '。', '、']).map(str::trim).filter(|s| !s.is_empty())
    {
        let field_error = clause
            .strip_prefix("fieldErrors 包含 ")
            .or_else(|| clause.strip_prefix("fieldErrors.")?.strip_suffix(" 有字段提示"));
        if let Some(field) = field_error.filter(|field| field.split('.').all(is_field)) {
            checks.push(Assertion::FieldError(field));
        } else if matches!(
            clause,
            "提示查询条件格式不正确"
                | "查询条件格式不正确"
                | "提示查询参数格式错误"
                | "提示查询参数错误"
                | "返回查询参数格式错误"
                | "返回查询参数错误"
                | "提示 page 格式错误"
        ) || query_rejection_reason(case, clause)
        {
            checks.push(Assertion::QueryMessage);
        } else if clause == "errorMessage=登录状态已失效" {
            checks.push(Assertion::AuthenticationMessage);
        } else if clause == "提示重新登录" {
            checks.push(Assertion::ReauthenticateMessage);
        } else if let Some((key, value)) =
            clause.split_once('=').and_then(|(key, value)| literal_equality(key, value))
        {
            checks.push(Assertion::Equal(key, value));
        } else {
            complete_text = false;
        }
    }
    (checks, complete_text)
}

fn query_rejection_reason(case: &Case, clause: &str) -> bool {
    if case.expected_status != 400 || !case.expected_result.contains("code=QUERY_INVALID") {
        return false;
    }
    let query = case.url.split_once('?').map_or("", |(_, query)| query);
    let params: Vec<(&str, &str)> = query.split('&').filter_map(|param| param.split_once('=')).collect();
    if let Some(required) = clause
        .strip_suffix(" 为必填查询参数")
        .or_else(|| clause.strip_suffix(" 为必填参数"))
        .or_else(|| clause.strip_prefix("缺少 "))
    {
        return is_field(required) && params.iter().all(|(name, _)| *name != required);
    }
    match clause {
        "页码应为无符号整数" | "页码字段不合法" => {
            params.iter().any(|&(key, value)| key == "page" && value.parse::<u64>().is_err())
        },
        "ids 不允许显式空值" => params.contains(&("ids", "")),
        "显式空 owner_user_ids 不能被解释为查询所有人员" => {
            params.contains(&("owner_user_ids", ""))
        },
        "created_before 必须是 Unix 秒整数" => {
            params.iter().any(|&(key, value)| key == "created_before" && value.parse::<i64>().is_err())
        },
        "active_only 必须为布尔值" => {
            params.iter().any(|&(key, value)| key == "active_only" && value.parse::<bool>().is_err())
        },
        "document_type 无法解析" => params.contains(&("document_type", "unknown")),
        "不识别该 message_type" => params.contains(&("message_type", "UNKNOWN")),
        "closed 不是任务筛选值" => params.contains(&("task_status", "closed")),
        _ => false,
    }
}

fn literal_equality<'a>(key: &'a str, value: &str) -> Option<(&'a str, Value)> {
    if !matches!(key, "status" | "success" | "code" | "retryable" | "errorMessage" | "data")
        && !key.strip_prefix("data.").is_some_and(|path| path.split('.').all(is_field))
    {
        return None;
    }
    let parsed =
        serde_json::from_str(value).ok().or_else(|| is_uppercase_code(value).then(|| json!(value)))?;
    Some((key, parsed))
}

fn is_field(field: &str) -> bool {
    !field.is_empty() && field.bytes().all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
}

fn is_uppercase_code(text: &str) -> bool {
    text.starts_with(|ch: char| ch.is_ascii_uppercase())
        && text.bytes().all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == b'_')
}

impl Assertion<'_> {
    fn evaluate(&self, body: &Value) -> Result<()> {
        match self {
            Self::Equal(field, expected) => {
                let actual = field.split('.').try_fold(body, |current, part| current.get(part));
                if actual != Some(expected) {
                    return Err(format!("expected {field} == {expected}, got {actual:?}").into());
                }
            },
            Self::FieldError(field) => {
                if !body["fieldErrors"].get(*field).and_then(Value::as_str).is_some_and(|s| !s.is_empty()) {
                    return Err(format!(
                        "expected fieldErrors to include {field}, got {}",
                        body["fieldErrors"]
                    )
                    .into());
                }
            },
            Self::QueryMessage => {
                if !body["errorMessage"].as_str().is_some_and(|msg| msg.contains(QUERY_ERROR_MESSAGE)) {
                    return Err(
                        format!("expected a query-format message, got {}", body["errorMessage"]).into()
                    );
                }
            },
            Self::AuthenticationMessage => {
                expect_field(body, "errorMessage", &json!("登录状态已失效，请重新登录"))?;
            },
            Self::ReauthenticateMessage => {
                if !body["errorMessage"].as_str().is_some_and(|msg| msg.contains("重新登录")) {
                    return Err(
                        format!("expected a reauthentication message, got {}", body["errorMessage"]).into()
                    );
                }
            },
        }
        Ok(())
    }
}

fn binding(case: &Case, key: &str, admin_password: Option<&str>) -> Option<String> {
    match key {
        "run_id" => Some(case.id.to_ascii_lowercase()),
        "request_id" | "request_key" | "idempotency_key" | "operation_key" | "command_key"
        | "operation_id" => {
            let id = case.id.strip_prefix("TC_")?.parse::<u64>().ok()?;
            Some(format!("00000000-0000-4000-8000-{id:012x}"))
        },
        "admin_account" => Some("admin".into()),
        "upper_admin_account" => Some("ADMIN".into()),
        "missing_admin_account" => Some("erp-it-absent-admin".into()),
        "admin_password" => admin_password.map(str::to_owned),
        "new_admin_password" => Some("erp-it-Changed-2026".into()),
        "oversized_login_json" | "oversized_password_json" => Some(String::new()),
        _ if key.starts_with("missing_") && matches!(case.expected_status, 404 | 400 | 422) => {
            Some(ABSENT_FIXTURE_ID.into())
        },
        _ => None,
    }
}

fn template_keys(template: &str) -> impl Iterator<Item = &str> {
    template.split("${").skip(1).filter_map(|tail| tail.split_once('}').map(|(key, _)| key))
}

fn render(template: &str, bind: impl Fn(&str) -> Option<String>) -> Result<String> {
    let mut remaining = template;
    let mut rendered = String::with_capacity(template.len());
    while let Some((prefix, tail)) = remaining.split_once("${") {
        let (key, suffix) = tail.split_once('}').ok_or("unterminated fixture placeholder")?;
        let value = bind(key).ok_or_else(|| format!("fixture {key} unavailable"))?;
        rendered.push_str(prefix);
        rendered.push_str(&value);
        remaining = suffix;
    }
    rendered.push_str(remaining);
    Ok(rendered)
}

fn encode_uri(path: &str) -> String {
    let mut encoded = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii() {
            encoded.push(char::from(byte));
        } else {
            write!(encoded, "%{byte:02X}").expect("writing to String is infallible");
        }
    }
    encoded
}
