//! Rust implementations of the first access-control catalog cases.

use std::error::Error;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, header};
use erp_it::access_control_catalog::supports;
use erp_it::catalog::Case;
use serde_json::{Value, json};
use tower::ServiceExt;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;
const ABSENT_FIXTURE_ID: &str = "00000000000040008000000000000001";

pub async fn run_with_fixture(case: &Case, router: &Router, admin_password: &str) -> Result<()> {
    if !supports(case) {
        return Err(format!("{} has no access-control implementation", case.id).into());
    }
    if !case.payload.is_empty() {
        return Err("these access-control cases require an empty request body".into());
    }
    let implemented_result = match case.id.as_str() {
        "TC_001" => {
            "success=true，data 返回当前 items、retired_items、可配置业务 businesses 和 policy_version"
        },
        "TC_002" => "success=false，code=PERMISSION_DENIED，使用已登录但无人员范围查看权限的账号",
        "TC_006" => {
            "success=true，data 返回 version、units、memberships、people、roles、scope_version 和 organization_version"
        },
        "TC_1599" => "success=true，data.total=0，data.items=[]",
        _ => {
            "省略 Authorization 和正文。success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，retryable=false，data=null。"
        },
    };
    if case.expected_result != implemented_result {
        return Err(format!("{} changed expected_result; review its Rust assertions", case.id).into());
    }

    match case.id.as_str() {
        "TC_001" | "TC_002" => person_scope(case, router, admin_password).await,
        "TC_006" | "TC_1599" => read_management_data(case, router, admin_password).await,
        _ => missing_identity(case, router).await,
    }
}

/// Exercise route authentication before any request extraction or business handler.
async fn missing_identity(case: &Case, router: &Router) -> Result<()> {
    let path = bind_path(&case.url, ABSENT_FIXTURE_ID)?;
    let actual = request(router, &case.method, &path, None, None, case.expected_status).await?;

    for (field, expected) in [
        ("success", json!(false)),
        ("code", json!("UNAUTHENTICATED")),
        ("errorMessage", json!("登录状态已失效，请重新登录")),
        ("retryable", json!(false)),
        ("data", Value::Null),
    ] {
        expect_field(&actual, field, &expected)?;
    }
    Ok(())
}

/// Log in through the same route as an ERP operator and read the production registry.
async fn person_scope(case: &Case, router: &Router, admin_password: &str) -> Result<()> {
    let admin = login(router, "admin", admin_password).await?;
    let admins = request(router, "GET", "/admin/admins", Some(&admin), None, 200).await?;
    let managed_id = admins["data"]
        .as_array()
        .and_then(|accounts| accounts.iter().find(|entry| entry["account"] == "admin"))
        .and_then(|account| account["id"].as_str())
        .filter(|id| id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
        .ok_or("ERP fixture's bootstrap account is missing from the administrator list")?;
    let path = bind_path(&case.url, managed_id)?;

    if case.id == "TC_001" {
        let response = request(router, &case.method, &path, Some(&admin), None, case.expected_status).await?;
        expect_field(&response, "success", &json!(true))?;
        let scope = &response["data"];
        if !scope["items"].is_array()
            || !scope["retired_items"].is_array()
            || !scope["businesses"].is_array()
            || !scope["policy_version"].is_u64()
        {
            return Err(
                "person data scope must include all three arrays and an unsigned policy version".into()
            );
        }
        return Ok(());
    }

    let role = request(
        router,
        "POST",
        "/admin/roles",
        Some(&admin),
        Some(&json!({
            "name": "ERP IT 无人员范围查看资格",
            "permissions": [],
        })),
        200,
    )
    .await?;
    let role_id = role["data"].as_str().ok_or("creating the restricted role did not return its ID")?;
    let account = "erp-it-person-scope-denied";
    request(
        router,
        "POST",
        "/admin/admins",
        Some(&admin),
        Some(&json!({
            "account": account,
            "name": "ERP IT 人员范围受限账号",
            "password": admin_password,
            "role_ids": [role_id],
        })),
        200,
    )
    .await?;
    let viewer = login(router, account, admin_password).await?;
    let response = request(router, &case.method, &path, Some(&viewer), None, case.expected_status).await?;
    expect_field(&response, "success", &json!(false))?;
    expect_field(&response, "code", &json!("PERMISSION_DENIED"))
}

async fn read_management_data(case: &Case, router: &Router, admin_password: &str) -> Result<()> {
    let admin = login(router, "admin", admin_password).await?;
    let path = bind_path(&case.url, ABSENT_FIXTURE_ID)?;
    let response = request(router, &case.method, &path, Some(&admin), None, case.expected_status).await?;
    expect_field(&response, "success", &json!(true))?;
    let data = &response["data"];

    if case.id == "TC_1599" {
        expect_field(data, "total", &json!(0))?;
        return expect_field(data, "items", &json!([]));
    }

    for field in ["units", "memberships", "people", "roles"] {
        if !data[field].is_array() {
            return Err(format!("expected organization response field {field} to be an array").into());
        }
    }
    if !data["version"].is_u64()
        || data["organization_version"] != data["version"]
        || data["scope_version"].as_str().is_none_or(str::is_empty)
    {
        return Err("organization response must contain its configuration and scope versions".into());
    }
    Ok(())
}

async fn login(router: &Router, account: &str, password: &str) -> Result<String> {
    let response = request(
        router,
        "POST",
        "/login",
        None,
        Some(&json!({
            "account": account,
            "account_kind": "admin",
            "password": password,
        })),
        200,
    )
    .await?;
    response["data"]["token"]
        .as_str()
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "ERP fixture login did not return a token".into())
}

fn bind_path(template: &str, managed_id: &str) -> Result<String> {
    let path = template
        .replace("${managed_account_id}", managed_id)
        .replace("${sales_account_id}", ABSENT_FIXTURE_ID)
        .replace("${unqualified_account_id}", ABSENT_FIXTURE_ID)
        .replace("${missing_audit_event_id}", ABSENT_FIXTURE_ID);
    if !path.starts_with("/admin/")
        || path.contains("${")
        || path.bytes().any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
    {
        return Err("access-control cases require a bound management route".into());
    }
    Ok(path)
}

async fn request(
    router: &Router,
    method: &str,
    path: &str,
    bearer: Option<&str>,
    payload: Option<&Value>,
    expected_status: u16,
) -> Result<Value> {
    let peer = SocketAddr::from(([127, 0, 0, 1], 49152));
    let mut request = Request::builder().method(method).uri(path).extension(ConnectInfo(peer));
    if let Some(token) = bearer {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = match payload {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(serde_json::to_vec(body)?)
        },
        None => Body::empty(),
    };
    let request = request.body(body)?;
    let response = tokio::time::timeout(REQUEST_TIMEOUT, router.clone().oneshot(request)).await??;
    if response.status().as_u16() != expected_status {
        return Err(format!(
            "{method} {path}: expected HTTP {expected_status}, received {}",
            response.status()
        )
        .into());
    }
    let bytes =
        tokio::time::timeout(REQUEST_TIMEOUT, to_bytes(response.into_body(), RESPONSE_LIMIT)).await??;
    let actual = serde_json::from_slice(&bytes)?;
    expect_field(&actual, "status", &json!(expected_status))?;
    Ok(actual)
}

fn expect_field(body: &Value, field: &str, expected: &Value) -> Result<()> {
    if body.get(field) != Some(expected) {
        return Err(format!("expected response field {field} to equal {expected}").into());
    }
    Ok(())
}
