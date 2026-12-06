//! Rust implementations of the first access-control catalog cases.

use std::error::Error;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, header};
use erp_it::access_control_assertions::{expect_field, verify_managed_scope};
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
        "TC_001" => managed_person_scope(case, router, admin_password).await,
        "TC_002" => denied_person_scope(case, router, admin_password).await,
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

async fn managed_person_scope(case: &Case, router: &Router, password: &str) -> Result<()> {
    let admin = login(router, "admin", password).await?;
    let account = "erp-it-managed-person";
    provision_account(router, &admin, password, account, "ERP IT 工作项范围", &["work_item:manage"]).await?;
    let target_id = account_id(router, &admin, account).await?;
    let setup_path = format!("/admin/person-data-scopes/{target_id}");
    let before = request(router, "GET", &setup_path, Some(&admin), None, 200).await?;
    let version = before["data"]["policy_version"].as_u64().ok_or("missing fixture policy version")?;
    let term = json!({
        "scope_type": "organization",
        "target_dimension": "internal_org",
        "target_mode": "own_org",
        "include_descendants": false,
        "scope_targets": [],
    });
    let saved = request(
        router,
        "PUT",
        &setup_path,
        Some(&admin),
        Some(&json!({
            "resource": "work_item",
            "actions": ["manage"],
            "grants": [{"actions": ["manage"], "terms": [term]}],
            "expected_policy_version": version,
        })),
        200,
    )
    .await?;
    expect_field(&saved, "success", &json!(true))?;

    let path = bind_path(&case.url, &target_id)?;
    let response = request(router, &case.method, &path, Some(&admin), None, case.expected_status).await?;
    expect_field(&response, "success", &json!(true))?;
    verify_managed_scope(&response["data"], &target_id, &term, version)
}

async fn denied_person_scope(case: &Case, router: &Router, password: &str) -> Result<()> {
    let admin = login(router, "admin", password).await?;
    let target_id = account_id(router, &admin, "admin").await?;
    let account = "erp-it-person-scope-denied";
    provision_account(router, &admin, password, account, "ERP IT 无人员范围查看资格", &[]).await?;
    let viewer = login(router, account, password).await?;
    let path = bind_path(&case.url, &target_id)?;
    let response = request(router, &case.method, &path, Some(&viewer), None, case.expected_status).await?;
    expect_field(&response, "success", &json!(false))?;
    expect_field(&response, "code", &json!("PERMISSION_DENIED"))
}

async fn account_id(router: &Router, admin: &str, account: &str) -> Result<String> {
    let admins = request(router, "GET", "/admin/admins", Some(admin), None, 200).await?;
    admins["data"]
        .as_array()
        .and_then(|accounts| accounts.iter().find(|entry| entry["account"] == account))
        .and_then(|entry| entry["id"].as_str())
        .filter(|id| {
            !id.is_empty()
                && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
        .map(str::to_owned)
        .ok_or_else(|| format!("missing ID for fixture account {account}").into())
}

async fn provision_account(
    router: &Router,
    admin: &str,
    password: &str,
    account: &str,
    name: &str,
    permissions: &[&str],
) -> Result<()> {
    let role = request(
        router,
        "POST",
        "/admin/roles",
        Some(admin),
        Some(&json!({"name": name, "permissions": permissions})),
        200,
    )
    .await?;
    let role_id = role["data"].as_str().ok_or("creating the fixture role did not return its ID")?;
    let response = request(
        router,
        "POST",
        "/admin/admins",
        Some(admin),
        Some(&json!({"account": account, "name": name, "password": password, "role_ids": [role_id]})),
        200,
    )
    .await?;
    expect_field(&response, "success", &json!(true))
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
