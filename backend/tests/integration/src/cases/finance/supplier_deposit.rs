use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::cases::commerce::fixtures::{Multipart, SalesFixture};
use crate::cases::file_asset::PNG;
use crate::cases::supplier::active_connection_for_finance;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, RegisteredCase, expect_field};

use super::purchase_fixtures::{PendingPurchase, create_purchase_supplier};
use super::{
    array, builtin_company, create_supplier, data, doc_request, expect_money, expected_error, field_error,
    nonempty, provision_account, scenario,
};

const ACCOUNTS: &str = "/admin/supplier-deposits/accounts";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(id, contract)| scenario("supplier_deposit", id, contract, deposit)).collect()
}

fn deposit(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    if case.id == "TC_1359" {
        let response = doc_request(session, case, &admin, &[])?;
        expected_error(&response, "QUERY_INVALID")?;
        nonempty(&response, "errorMessage")?;
        return Ok(());
    }
    if matches!(case.id.as_str(), "TC_1364" | "TC_1378" | "TC_1379" | "TC_1380") {
        let response = doc_request(
            session,
            case,
            &admin,
            &[
                ("deposit_account_id", ABSENT_FIXTURE_ID),
                ("deposit_reservation_id", ABSENT_FIXTURE_ID),
                ("recharge_request_id", ABSENT_FIXTURE_ID),
                ("balanced_reconciliation_id", ABSENT_FIXTURE_ID),
                ("evidence_asset_id", ABSENT_FIXTURE_ID),
                ("deposit_usage_id", ABSENT_FIXTURE_ID),
                ("operation_key", "erp-it-deposit-invalid-request"),
            ],
        )?;
        expected_error(&response, "REQUEST_FIELD_INVALID")?;
        let field = match case.id.as_str() {
            "TC_1364" => "amount",
            "TC_1378" => "reason",
            "TC_1379" => "approval_reference",
            _ => "allocations",
        };
        return field_error(&response, field);
    }

    if matches!(case.id.as_str(), "TC_1368" | "TC_1369") {
        return deposit_purchase(case, session, &admin);
    }
    if matches!(case.id.as_str(), "TC_1375" | "TC_3202") {
        return deposit_binding(case, session, &admin);
    }
    let payer = builtin_company(session, &admin)?;
    let supplier = if matches!(case.id.as_str(), "TC_1366" | "TC_1367" | "TC_1370" | "TC_3200") {
        create_purchase_supplier(session, &admin, "deposit-payee")?
    } else {
        create_supplier(session, &admin, "deposit")?
    };
    let mut vars = vec![
        ("payer_party_id", payer.as_str()),
        ("supplier_id", supplier.as_str()),
        ("external_account_ref", "erp-it-deposit-account"),
        ("operation_key", "erp-it-deposit-command"),
        ("approval_reference", "erp-it-approval-reference"),
        ("external_transaction_id", "erp-it-receive-txn"),
        ("evidence_reference", "erp-it-receive-evidence"),
    ];
    if matches!(case.id.as_str(), "TC_1360" | "TC_1361") {
        let response = doc_request(session, case, &admin, &vars)?;
        if case.id == "TC_1361" {
            expected_error(&response, "REQUEST_FIELD_INVALID")?;
            field_error(&response, "identity.currency")?;
            return expect_field(&data(session, &admin, "GET", ACCOUNTS, None)?, "items", &json!([]));
        }
        expect_field(&response, "success", &json!(true))?;
        verify_account(&response["data"], &payer, &supplier)?;
        let original_id = nonempty(&response["data"], "id")?;
        let replay = doc_request(session, case, &admin, &vars)?;
        expect_field(&replay, "success", &json!(true))?;
        expect_field(&replay["data"], "id", &json!(original_id))?;
        let detail = data(session, &admin, "GET", &format!("{ACCOUNTS}/{original_id}"), None)?;
        verify_empty_funds(&detail)?;
        return verify_account(&detail["account"], &payer, &supplier);
    }

    let account_id = seed_account(session, &supplier, &payer)?;
    let path = format!("{ACCOUNTS}/{account_id}");
    let request_path = format!("{path}/recharge-requests");
    vars.push(("deposit_account_id", &account_id));
    if matches!(case.id.as_str(), "TC_1376" | "TC_3203") {
        return deposit_resolution(case, session, &admin, &account_id);
    }
    if matches!(case.id.as_str(), "TC_1366" | "TC_1367" | "TC_1370" | "TC_3200") {
        return deposit_bank(case, session, &admin, &supplier, &account_id);
    }
    match case.id.as_str() {
        "TC_1358" => {
            let other_payer = data(
                session,
                &admin,
                "POST",
                "/admin/companies",
                Some(&json!({
                    "party_no":"ERP-IT-DEPOSIT-OTHER", "legal_name":"预存款过滤测试公司", "status":"active",
                })),
            )?;
            let other_payer = nonempty(&other_payer, "id")?;
            let other_supplier = create_supplier(session, &admin, "deposit-other")?;
            seed_account(session, &other_supplier, &payer)?;
            seed_account(session, &supplier, &other_payer)?;

            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let results = array(&response["data"]["items"], "filtered deposit accounts")?;
            if results.len() != 1 {
                return Err(format!("expected one matching deposit account, got {results:?}").into());
            }
            expect_field(&response["data"], "has_more", &json!(false))?;
            expect_field(&results[0]["account"], "id", &json!(account_id))?;
            return verify_account(&results[0]["account"], &payer, &supplier);
        },
        "TC_1362" => {
            let recharge = request_recharge(session, &admin, &request_path, "detail")?;
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let detail = &response["data"];
            verify_account(&detail["account"], &payer, &supplier)?;
            expect_field(&detail["account"], "id", &json!(account_id))?;
            verify_empty_funds(detail)?;
            return expect_field(detail, "recharge_requests", &json!([recharge]));
        },
        "TC_1363" | "TC_3196" | "TC_3197" => {
            let mut expected = Value::Null;
            if matches!(case.id.as_str(), "TC_3196" | "TC_3197") {
                expected = request_recharge(session, &admin, &request_path, "erp-it-deposit-command")?;
            }
            let response = doc_request(session, case, &admin, &vars)?;
            match case.id.as_str() {
                "TC_1363" | "TC_3196" => {
                    expect_field(&response, "success", &json!(true))?;
                    let recharge = &response["data"];
                    verify_recharge(recharge, &account_id, "requested", 1)?;
                    if case.id == "TC_3196" {
                        expect_field(recharge, "id", &expected["id"])?;
                    }
                    expected = recharge.clone();
                },
                _ => expected_error(&response, "CONFLICT")?,
            }
            let detail = data(session, &admin, "GET", &path, None)?;
            verify_empty_funds(&detail)?;
            let requests = if expected.is_null() { json!([]) } else { json!([expected]) };
            return expect_field(&detail, "recharge_requests", &requests);
        },
        _ => {},
    }

    let request = request_recharge(session, &admin, &request_path, "request")?;
    let request_id = nonempty(&request, "id")?;
    let approve_path = format!("{request_path}/{request_id}/approve");
    vars.push(("recharge_request_id", &request_id));
    let command = json!({"expected_version": 1, "approval_reference": "erp-it-approval-reference"});
    let mut approved = Value::Null;
    let mut actor = admin.clone();
    if matches!(case.id.as_str(), "TC_1365" | "TC_3198" | "TC_3199" | "TC_3201") {
        actor = approver(session, &admin, "deposit-approver")?;
        if case.id != "TC_1365" {
            approved = data(session, &actor, "POST", &approve_path, Some(&command))?;
            verify_recharge(&approved, &account_id, "approved", 2)?;
        }
        if case.id == "TC_3199" {
            actor = approver(session, &admin, "deposit-other-approver")?;
        }
        if case.id == "TC_3201" {
            actor = admin.clone();
        }
    }

    let response = doc_request(session, case, &actor, &vars)?;
    let expected = match case.id.as_str() {
        "TC_1365" | "TC_3198" => {
            expect_field(&response, "success", &json!(true))?;
            let approval = &response["data"];
            verify_recharge(approval, &account_id, "approved", 2)?;
            expect_field(approval, "id", &json!(request_id))?;
            expect_field(approval, "approval_reference", &json!("erp-it-approval-reference"))?;
            if approval["approved_by"] == request["requested_by"] {
                return Err("approval retained the recharge requester as approver".into());
            }
            nonempty(approval, "approved_by")?;
            if case.id == "TC_3198" && approval != &approved {
                return Err(format!("replayed approval changed the result: {approval} vs {approved}").into());
            }
            approval
        },
        "TC_3199" => {
            expected_error(&response, "CONFLICT")?;
            &approved
        },
        "TC_3201" => {
            expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
            &approved
        },
        "TC_3205" => {
            expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
            &request
        },
        _ => return Err(format!("unrecognized supplier deposit test {}", case.id).into()),
    };
    let detail = data(session, &admin, "GET", &path, None)?;
    verify_empty_funds(&detail)?;
    expect_field(&detail, "recharge_requests", &json!([expected]))
}

fn seed_account(session: &TestSession, supplier: &str, payer: &str) -> Result<String> {
    session
        .seed_supplier_deposit_account(supplier, payer)
        .map_err(|error| format!("CSV_BLOCKED could not prepare an existing deposit account: {error}").into())
}

fn deposit_binding(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let (linked_supplier, connection) = active_connection_for_finance(session)
        .map_err(|error| format!("CSV_BLOCKED active ordinary supplier connection: {error}"))?;
    let payer = builtin_company(session, admin)?;
    let supplier = if case.id == "TC_1375" {
        linked_supplier.clone()
    } else {
        create_supplier(session, admin, "deposit-other-connection")?
    };
    let account = seed_account(session, &supplier, &payer)?;
    let path = format!("/admin/supplier-api-connections/{connection}");
    let before = data(session, admin, "GET", &path, None)?;
    expect_field(&before, "supplier_id", &json!(linked_supplier))?;
    let vars = [
        ("deposit_account_id", account.as_str()),
        ("connection_id", connection.as_str()),
        ("other_supplier_connection_id", connection.as_str()),
    ];
    let response = doc_request(session, case, admin, &vars)?;
    let after = data(session, admin, "GET", &path, None)?;
    if case.id == "TC_3202" {
        expected_error(&response, "PERMISSION_DENIED")?;
        expect_field(&after, "version", &before["version"])?;
        return expect_field(&after, "supplier_id", &json!(linked_supplier));
    }
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response, "data", &Value::Null)?;
    expect_field(&after, "supplier_deposit_account_id", &json!(account))
}

fn deposit_resolution(case: &Case, session: &TestSession, admin: &str, account: &str) -> Result<()> {
    let path = format!("{ACCOUNTS}/{account}/reconciliations");
    let command = |key: &str, cutoff: u64, observed: u64, balance: &str| {
        json!({
            "operation_key":key,"covered_from":1796313600_u64,"covered_until":cutoff,"observed_at":observed,
            "remote_balance":balance,"local_balance_at_cutoff":"0.00","unresolved_transaction_ids":[],
            "evidence_reference":format!("{key}-statement"),
        })
    };
    let old = data(
        session,
        admin,
        "POST",
        &path,
        Some(&command("erp-it-deposit-difference", 1796396000, 1796397800, "1.00")),
    )?;
    let previous = nonempty(&old, "id")?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let later =
        data(session, admin, "POST", &path, Some(&command("erp-it-deposit-balanced", now, now, "0.00")))?;
    let balanced = nonempty(&later, "id")?;
    let evidence = if case.id == "TC_1376" {
        let uploaded = crate::cases::file_asset::seed_upload(
            session,
            admin,
            "test-deposit-reconciliation.pdf",
            "application/pdf",
            true,
        )?;
        nonempty(&uploaded, "id")?
    } else {
        ABSENT_FIXTURE_ID.to_owned()
    };
    let vars = [
        ("operation_key", "erp-it-close-deposit-reconciliation"),
        ("deposit_account_id", account),
        ("reconciliation_id", previous.as_str()),
        ("balanced_reconciliation_id", balanced.as_str()),
        ("missing_file_id", evidence.as_str()),
        ("evidence_asset_id", evidence.as_str()),
    ];
    let response = doc_request(session, case, admin, &vars)?;
    let readback = data(session, admin, "GET", &format!("{ACCOUNTS}/{account}"), None)?;
    let row = array(&readback["reconciliations"], "linked deposit reconciliations")?
        .iter()
        .find(|entry| entry["id"] == previous)
        .ok_or("initial deposit discrepancy missing")?;
    if case.id == "TC_3203" {
        expected_error(&response, "NOT_FOUND")?;
        expect_field(row, "version", &old["version"])?;
        return expect_field(row, "resolution", &Value::Null);
    }
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response["data"], "id", &json!(previous))?;
    expect_field(&row["resolution"], "balanced_reconciliation_id", &json!(balanced))?;
    expect_field(&row["resolution"], "evidence_asset_id", &json!(evidence))?;
    expect_field(&readback["account"], "reconciliation_required", &json!(false))
}

fn deposit_purchase(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let sale = SalesFixture::new(session)
        .and_then(|sales| sales.create_effective("ERP-IT-DEPOSIT-PURCHASE", 1))
        .map_err(|error| format!("CSV_BLOCKED effective sale for deposit fixture: {error}"))?;
    let purchase = PendingPurchase::from_expense(session, admin, &nonempty(&sale, "id")?)?;
    purchase.approve(&purchase.decision("erp-it-deposit-purchase-approve")?)?;
    purchase.verify_approved("106.00")?;
    let payer = builtin_company(session, admin)?;
    let account = seed_account(session, &purchase.supplier_id, &payer)?;
    let endpoint = format!("{ACCOUNTS}/{account}/authorizations");
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let authorization = data(
        session,
        admin,
        "POST",
        &endpoint,
        Some(&json!({
            "operation_key":"erp-it-deposit-license","approval_reference":"erp-it-deposit-approval",
            "valid_from":now.saturating_sub(60),"valid_until":now+3600,
            "per_execution_limit":"100.00","cumulative_limit":"300.00","purchase_order_ids":[purchase.purchase_id],
        })),
    )?;
    expect_field(&authorization, "account_id", &json!(account))?;
    expect_field(&authorization, "purchase_order_ids", &json!([purchase.purchase_id]))?;
    expect_money(&authorization, "per_execution_limit", "100.00")?;
    expect_money(&authorization, "cumulative_limit", "300.00")?;
    expect_field(&authorization, "revoked", &json!(false))?;
    let id = nonempty(&authorization, "id")?;
    let detail = data(session, admin, "GET", &format!("{ACCOUNTS}/{account}"), None)?;
    if case.id == "TC_1368" {
        return expect_field(&detail, "authorizations", &json!([authorization]));
    }
    let response = doc_request(
        session,
        case,
        admin,
        &[("deposit_account_id", &account), ("deposit_authorization_id", &id)],
    )?;
    expect_field(&response, "success", &json!(true))?;
    let revoked = &response["data"];
    expect_field(revoked, "id", &json!(id))?;
    expect_field(revoked, "revoked", &json!(true))?;
    let updated = data(session, admin, "GET", &format!("{ACCOUNTS}/{account}"), None)?;
    expect_field(&updated, "authorizations", &json!([revoked]))
}

fn deposit_bank(
    case: &Case,
    session: &TestSession,
    admin: &str,
    supplier: &str,
    account: &str,
) -> Result<()> {
    let amount = if case.id == "TC_1370" { "500.00" } else { "1000.00" };
    fund_deposit_account(Some(case), session, admin, supplier, account, amount).map(|_| ())
}

pub(super) fn fund_deposit_account(
    case: Option<&Case>,
    session: &TestSession,
    admin: &str,
    supplier: &str,
    account: &str,
    amount: &str,
) -> Result<Value> {
    let path = format!("{ACCOUNTS}/{account}");
    let requests = format!("{path}/recharge-requests");
    let request = data(
        session,
        admin,
        "POST",
        &requests,
        Some(&json!({
            "operation_key":"erp-it-deposit-bank-request","amount":amount,"reason":"补充履约预存款",
        })),
    )?;
    let request_id = nonempty(&request, "id")?;
    let approver = approver(session, admin, "deposit-bank-approver")
        .map_err(|error| format!("CSV_BLOCKED independent deposit approver fixture: {error}"))?;
    let approved = data(
        session,
        &approver,
        "POST",
        &format!("{requests}/{request_id}/approve"),
        Some(&json!({
            "expected_version":request["version"],"approval_reference":"erp-it-deposit-bank-approval",
        })),
    )
    .map_err(|error| format!("CSV_BLOCKED could not approve the banking fixture: {error}"))?;
    expect_field(&approved, "status", &json!("approved"))?;
    let supplier_view = data(session, admin, "GET", &format!("/admin/suppliers/{supplier}"), None)?;
    let bank_id = nonempty(&supplier_view["bank_accounts"][0], "id")?;
    let upload_path = "/admin/file-assets/upload";
    let mut form = Multipart::default();
    form.file("file", "test-deposit-bank-receipt.png", "image/png", PNG);
    let expiry = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() + 3;
    if case.is_some_and(|case| case.id == "TC_3200") {
        form.text("retention_class", "seven_days");
        form.text("expires_at", &expiry.to_string());
    }
    let response = form.send(session, "POST", upload_path, admin)?;
    response.expect_status("POST", upload_path, 200)?;
    let asset_id = nonempty(&response.json()?["data"], "id")?;
    let vars = [
        ("deposit_account_id", account),
        ("recharge_request_id", request_id.as_str()),
        ("payee_bank_account_id", bank_id.as_str()),
        ("receipt_asset_id", asset_id.as_str()),
        ("expired_receipt_asset_id", asset_id.as_str()),
        ("bank_reference", "erp-it-test-bank-payment"),
        ("operation_key", "erp-it-deposit-bank-received"),
        ("external_transaction_id", "erp-it-deposit-confirmed-tx"),
        ("evidence_reference", "erp-it-deposit-balance-confirmation"),
    ];
    if let Some(case) = case.filter(|case| case.id == "TC_3200") {
        expect_field(&response.json()?["data"], "expires_at", &json!(expiry))?;
        let until = UNIX_EPOCH + Duration::from_secs(expiry + 1);
        if let Ok(wait) = until.duration_since(SystemTime::now()) {
            std::thread::sleep(wait);
        }
        let response = doc_request(session, case, admin, &vars)?;
        expected_error(&response, "PERMISSION_DENIED")?;
        let detail = data(session, admin, "GET", &path, None)?;
        verify_empty_funds(&detail)?;
        expect_field(&detail, "recharge_requests", &json!([approved]))?;
        return Ok(detail);
    }
    let paid = if let Some(case) = case.filter(|case| case.id == "TC_1366") {
        let response = doc_request(session, case, admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        data(session,admin,"POST",&format!("{requests}/{request_id}/pay"),Some(&json!({
            "expected_version":approved["version"],"payee_bank_account_id":bank_id,"paid_at":1796400000_u64,
            "bank_reference":"erp-it-test-bank-payment","bank_receipt_asset_id":asset_id,
        }))).map_err(|error| format!("CSV_BLOCKED could not pay the recharge fixture: {error}"))?
    };
    expect_field(&paid, "status", &json!("bank_paid"))?;
    expect_field(&paid, "id", &json!(request_id))?;
    let payment_id = nonempty(&paid, "supplier_payment_id")?;
    let payment = data(session, admin, "GET", &format!("/admin/supplier-payments/{payment_id}"), None)?;
    expect_field(&payment, "id", &json!(payment_id))?;
    expect_money(&payment, "amount", amount)?;
    let detail = data(session, admin, "GET", &path, None)?;
    verify_empty_funds(&detail)?;
    expect_field(&detail, "recharge_requests", &json!([paid]))?;
    if case.is_some_and(|case| case.id == "TC_1366") {
        return Ok(detail);
    }
    let received = if let Some(case) = case.filter(|case| case.id == "TC_1367") {
        let response = doc_request(session, case, admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        data(
            session,
            admin,
            "POST",
            &format!("{path}/recharges"),
            Some(&json!({
                "operation_key":"erp-it-deposit-bank-received","recharge_request_id":request_id,
                "received_at":1796400000_u64,"external_transaction_id":"erp-it-deposit-confirmed-tx",
                "evidence_reference":"erp-it-deposit-balance-confirmation",
            })),
        )?
    };
    expect_field(&received, "account_id", &json!(account))?;
    expect_money(&received, "amount", amount)?;
    let detail = data(session, admin, "GET", &path, None)?;
    expect_field(&detail, "batches", &json!([received]))?;
    expect_money(&detail, "available_amount", amount)?;
    if let Some(case) = case.filter(|case| case.id == "TC_1367") {
        let replay = doc_request(session, case, admin, &vars)?;
        expect_field(&replay, "data", &received)?;
        let after = data(session, admin, "GET", &path, None)?;
        expect_field(&after, "ledger", &detail["ledger"])?;
        return Ok(after);
    }
    let Some(case) = case else {
        return Ok(detail);
    };
    let response = doc_request(session, case, admin, &vars)?;
    expect_field(&response, "success", &json!(true))?;
    let reconciliation = &response["data"];
    expect_field(reconciliation, "account_id", &json!(account))?;
    expect_money(reconciliation, "remote_balance", "500.00")?;
    expect_money(reconciliation, "local_balance_at_cutoff", "500.00")?;
    expect_field(reconciliation, "unresolved_transaction_ids", &json!([]))?;
    let after = data(session, admin, "GET", &path, None)?;
    expect_field(&after, "reconciliations", &json!([reconciliation]))?;
    Ok(after)
}

fn request_recharge(session: &TestSession, admin: &str, path: &str, key: &str) -> Result<Value> {
    data(
        session,
        admin,
        "POST",
        path,
        Some(&json!({
            "operation_key":key,"amount":"1000.00","reason":"补充履约预存款",
        })),
    )
}

fn verify_account(account: &Value, payer: &str, supplier: &str) -> Result<()> {
    nonempty(account, "id")?;
    expect_field(&account["identity"], "payer_party_id", &json!(payer))?;
    expect_field(&account["identity"], "supplier_id", &json!(supplier))?;
    expect_field(&account["identity"], "currency", &json!("CNY"))
}

fn verify_empty_funds(detail: &Value) -> Result<()> {
    expect_field(detail, "available_amount", &json!("0.00"))?;
    expect_field(detail, "batches", &json!([]))?;
    expect_field(detail, "ledger", &json!([]))
}

fn verify_recharge(recharge: &Value, account: &str, status: &str, version: u64) -> Result<()> {
    nonempty(recharge, "id")?;
    expect_field(recharge, "account_id", &json!(account))?;
    expect_field(recharge, "amount", &json!("1000.00"))?;
    expect_field(recharge, "supplier_payment_id", &Value::Null)?;
    expect_field(recharge, "status", &json!(status))?;
    expect_field(recharge, "version", &json!(version))
}

fn approver(session: &TestSession, admin: &str, account: &str) -> Result<String> {
    let id = provision_account(session, admin, account, &["supplier_deposit:approve_recharge"])?;
    let path = format!("/admin/person-data-scopes/{id}");
    let before = data(session, admin, "GET", &path, None)?;
    data(
        session,
        admin,
        "PUT",
        &path,
        Some(&json!({
            "resource":"supplier_deposit",
            "actions":["approve_recharge"],
            "grants":[{"actions":["approve_recharge"],"terms":[{"scope_type":"company","target_dimension":"internal_org","scope_targets":[]}]}],
            "expected_policy_version":before["policy_version"],
        })),
    )?;
    session.login(account, session.admin_password())
}

const CONTRACTS: &[(&str, &str)] = &[
    (
        "TC_3200",
        "success=false，code=PERMISSION_DENIED，已批准申请、供应商收款账户有效，回单资产存在但已过期，付款记录无新增",
    ),
    ("TC_1375", "success=true，同供应商的受支持连接和启用账户为前置。data=null，连接回读出现绑定"),
    ("TC_1376", "success=true，预置待处理差异版本 1、同账户后续平衡核对与合规凭据。返回已结案记录"),
    (
        "TC_3202",
        "success=false，code=PERMISSION_DENIED，资金账户与所选连接存在且属于不同供应商，连接无本次资金绑定",
    ),
    (
        "TC_3203",
        "success=false，code=NOT_FOUND，使用待解决的已核对差异和合法后续平衡记录，但所填核验附件不存在，差异保留未结案",
    ),
    ("TC_1358", "success=true，data.items 仅含两个条件匹配的授权账户，含 has_more"),
    ("TC_1359", "success=false，code=QUERY_INVALID，提示查询参数格式错误"),
    (
        "TC_1360",
        "success=true，付款主体和供应商已启用。返回账户归属、币种及账户 ID。相同操作号重放保持原账户",
    ),
    ("TC_1361", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.identity.currency 有字段提示"),
    ("TC_1362", "success=true，返回与该账户绑定的资金、充值、授权或核对事实"),
    ("TC_1363", "success=true，返回含 1000.00 申请金额的充值请求，等待批准"),
    ("TC_1364", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.amount 有字段提示"),
    (
        "TC_1365",
        "success=true，由具备财务批准权限且不同于申请人的账号批准版本 1 的待处理申请。data 为已批准申请，尚未创建付款或可用余额",
    ),
    ("TC_1366", "success=true，预置处于已批准状态且版本为 2 的申请、有效账户与银行回单。回查已付款事实"),
    ("TC_1367", "success=true，预置同账户已付款充值申请。返回新增充值批次，回查账户资金仅入账一次"),
    (
        "TC_1368",
        "success=true，预置已批准采购单。将授权起止秒值设为测试执行时仍有效的时间。返回该采购单、单笔和累计额度",
    ),
    ("TC_1369", "success=true，预置有效授权且版本为 1。返回撤销后的授权"),
    ("TC_1370", "success=true，预置截止点本地余额 500.00，外部余额相同且无未解决交易。返回平衡核对记录"),
    ("TC_1378", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.reason 有字段提示"),
    ("TC_1379", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.approval_reference 有字段提示"),
    ("TC_1380", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.allocations 有字段提示"),
    ("TC_3196", "success=true，先登记相同账号与 operation_key 的请求，再原样重放，返回相同申请 ID 与金额"),
    (
        "TC_3197",
        "success=false，code=CONFLICT，以同一资金账户完成一次请求后，复用操作号改为 1001.00，已有申请保持 1000.00",
    ),
    ("TC_3198", "success=true，由原独立批准人用相同审批引用提交旧请求，返回已批准申请，账户可用余额未新增"),
    (
        "TC_3199",
        "success=false，code=CONFLICT，使用从未审批该申请的财务批准人、合法引用和过期版本，提示刷新状态",
    ),
    (
        "TC_3201",
        "success=false，code=BUSINESS_RULE_BLOCKED，预置已批准但尚无银行付款事实的充值申请，充值批次和可用余额保留",
    ),
    (
        "TC_3205",
        "success=false，code=BUSINESS_RULE_BLOCKED，给申请人配置批准权限但由同一人提交审批，申请仍待批准且无到账资金",
    ),
];
