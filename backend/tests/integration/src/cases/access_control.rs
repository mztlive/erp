//! 访问控制（`access_control.csv`）首批 28 条试点用例：
//! - 26 条常规契约用例由声明式规则表直接驱动（24 条未登录鉴权边界 + `TC_006` 组织树 + `TC_1599` 空审计查询）；
//! - 2 条多步状态化场景（`TC_001` 保存并回读人员范围、`TC_002` 无权限账号拒绝读取）使用类型化 Rust 编写。

use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{
    AuthSpec, CaseHandler, Check, DeclarativeSpec, RegisteredCase, bind_template, expect_field,
};

const MODULE: &str = "access_control";

const UNAUTHENTICATED_CONTRACT: &str = "省略 Authorization 和正文。success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，retryable=false，data=null。";

const UNAUTHENTICATED_IDS: &[&str] = &[
    "TC_1646", "TC_1647", "TC_1648", "TC_1649", "TC_1650", "TC_1651", "TC_1652", "TC_1653", "TC_1654",
    "TC_1655", "TC_1656", "TC_1657", "TC_1658", "TC_1659", "TC_1660", "TC_1661", "TC_1662", "TC_1663",
    "TC_1664", "TC_1665", "TC_1666", "TC_1667", "TC_1668", "TC_1669",
];

static UNAUTHENTICATED_CHECKS: LazyLock<Vec<Check>> = LazyLock::new(|| {
    vec![
        Check::Eq("/success", json!(false)),
        Check::Eq("/code", json!("UNAUTHENTICATED")),
        Check::Eq("/errorMessage", json!("登录状态已失效，请重新登录")),
        Check::Eq("/retryable", json!(false)),
        Check::Eq("/data", Value::Null),
    ]
});

static ORG_TREE_CHECKS: LazyLock<Vec<Check>> = LazyLock::new(|| {
    vec![
        Check::Eq("/success", json!(true)),
        Check::IsArray("/data/units"),
        Check::IsArray("/data/memberships"),
        Check::IsArray("/data/people"),
        Check::IsArray("/data/roles"),
        Check::IsU64("/data/version"),
        Check::PointersEq("/data/organization_version", "/data/version"),
        Check::NonEmptyStr("/data/scope_version"),
    ]
});

static EMPTY_AUDIT_CHECKS: LazyLock<Vec<Check>> = LazyLock::new(|| {
    vec![
        Check::Eq("/success", json!(true)),
        Check::Eq("/data/total", json!(0)),
        Check::Eq("/data/items", json!([])),
    ]
});

pub fn cases() -> Vec<RegisteredCase> {
    let mut registered = vec![
        RegisteredCase {
            id: "TC_001",
            module: MODULE,
            expected_contract: "success=true，data 返回当前 items、retired_items、可配置业务 businesses 和 policy_version",
            handler: CaseHandler::Scenario(managed_person_scope),
        },
        RegisteredCase {
            id: "TC_002",
            module: MODULE,
            expected_contract: "success=false，code=PERMISSION_DENIED，使用已登录但无人员范围查看权限的账号",
            handler: CaseHandler::Scenario(denied_person_scope),
        },
        RegisteredCase {
            id: "TC_006",
            module: MODULE,
            expected_contract: "success=true，data 返回 version、units、memberships、people、roles、scope_version 和 organization_version",
            handler: CaseHandler::Declarative(DeclarativeSpec {
                auth: AuthSpec::Admin,
                vars: &[],
                checks: &ORG_TREE_CHECKS,
            }),
        },
        RegisteredCase {
            id: "TC_1599",
            module: MODULE,
            expected_contract: "success=true，data.total=0，data.items=[]",
            handler: CaseHandler::Declarative(DeclarativeSpec {
                auth: AuthSpec::Admin,
                vars: &[],
                checks: &EMPTY_AUDIT_CHECKS,
            }),
        },
    ];

    let unauth_spec =
        DeclarativeSpec { auth: AuthSpec::Anonymous, vars: &[], checks: &UNAUTHENTICATED_CHECKS };
    for &id in UNAUTHENTICATED_IDS {
        registered.push(RegisteredCase {
            id,
            module: MODULE,
            expected_contract: UNAUTHENTICATED_CONTRACT,
            handler: CaseHandler::Declarative(unauth_spec),
        });
    }
    registered
}

fn managed_person_scope(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let account = "erp-it-managed-person";
    provision_account(session, &admin, account, "ERP IT 工作项范围", &["work_item:manage"])?;
    let target_id = account_id(session, &admin, account)?;
    let setup_path = format!("/admin/person-data-scopes/{target_id}");
    let before = session.request("GET", &setup_path, Some(&admin), None, 200)?;
    let version = before["data"]["policy_version"].as_u64().ok_or("missing fixture policy version")?;
    let term = json!({
        "scope_type": "organization",
        "target_dimension": "internal_org",
        "target_mode": "own_org",
        "include_descendants": false,
        "scope_targets": [],
    });
    let saved = session.request(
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
    )?;
    expect_field(&saved, "success", &json!(true))?;

    let path = bind_template(&case.url, &[("managed_account_id", &target_id)])?;
    let response = session.request(&case.method, &path, Some(&admin), None, case.expected_status)?;
    expect_field(&response, "success", &json!(true))?;
    verify_managed_scope(&response["data"], &target_id, &term, version)
}

fn denied_person_scope(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let target_id = account_id(session, &admin, "admin")?;
    let account = "erp-it-person-scope-denied";
    provision_account(session, &admin, account, "ERP IT 无人员范围查看资格", &[])?;
    let viewer = session.login(account, session.admin_password())?;
    let path = bind_template(&case.url, &[("managed_account_id", &target_id)])?;
    let response = session.request(&case.method, &path, Some(&viewer), None, case.expected_status)?;
    expect_field(&response, "success", &json!(false))?;
    expect_field(&response, "code", &json!("PERMISSION_DENIED"))
}

fn provision_account(
    session: &TestSession,
    admin_token: &str,
    account: &str,
    name: &str,
    permissions: &[&str],
) -> Result<()> {
    let role = session.request(
        "POST",
        "/admin/roles",
        Some(admin_token),
        Some(&json!({"name": name, "permissions": permissions})),
        200,
    )?;
    let role_id = role["data"].as_str().ok_or("creating fixture role did not return its ID")?;
    let response = session.request(
        "POST",
        "/admin/admins",
        Some(admin_token),
        Some(&json!({
            "account": account,
            "name": name,
            "password": session.admin_password(),
            "role_ids": [role_id],
        })),
        200,
    )?;
    expect_field(&response, "success", &json!(true))
}

fn account_id(session: &TestSession, admin_token: &str, account: &str) -> Result<String> {
    let admins = session.request("GET", "/admin/admins", Some(admin_token), None, 200)?;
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

pub fn verify_managed_scope(
    scope: &Value,
    target_id: &str,
    term: &Value,
    previous_version: u64,
) -> Result<()> {
    let Some([item]) = scope["items"].as_array().map(Vec::as_slice) else {
        return Err("expected the managed account's single saved scope".into());
    };
    expect_field(item, "user_id", &json!(target_id))?;
    expect_field(item, "resource", &json!("work_item"))?;
    expect_field(item, "action", &json!("manage"))?;
    expect_field(&item["expression"], "alternatives", &json!([[term]]))?;
    expect_field(scope, "retired_items", &json!([]))?;
    let Some([business]) = scope["businesses"].as_array().map(Vec::as_slice) else {
        return Err("expected only the managed account's work_item business".into());
    };
    expect_field(business, "resource", &json!("work_item"))?;
    expect_field(business, "actions", &json!(["manage"]))?;
    expect_field(business, "configurable_actions", &json!(["manage"]))?;
    if !scope["policy_version"].as_u64().is_some_and(|version| version > previous_version) {
        return Err("expected incremented policy_version after saving the managed account's scope".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_scope_requires_the_targets_saved_configuration() {
        let term = json!({
            "scope_type": "organization",
            "target_dimension": "internal_org",
            "target_mode": "own_org",
            "include_descendants": false,
            "scope_targets": [],
        });
        let mut scope = json!({
            "items": [{
                "user_id": "managed",
                "resource": "work_item",
                "action": "manage",
                "expression": {"alternatives": [[term]]},
            }],
            "retired_items": [],
            "businesses": [{"resource": "work_item", "actions": ["manage"], "configurable_actions": ["manage"]}],
            "policy_version": 2,
        });
        assert!(verify_managed_scope(&scope, "managed", &term, 1).is_ok());
        assert!(verify_managed_scope(&scope, "managed", &term, 2).is_err());
        assert!(verify_managed_scope(&scope, "another-user", &term, 1).is_err());
        scope["items"][0]["expression"]["alternatives"] = json!([]);
        assert!(verify_managed_scope(&scope, "managed", &term, 1).is_err());
        scope["items"] = json!([]);
        assert!(verify_managed_scope(&scope, "managed", &term, 1).is_err());
    }
}
