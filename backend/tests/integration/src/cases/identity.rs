//! 身份与平台 API 的验收场景。每条用例使用独占租约，通过真实 HTTP 建立前置状态并回读。

mod access_history;
mod accounts;
mod approval_scopes;
mod approvals;
mod assignment;
mod authentication;
mod billing;
mod boundaries;
mod companies;
mod copies;
mod definitions;
mod directory;
mod exceptions;
mod exports;
mod file_task_remaining;
mod fulfillment_queue;
mod grants;
mod materials;
mod organization;
mod platform;
mod platform_remaining;
mod policy;
mod previews;
mod quote_files;
mod registration;
mod report_files;
mod roles;
mod scope;
mod supply_files;
mod tasks;
mod transfers;
mod work_items;

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

const TEST_ACCOUNT: &str = "erp-it-account";
const TEST_PASSWORD: &str = "CasePass-2026";
const ROLE_NAME: &str = "集成测试预置角色";
const ACCOUNT_NAME: &str = "集成测试预置账号";

pub fn cases() -> Vec<RegisteredCase> {
    let mut cases = registration::cases();
    cases.extend(access_history::cases());
    cases.extend(platform_remaining::cases());
    cases.extend(file_task_remaining::cases());
    cases
}

fn exercise(case: &Case, session: &TestSession, token: Option<&str>, vars: &[(&str, &str)]) -> Result<Value> {
    let path = bind_template(&case.url, vars)?;
    let payload = match case.payload.is_empty() {
        true => None,
        false => Some(serde_json::from_str(&bind_template(&case.payload, vars)?)?),
    };
    session.request(&case.method, &path, token, payload.as_ref(), case.expected_status)
}

fn ok(body: &Value) -> Result<()> {
    expect_field(body, "success", &json!(true))
}

fn failed(body: &Value, code: &str) -> Result<()> {
    expect_field(body, "success", &json!(false))?;
    expect_field(body, "code", &json!(code))
}

fn invalid_field(body: &Value, code: &str, field: &str) -> Result<()> {
    failed(body, code)?;
    if body["fieldErrors"][field].is_null() {
        return Err(format!("expected fieldErrors to include {field}, got {}", body["fieldErrors"]).into());
    }
    Ok(())
}

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str> {
    value[field]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("missing nonempty string field {field}").into())
}

fn array<'a>(value: &'a Value, field: &str) -> Result<&'a [Value]> {
    value[field].as_array().map(Vec::as_slice).ok_or_else(|| format!("expected array field {field}").into())
}

fn find<'a>(values: &'a [Value], field: &str, expected: &str) -> Result<&'a Value> {
    values
        .iter()
        .find(|value| value[field] == expected)
        .ok_or_else(|| format!("missing entry with {field}={expected}").into())
}

fn ensure(condition: bool, message: &str) -> Result<()> {
    if condition { Ok(()) } else { Err(message.to_owned().into()) }
}

fn create_role(
    session: &TestSession,
    admin: &str,
    name: &str,
    permissions: &[&str],
    workbenches: &[&str],
) -> Result<String> {
    let response = session.request(
        "POST",
        "/admin/roles",
        Some(admin),
        Some(&json!({"name": name, "permissions": permissions, "workbenches": workbenches})),
        200,
    )?;
    ok(&response)?;
    Ok(text(&response, "data")?.to_owned())
}

fn create_account(
    session: &TestSession,
    admin: &str,
    account: &str,
    password: &str,
    role: &str,
) -> Result<String> {
    let response = session.request(
        "POST",
        "/admin/admins",
        Some(admin),
        Some(&json!({"account": account, "password": password, "name": ACCOUNT_NAME, "role_ids": [role]})),
        200,
    )?;
    ok(&response)?;
    let accounts = get_array(session, admin, "/admin/admins")?;
    Ok(text(find(&accounts, "account", account)?, "id")?.to_owned())
}

fn provision(
    session: &TestSession,
    admin: &str,
    account: &str,
    password: &str,
    permissions: &[&str],
    workbenches: &[&str],
) -> Result<(String, String)> {
    let role = create_role(session, admin, ROLE_NAME, permissions, workbenches)?;
    let id = create_account(session, admin, account, password, &role)?;
    Ok((id, role))
}

fn get_array(session: &TestSession, token: &str, path: &str) -> Result<Vec<Value>> {
    let response = session.request("GET", path, Some(token), None, 200)?;
    ok(&response)?;
    Ok(array(&response, "data")?.to_vec())
}

fn get_data(session: &TestSession, token: &str, path: &str) -> Result<Value> {
    let response = session.request("GET", path, Some(token), None, 200)?;
    ok(&response)?;
    Ok(response["data"].clone())
}

fn audit_items(session: &TestSession, admin: &str, query: &str) -> Result<Vec<Value>> {
    let page = get_data(session, admin, &format!("/admin/audit-logs?{query}"))?;
    Ok(array(&page, "items")?.to_vec())
}
