//! Isolated finance and procurement API scenarios.

mod financial_attachments;
pub(super) mod invoice_workflow;
mod payable;
pub(super) mod payment_execution;
pub(super) mod physical_purchase;
mod procurement_responsibility;
pub(super) mod purchase_fixtures;
mod purchase_follow_up;
mod purchase_lifecycle;
mod purchase_orders;
mod purchase_payables;
mod purchase_payment;
pub(super) mod receipt_fixtures;
mod receipt_flow;
mod receivable_records;
mod request_validation;
mod responsibility;
mod supplier_deposit;
mod supplier_deposit_execution;
mod supplier_settlement;
mod supplier_settlement_flow;

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, ScenarioFn, bind_template, expect_field};

pub fn cases() -> Vec<RegisteredCase> {
    let mut cases = responsibility::cases();
    cases.extend(financial_attachments::cases());
    cases.extend(invoice_workflow::cases());
    cases.extend(payable::cases());
    cases.extend(payment_execution::cases());
    cases.extend(physical_purchase::cases());
    cases.extend(procurement_responsibility::cases());
    cases.extend(purchase_follow_up::cases());
    cases.extend(purchase_lifecycle::cases());
    cases.extend(purchase_orders::cases());
    cases.extend(purchase_payables::cases());
    cases.extend(purchase_payment::cases());
    cases.extend(receipt_flow::cases());
    cases.extend(receivable_records::cases());
    cases.extend(request_validation::cases());
    cases.extend(supplier_deposit::cases());
    cases.extend(supplier_deposit_execution::cases());
    cases.extend(supplier_settlement::cases());
    cases.extend(supplier_settlement_flow::cases());
    cases
}

fn scenario(
    module: &'static str,
    id: &'static str,
    expected_contract: &'static str,
    handler: ScenarioFn,
) -> RegisteredCase {
    RegisteredCase { id, module, expected_contract, handler: CaseHandler::Scenario(handler) }
}

fn doc_request(session: &TestSession, case: &Case, token: &str, vars: &[(&str, &str)]) -> Result<Value> {
    let path = bind_template(&case.url, vars)?;
    let payload: Option<Value> = if case.payload.is_empty() {
        None
    } else {
        Some(serde_json::from_str(&bind_template(&case.payload, vars)?)?)
    };
    session.request(&case.method, &path, Some(token), payload.as_ref(), case.expected_status)
}

fn data(
    session: &TestSession,
    token: &str,
    method: &str,
    path: &str,
    payload: Option<&Value>,
) -> Result<Value> {
    let response = session.request(method, path, Some(token), payload, 200)?;
    expect_field(&response, "success", &json!(true))?;
    Ok(response["data"].clone())
}

fn expected_error(response: &Value, code: &str) -> Result<()> {
    expect_field(response, "success", &json!(false))?;
    expect_field(response, "code", &json!(code))
}

fn with_finance_write_fault<T>(
    session: &TestSession,
    target: &str,
    request: impl FnOnce() -> Result<T>,
) -> Result<T> {
    session
        .finance_scenario(json!({"operation":"write_fault","target":target,"enabled":true}))
        .map_err(|error| format!("CSV_BLOCKED could not install isolated {target} write fault: {error}"))?;
    let result = request();
    session.finance_scenario(json!({"operation":"write_fault","target":target,"enabled":false}))?;
    result
}

fn nonempty(value: &Value, field: &str) -> Result<String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("missing or empty {field} in {value}").into())
}

fn field_error(response: &Value, field: &str) -> Result<()> {
    nonempty(&response["fieldErrors"], field)?;
    Ok(())
}

fn expect_money(value: &Value, field: &str, expected: &str) -> Result<()> {
    let actual = nonempty(value, field)?;
    let canonical = |amount: &str| -> String {
        let (whole, fraction) = amount.split_once('.').unwrap_or((amount, ""));
        format!("{}.{}", whole, fraction.trim_end_matches('0'))
    };
    if canonical(&actual) != canonical(expected) {
        return Err(format!("expected {field} amount {expected}, got {actual}").into());
    }
    Ok(())
}

fn array<'a>(value: &'a Value, context: &str) -> Result<&'a [Value]> {
    value.as_array().map(Vec::as_slice).ok_or_else(|| format!("{context} is not an array: {value}").into())
}

pub(super) fn provision_account(
    session: &TestSession,
    admin: &str,
    account: &str,
    permissions: &[&str],
) -> Result<String> {
    let role = data(
        session,
        admin,
        "POST",
        "/admin/roles",
        Some(&json!({"name": account, "permissions": permissions})),
    )?;
    let role_id = role.as_str().ok_or("creating fixture role did not return its ID")?;
    data(
        session,
        admin,
        "POST",
        "/admin/admins",
        Some(&json!({
            "account": account,
            "name": account,
            "password": session.admin_password(),
            "role_ids": [role_id],
        })),
    )?;
    account_id(session, admin, account)
}

fn account_id(session: &TestSession, admin: &str, account: &str) -> Result<String> {
    let accounts = data(session, admin, "GET", "/admin/admins", None)?;
    let account = array(&accounts, "admin list")?
        .iter()
        .find(|record| record["account"] == account)
        .ok_or_else(|| format!("fixture account {account} is absent"))?;
    nonempty(account, "id")
}

fn builtin_company(session: &TestSession, admin: &str) -> Result<String> {
    let companies = data(session, admin, "GET", "/admin/companies?status=active&page_size=100", None)?;
    let company = array(&companies["items"], "company page")?
        .iter()
        .find(|company| company["legal_name"] == "广东福尚云科技有限公司")
        .ok_or("active built-in payer is absent")?;
    nonempty(company, "id")
}

fn create_supplier(session: &TestSession, admin: &str, suffix: &str) -> Result<String> {
    create_supplier_profile(session, admin, suffix, None)
}

fn create_supplier_profile(
    session: &TestSession,
    admin: &str,
    suffix: &str,
    bank: Option<Value>,
) -> Result<String> {
    let company = builtin_company(session, admin)?;
    let user = account_id(session, admin, "admin")?;
    let org = data(session, admin, "GET", "/admin/org-units", None)?;
    let has_primary_org = array(&org["people"], "organization people")?
        .iter()
        .any(|person| person["id"] == user && person["own_org_unit_id"].is_string());
    if !has_primary_org {
        assign_home_department(session, admin, &user)?;
    }
    let supplier = data(
        session,
        admin,
        "POST",
        "/admin/supplier-profiles",
        Some(&json!({
            "idempotency_key": format!("erp-it-supplier-{suffix}"),
            "party_no": format!("IT-F-P-{suffix}"),
            "supplier_no": format!("IT-F-S-{suffix}"),
            "legal_name": format!("集成测试财务供应商 {suffix}"),
            "settlement_mode": "monthly",
            "reconciliation_cycle": "monthly",
            "payment_term_snapshot": "PERIOD_MONTH_15",
            "invoice_type": "vat_special",
            "invoice_tax_rate": "0.06",
            "bank_account": bank,
            "signing_entity_party_id": company,
            "payment_entity_party_id": company,
            "maintainer_user_id": user,
            "capability_codes": [],
            "qualifications": [],
            "effective_from": "2024-01-01",
            "change_reason": "集成测试采购财务夹具",
        })),
    )?;
    nonempty(&supplier, "supplier_id")
}

pub(super) fn publish_single_node_approval(
    session: &TestSession,
    admin: &str,
    document: &str,
    approver: &str,
) -> Result<()> {
    let path = "/admin/approval-process-definitions";
    let draft = data(
        session,
        admin,
        "POST",
        &format!("{path}/drafts"),
        Some(&json!({
            "document_type":document, "name":format!("财务集成审批 {document}"),
            "draft_source":"EMPTY", "idempotency_key":format!("erp-it-{document}-definition"),
        })),
    )?;
    let id = nonempty(&draft, "definition_id")?;
    let nodes = data(
        session,
        admin,
        "PUT",
        &format!("{path}/{id}/nodes"),
        Some(&json!({
            "expected_definition_lock_version":draft["definition_lock_version"].to_string(),
            "idempotency_key":format!("erp-it-{document}-node"),
            "nodes":[{"node_name":"财务复核","display_order":1,"assignee_user_id":approver}],
        })),
    )?;
    let published = data(
        session,
        admin,
        "POST",
        &format!("{path}/{id}/publish"),
        Some(&json!({
            "expected_definition_lock_version":nodes["definition_lock_version"].to_string(),
            "idempotency_key":format!("erp-it-{document}-publish"),
        })),
    )?;
    expect_field(&published, "status", &json!("PUBLISHED"))
}

pub(super) fn assign_home_department(session: &TestSession, admin: &str, user: &str) -> Result<()> {
    let org = data(session, admin, "GET", "/admin/org-units", None)?;
    let home = array(&org["units"], "organization units")?
        .iter()
        .find(|unit| unit["name"] == "总部")
        .ok_or("built-in home department is absent")?;
    let home_id = nonempty(home, "id")?;
    if array(&org["memberships"], "organization memberships")?
        .iter()
        .any(|member| member["user_id"] == user && member["org_unit_id"] == home_id)
    {
        return Ok(());
    }
    data(
        session,
        admin,
        "POST",
        "/admin/org-units/change",
        Some(&json!({
            "expected_version": org["version"],
            "idempotency_key": format!("finance-fixture-home-{user}"),
            "reason": "财务集成测试人员主属组织",
            "change": {"operation":"transfer_member", "user_id":user, "org_unit_id":home_id},
        })),
    )?;
    Ok(())
}
