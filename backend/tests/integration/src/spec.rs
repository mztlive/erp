//! 声明式 HTTP 规则引擎与类型化 Rust 场景统一注册模型。

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;

pub const ABSENT_FIXTURE_ID: &str = "00000000000040008000000000000001";

#[derive(Clone, Copy, Debug)]
pub enum AuthSpec {
    /// 不携带 `Authorization` 请求头。
    Anonymous,
    /// 使用槽位预置的 `admin` 超级管理员登录态。
    Admin,
}

/// 基于 RFC 6901 JSON Pointer（如 `"/data/total"`）的结构化响应断言。
#[derive(Clone, Debug)]
pub enum Check {
    Eq(&'static str, Value),
    IsArray(&'static str),
    IsU64(&'static str),
    NonEmptyStr(&'static str),
    PointersEq(&'static str, &'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct DeclarativeSpec {
    pub auth: AuthSpec,
    pub vars: &'static [(&'static str, &'static str)],
    pub checks: &'static [Check],
}

pub type ScenarioFn = fn(&Case, &TestSession) -> Result<()>;

#[derive(Clone, Copy)]
pub enum CaseHandler {
    Declarative(DeclarativeSpec),
    Scenario(ScenarioFn),
}

#[derive(Clone, Copy)]
pub struct RegisteredCase {
    pub id: &'static str,
    pub module: &'static str,
    pub expected_contract: &'static str,
    pub handler: CaseHandler,
}

const DEFAULT_VARS: &[(&str, &str)] = &[
    ("managed_account_id", ABSENT_FIXTURE_ID),
    ("sales_account_id", ABSENT_FIXTURE_ID),
    ("unqualified_account_id", ABSENT_FIXTURE_ID),
    ("missing_audit_event_id", ABSENT_FIXTURE_ID),
];

/// 在执行前双向校验已注册用例与 CSV 目录一致，防止用例删除、串模块或 `expected_result` 漂移。
pub fn validate_registry<'a>(
    catalog: &[Case],
    registry: &'a [RegisteredCase],
) -> std::result::Result<HashMap<&'a str, &'a RegisteredCase>, String> {
    let by_id: HashMap<&str, &Case> = catalog.iter().map(|case| (case.id.as_str(), case)).collect();
    let mut seen = HashSet::new();
    let mut indexed = HashMap::with_capacity(registry.len());

    for entry in registry {
        if !seen.insert(entry.id) {
            return Err(format!("duplicate Rust registration for case {}", entry.id));
        }
        let Some(case) = by_id.get(entry.id) else {
            return Err(format!("registered case {} is missing from {}.csv", entry.id, entry.module));
        };
        if case.module != entry.module {
            return Err(format!(
                "registered case {} belongs to {}.csv, expected {}.csv",
                entry.id, case.module, entry.module
            ));
        }
        if case.expected_result != entry.expected_contract {
            return Err(format!(
                "{} changed expected_result in {}.csv; review and update its Rust contract",
                entry.id, entry.module
            ));
        }
        indexed.insert(entry.id, entry);
    }
    Ok(indexed)
}

pub fn execute_case(case: &Case, entry: &RegisteredCase, session: &TestSession) -> Result<()> {
    if case.expected_result != entry.expected_contract {
        return Err(format!("{} changed expected_result; review its Rust contract", case.id).into());
    }
    match entry.handler {
        CaseHandler::Declarative(spec) => run_declarative(case, &spec, session),
        CaseHandler::Scenario(scenario) => scenario(case, session),
    }
}

fn run_declarative(case: &Case, spec: &DeclarativeSpec, session: &TestSession) -> Result<()> {
    let token = match spec.auth {
        AuthSpec::Anonymous => None,
        AuthSpec::Admin => Some(session.login_admin()?),
    };
    let path = bind_template(&case.url, spec.vars)?;
    let payload = if case.payload.is_empty() {
        None
    } else {
        let bound = bind_template(&case.payload, spec.vars)?;
        Some(serde_json::from_str::<Value>(&bound)?)
    };

    let body =
        session.request(&case.method, &path, token.as_deref(), payload.as_ref(), case.expected_status)?;
    for check in spec.checks {
        evaluate_check(&body, check)?;
    }
    Ok(())
}

pub fn bind_template(template: &str, overrides: &[(&str, &str)]) -> Result<String> {
    let mut rendered = template.to_owned();
    for &(key, value) in overrides.iter().chain(DEFAULT_VARS.iter()) {
        let placeholder = format!("${{{key}}}");
        if rendered.contains(&placeholder) {
            rendered = rendered.replace(&placeholder, value);
        }
    }
    if rendered.contains("${") {
        return Err(format!("unbound template variable in {rendered:?}").into());
    }
    Ok(rendered)
}

pub fn evaluate_check(body: &Value, check: &Check) -> Result<()> {
    match check {
        Check::Eq(pointer, expected) => {
            let actual = body.pointer(pointer).unwrap_or(&Value::Null);
            if actual != expected {
                return Err(format!("expected {pointer} == {expected}, got {actual}").into());
            }
        },
        Check::IsArray(pointer) => {
            if !body.pointer(pointer).is_some_and(Value::is_array) {
                return Err(format!("expected {pointer} to be a JSON array").into());
            }
        },
        Check::IsU64(pointer) => {
            if !body.pointer(pointer).is_some_and(Value::is_u64) {
                return Err(format!("expected {pointer} to be an unsigned integer").into());
            }
        },
        Check::NonEmptyStr(pointer) => {
            if !body.pointer(pointer).and_then(Value::as_str).is_some_and(|s| !s.is_empty()) {
                return Err(format!("expected {pointer} to be a non-empty string").into());
            }
        },
        Check::PointersEq(left, right) => {
            let lhs = body.pointer(left);
            let rhs = body.pointer(right);
            if lhs.is_none() || lhs != rhs {
                return Err(format!("expected {left} ({lhs:?}) to equal {right} ({rhs:?})").into());
            }
        },
    }
    Ok(())
}

pub fn expect_field(body: &Value, field: &str, expected: &Value) -> Result<()> {
    if body.get(field) != Some(expected) {
        return Err(format!(
            "expected response field {field} to equal {expected}, got {:?}",
            body.get(field)
        )
        .into());
    }
    Ok(())
}
