//! Money movement across approved API procurement and supplier deposit accounts.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::cases::commerce::fixtures::{Multipart, PDF};
use crate::cases::supplier::{
    ApiPurchaseSource, ApprovedApiPurchase, api_purchase_source, approved_api_purchase,
    configure_api_geocode, tick_api_purchase,
};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::payment_execution::provision_cashier;
use super::purchase_fixtures::{decision_body, open_approval_task};
use super::purchase_payment::payment_approver;
use super::supplier_deposit::fund_deposit_account;
use super::{array, data, doc_request, expect_money, expected_error, nonempty, scenario};

const DEPOSIT: &str = "/admin/supplier-deposits/accounts";
const REQUESTS: &str = "/admin/purchase-payment-requests";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(module, id, contract)| scenario(module, id, contract, run)).collect()
}

struct Funds<'a> {
    session: &'a TestSession,
    admin: String,
    account: String,
    cashier: String,
    approver: String,
    supplier: String,
}

struct Plan {
    purchase: ApprovedApiPurchase,
    budget: String,
    payable: String,
    entry: String,
    request: String,
    task: String,
    authorization: String,
}

fn candidate(
    session: &TestSession,
    admin: &str,
    supplier: &str,
    purchase: &ApprovedApiPurchase,
) -> Result<Value> {
    let candidates =
        data(session, admin, "GET", &format!("{REQUESTS}/candidates?supplier_id={supplier}"), None)?;
    array(&candidates, "approved purchase payment candidates")?
        .iter()
        .find(|candidate| candidate["purchase_order_id"] == purchase.purchase_id)
        .cloned()
        .ok_or_else(|| {
            format!("no payment candidate for purchase {}: {candidates}", purchase.purchase_id).into()
        })
}

impl<'a> Funds<'a> {
    fn new(
        session: &'a TestSession,
        source: &ApiPurchaseSource<'_>,
        purchase: &ApprovedApiPurchase,
    ) -> Result<Self> {
        let admin = session.login_admin()?;
        let supplier = source.supplier_id.clone();
        let initial_candidate = candidate(session, &admin, &supplier, purchase)?;
        let payer = nonempty(&initial_candidate, "payer_party_id")?;
        let account = session.seed_supplier_deposit_account(&supplier, &payer)?;
        let binding = data(
            session,
            &admin,
            "POST",
            &format!("{DEPOSIT}/{account}/connections"),
            Some(&json!({
                "connection_id":source.connection_id,
            })),
        )?;
        if !binding.is_null() {
            return Err(format!("deposit connection binding returned unexpected data: {binding}").into());
        }
        let (_, cashier) = provision_cashier(session, &admin, &[])?;
        let approver = payment_approver(session, &admin)?;
        let detail = fund_deposit_account(None, session, &admin, &supplier, &account, "100.00")?;
        verify_balances(&detail, "100.00", "0.00", "100.00")?;
        Ok(Self { session, admin, account, cashier, approver, supplier })
    }

    fn plan(&self, purchase: ApprovedApiPurchase, quantity: u64, key: &str) -> Result<Plan> {
        let quote = candidate(self.session, &self.admin, &self.supplier, &purchase)?;
        let budget = format!("{quantity}.00");
        expect_money(&quote, "gross_total", &budget)?;
        let payable = nonempty(&quote, "payable_account_id")?;
        let payable_view = self.payable(&payable)?;
        expect_money(&payable_view, "settled_total", "0.00")?;
        let entry = nonempty(&payable_view["entries"][0], "id")?;
        let draft = data(
            self.session,
            &self.admin,
            "POST",
            REQUESTS,
            Some(&json!({"data":{
                "supplier_id":self.supplier,"execution_method":{"type":"supplier_deposit","account_id":self.account},
                "lines":[{"payable_account_id":payable,"amount":budget}],"desired_payment_date":"2027-02-01",
                "reason":"按已批采购从供应商预存款付货款","attachment_ids":[],
            }})),
        )?;
        let request = nonempty(&draft, "id")?;
        let path = format!("{REQUESTS}/{request}");
        data(
            self.session,
            &self.admin,
            "POST",
            &format!("{path}/submit"),
            Some(&json!({
                "expected_version":draft["version"],"idempotency_key":format!("{key}-submit"),
            })),
        )?;
        let work = open_approval_task(self.session, &self.approver, "purchase_payment_request", &request)?;
        data(
            self.session,
            &self.approver,
            "POST",
            "/admin/approval-decisions",
            Some(&decision_body(&work, &format!("{key}-approve"))?),
        )?;
        let current = data(self.session, &self.admin, "GET", &path, None)?;
        expect_field(&current, "status", &json!("approved"))?;
        expect_field(&current["deposit_account"], "account_id", &json!(self.account))?;
        let task = nonempty(&current, "work_item_id")?;
        expect_field(&self.task(&task)?, "status", &json!("OPEN"))?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let grant = data(
            self.session,
            &self.admin,
            "POST",
            &format!("{DEPOSIT}/{}/authorizations", self.account),
            Some(&json!({
                "operation_key":format!("{key}-grant"),"approval_reference":format!("{key}-authorization-proof"),
                "valid_from":now.saturating_sub(60),"valid_until":now+3600,"per_execution_limit":budget,
                "cumulative_limit":budget,"purchase_order_ids":[purchase.purchase_id],
            })),
        )?;
        let authorization = nonempty(&grant, "id")?;
        let stage = nonempty(&purchase.execution, "stage")?;
        if !matches!(stage.as_str(), "AWAITING_SETUP" | "PREPARE_ADDRESS" | "PLAN_DELIVERY" | "CREATE") {
            return Err(format!(
                "approved execution has no actionable pre-dispatch budget: {}",
                purchase.execution
            )
            .into());
        }
        expect_field(&purchase.execution, "result_query_available", &json!(false))?;
        Ok(Plan { purchase, budget, payable, entry, request, task, authorization })
    }

    fn detail(&self) -> Result<Value> {
        data(self.session, &self.admin, "GET", &format!("{DEPOSIT}/{}", self.account), None)
    }

    fn payable(&self, id: &str) -> Result<Value> {
        data(self.session, &self.admin, "GET", &format!("/admin/payable-accounts/{id}"), None)
    }

    fn task(&self, id: &str) -> Result<Value> {
        data(self.session, &self.cashier, "GET", &format!("/admin/work-items/{id}"), None)
    }

    fn reserve(&self, plan: &Plan, key: &str, status: u16) -> Result<Value> {
        self.session.request("POST", &format!("{DEPOSIT}/{}/reservations", self.account), Some(&self.admin), Some(&json!({
            "operation_key":key,"execution_group_id":plan.purchase.supplier_order_id,"payment_request_id":plan.request,
            "authorization_id":plan.authorization,
        })), status)
    }

    fn external_order(&self, plan: &Plan) -> Result<String> {
        configure_api_geocode(self.session, &plan.purchase)?;
        let path = format!("/admin/supplier-fulfillment-orders/{}", plan.purchase.supplier_order_id);
        let mut latest = Value::Null;
        for _ in 0..7 {
            latest = tick_api_purchase(self.session, &plan.purchase.purchase_id, "execute", true)?;
            let reply = data(self.session, &self.admin, "GET", &path, None)?;
            if let Some(number) =
                reply["order"]["external_order_no"].as_str().filter(|value| !value.is_empty())
            {
                return Ok(number.to_owned());
            }
        }
        Err(format!("supplier adapter never returned an external order number: {latest}").into())
    }
}

fn verify_balances(detail: &Value, book: &str, reserved: &str, available: &str) -> Result<()> {
    expect_money(&detail["account"], "book_balance", book)?;
    expect_money(&detail["account"], "reserved_amount", reserved)?;
    expect_money(detail, "available_amount", available)
}

fn verify_reservation(funds: &Funds<'_>, plan: &Plan, reservation: &Value) -> Result<()> {
    expect_field(reservation, "account_id", &json!(funds.account))?;
    expect_field(&reservation["basis"], "execution_group_id", &json!(plan.purchase.supplier_order_id))?;
    expect_field(&reservation["basis"], "payment_request_id", &json!(plan.request))?;
    expect_money(reservation, "amount", &plan.budget)
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let source =
        api_purchase_source(session).map_err(|error| format!("CSV_BLOCKED API purchase source: {error}"))?;
    let quantity = if case.id == "TC_3477" { 80 } else { 60 };
    let purchase = approved_api_purchase(session, &source, "IT-DEPOSIT-EXECUTION-PRIMARY", quantity)
        .map_err(|error| format!("CSV_BLOCKED approved API purchase: {error}"))?;
    let funds = Funds::new(session, &source, &purchase)
        .map_err(|error| format!("CSV_BLOCKED funded deposit account: {error}"))?;
    let plan = funds
        .plan(purchase, quantity, "it-deposit-primary")
        .map_err(|error| format!("CSV_BLOCKED approved payment and frozen execution budget: {error}"))?;
    if case.id == "TC_879" {
        return execute_payment_request(case, &funds, &plan);
    }
    if case.id == "TC_3477" {
        let secondary = approved_api_purchase(session, &source, "IT-DEPOSIT-EXECUTION-COMPETITOR", 80)?;
        let secondary = funds.plan(secondary, 80, "it-deposit-competitor")?;
        return competing_reservations(case, &funds, &plan, &secondary);
    }
    let reservation = acquire_reservation(case, &funds, &plan)?;
    if case.id == "TC_1371" {
        return Ok(());
    }
    if matches!(case.id.as_str(), "TC_1377" | "TC_3204") {
        return release_reservation(case, &funds, &plan, &reservation);
    }
    use_deposit(case, &source, &funds, &plan, &reservation)
}

fn release_reservation(case: &Case, funds: &Funds<'_>, plan: &Plan, reservation: &Value) -> Result<()> {
    let id = nonempty(reservation, "id")?;
    expect_field(reservation, "version", &json!(1))?;
    let proof = funds
        .session
        .finance_scenario(json!({
            "operation":"verified_no_charge","account_id":funds.account,"reservation_id":id,
        }))
        .map_err(|error| format!("CSV_BLOCKED verified external no-charge coverage: {error}"))?;
    nonempty(&proof, "scan_id")?;
    let order = data(
        funds.session,
        &funds.admin,
        "GET",
        &format!("/admin/supplier-fulfillment-orders/{}/execution-setup", plan.purchase.supplier_order_id,),
        None,
    )?;
    expect_field(&order, "stage", &json!("STOPPED"))?;
    let reconciliation = data(
        funds.session,
        &funds.admin,
        "POST",
        &format!("{DEPOSIT}/{}/reconciliations", funds.account),
        Some(&json!({
            "operation_key":"it-release-reconcile-with-supplier","covered_from":proof["covered_from"],
            "covered_until":proof["covered_until"],"observed_at":proof["covered_until"],
            "remote_balance":"100.00","local_balance_at_cutoff":"100.00","unresolved_transaction_ids":[],
            "evidence_reference":"it-supplier-confirmed-no-order-charge",
        })),
    )?;
    let reconciliation_id = nonempty(&reconciliation, "id")?;
    let mut upload = Multipart::default();
    upload.file("file", "it-supplier-signed-no-charge.pdf", "application/pdf", PDF);
    let expired = case.id == "TC_3204";
    let expiry = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() + 3;
    if expired {
        upload.text("retention_class", "seven_days");
        upload.text("expires_at", &expiry.to_string());
    }
    let upload_response = upload.send(funds.session, "POST", "/admin/file-assets/upload", &funds.admin)?;
    upload_response.expect_status("POST", "/admin/file-assets/upload", 200)?;
    let asset = upload_response.json()?["data"].clone();
    let evidence = nonempty(&asset, "id")?;
    if expired {
        expect_field(&asset, "expires_at", &json!(expiry))?;
        let until = UNIX_EPOCH + Duration::from_secs(expiry + 1);
        if let Ok(wait) = until.duration_since(SystemTime::now()) {
            std::thread::sleep(wait);
        }
    }
    let before = funds.detail()?;
    let result = doc_request(
        funds.session,
        case,
        &funds.admin,
        &[
            ("deposit_account_id", &funds.account),
            ("deposit_reservation_id", &id),
            ("operation_key", "it-release-no-charge-reservation"),
            ("balanced_reconciliation_id", &reconciliation_id),
            ("evidence_asset_id", &evidence),
            ("unavailable_evidence_asset_id", &evidence),
        ],
    )?;
    let after = funds.detail()?;
    if expired {
        expected_error(&result, "PERMISSION_DENIED")?;
        if after != before {
            return Err(
                "denying the expired evidence changed the original deposit reservation or ledger".into()
            );
        }
        return verify_balances(&after, "100.00", "60.00", "40.00");
    }
    expect_field(&result, "success", &json!(true))?;
    expect_field(&result["data"], "id", &json!(id))?;
    expect_money(&result["data"], "released_amount", "60.00")?;
    expect_field(&after["reservations"][0], "released_amount", &result["data"]["released_amount"])?;
    verify_balances(&after, "100.00", "0.00", "100.00")?;
    expect_money(&funds.payable(&plan.payable)?, "settled_total", "0.00")
}

fn acquire_reservation(case: &Case, funds: &Funds<'_>, plan: &Plan) -> Result<Value> {
    let response = if case.id == "TC_1371" {
        doc_request(
            funds.session,
            case,
            &funds.admin,
            &[
                ("deposit_account_id", &funds.account),
                ("operation_key", "it-deposit-primary-reservation"),
                ("execution_group_id", &plan.purchase.supplier_order_id),
                ("payment_request_id", &plan.request),
                ("deposit_authorization_id", &plan.authorization),
            ],
        )?
    } else {
        funds.reserve(plan, "it-deposit-primary-reservation", 200)?
    };
    expect_field(&response, "success", &json!(true))?;
    let reservation = &response["data"];
    verify_reservation(funds, plan, reservation)?;
    let view = funds.detail()?;
    verify_balances(&view, "100.00", "60.00", "40.00")?;
    expect_field(&view["reservations"][0], "id", &reservation["id"])?;
    expect_money(&funds.payable(&plan.payable)?, "settled_total", "0.00")?;
    Ok(reservation.clone())
}

fn execute_payment_request(case: &Case, funds: &Funds<'_>, plan: &Plan) -> Result<()> {
    let task = funds.task(&plan.task)?;
    let payment_path = format!("{REQUESTS}/{}", plan.request);
    let request = data(funds.session, &funds.admin, "GET", &payment_path, None)?;
    let vars = [
        ("purchase_payment_request_id", plan.request.as_str()),
        ("payment_work_item_id", plan.task.as_str()),
        ("task_version", task["task_version"].as_str().ok_or("request task version must be a string")?),
        ("payment_request_version", "0"),
        ("idempotency_key", "it-execute-purchase-payment-with-deposit"),
    ];
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    payload["expected_version"] = request["version"].clone();
    let response = funds.session.request(
        &case.method,
        &bind_template(&case.url, &vars)?,
        Some(&funds.cashier),
        Some(&payload),
        case.expected_status,
    )?;
    expect_field(&response, "success", &json!(true))?;
    let [reservation] = array(&response["data"], "cashier's deposit reservations")? else {
        return Err(format!("approved request produced unexpected reservations: {response}").into());
    };
    verify_reservation(funds, plan, reservation)?;
    verify_balances(&funds.detail()?, "100.00", "60.00", "40.00")?;
    expect_money(&funds.payable(&plan.payable)?, "settled_total", "0.00")?;
    expect_field(&funds.task(&plan.task)?, "status", &json!("OPEN"))
}

fn competing_reservations(case: &Case, funds: &Funds<'_>, first: &Plan, second: &Plan) -> Result<()> {
    verify_balances(&funds.detail()?, "100.00", "0.00", "100.00")?;
    let target = format!("{DEPOSIT}/{}/reservations", funds.account);
    let gate = std::sync::Barrier::new(2);
    let attempt = |plan: &Plan, key: &str| -> Result<Value> {
        let payload = serde_json::to_vec(&json!({
            "operation_key":key,"execution_group_id":plan.purchase.supplier_order_id,"payment_request_id":plan.request,
            "authorization_id":plan.authorization,
        }))?;
        gate.wait();
        funds
            .session
            .send(
                "POST",
                &target,
                &[
                    ("authorization", &format!("Bearer {}", funds.admin)),
                    ("content-type", "application/json"),
                ],
                Some(&payload),
            )?
            .json()
    };
    let (first_result, second_result) = std::thread::scope(|scope| {
        let left = scope.spawn(|| attempt(first, "it-deposit-compete-first"));
        let right = scope.spawn(|| attempt(second, "it-deposit-compete-second"));
        (left.join().unwrap(), right.join().unwrap())
    });
    let first_result = first_result?;
    let second_result = second_result?;
    let (winning, blocked, winner, loser) =
        match (first_result["success"].as_bool(), second_result["success"].as_bool()) {
            (Some(true), Some(false)) => (&first_result, &second_result, first, second),
            (Some(false), Some(true)) => (&second_result, &first_result, second, first),
            _ => {
                return Err(format!(
                    "expected one exclusive reservation: {first_result} and {second_result}"
                )
                .into());
            },
        };
    let denial = nonempty(blocked, "code")?;
    if !matches!(denial.as_str(), "BUSINESS_RULE_BLOCKED" | "CONFLICT") {
        return Err(format!("competing reservation was rejected for an unexpected reason: {blocked}").into());
    }
    verify_reservation(funds, winner, &winning["data"])?;
    let read = doc_request(funds.session, case, &funds.admin, &[("deposit_account_id", &funds.account)])?;
    expect_field(&read, "success", &json!(true))?;
    verify_balances(&read["data"], "100.00", "80.00", "20.00")?;
    let [reservation] = array(&read["data"]["reservations"], "winning reservation")? else {
        return Err(format!("competition did not leave exactly one reservation: {read}").into());
    };
    expect_field(reservation, "id", &winning["data"]["id"])?;
    for plan in [winner, loser] {
        expect_money(&funds.payable(&plan.payable)?, "settled_total", "0.00")?;
        let request =
            data(funds.session, &funds.admin, "GET", &format!("{REQUESTS}/{}", plan.request), None)?;
        let expected = if plan.request == winner.request { 1 } else { 0 };
        let locks =
            request["deposit_reservations"].as_object().ok_or("payment request lacks deposit locks")?;
        if locks.len() != expected {
            return Err(format!(
                "approved request {} expected {expected} deposit locks: {request}",
                plan.request
            )
            .into());
        }
        if expected == 1 {
            let reservation_id = nonempty(reservation, "id")?;
            expect_money(&locks[&reservation_id], "amount", "80.00")?;
            expect_field(&locks[&reservation_id], "payable_account_id", &json!(plan.payable))?;
        }
    }
    Ok(())
}

fn use_deposit(
    case: &Case,
    source: &ApiPurchaseSource<'_>,
    funds: &Funds<'_>,
    plan: &Plan,
    reservation: &Value,
) -> Result<()> {
    let over = case.id == "TC_3478";
    let external = funds
        .external_order(plan)
        .map_err(|error| format!("CSV_BLOCKED authenticated supplier order: {error}"))?;
    let reservation_id = nonempty(reservation, "id")?;
    let path = format!("{DEPOSIT}/{}", funds.account);
    let debit = if over { "70.00" } else { "60.00" };
    let transaction = "it-supplier-confirmed-original-debit";
    let key = "it-supplier-deposit-evidence-debit";
    let target = format!("{path}/debits");
    let debit_payload = json!({"operation_key":key,"reservation_id":reservation_id,"amount":debit,
        "evidence":{"external_transaction_id":transaction,"external_order_id":external,
            "evidence_reference":"it-supplier-original-debit-receipt","occurred_at":1796400000_u64}});
    let usage = if matches!(case.id.as_str(), "TC_1372" | "TC_3478") {
        let response = doc_request(
            funds.session,
            case,
            &funds.admin,
            &[
                ("deposit_account_id", &funds.account),
                ("operation_key", key),
                ("deposit_reservation_id", &reservation_id),
                ("external_transaction_id", transaction),
                ("external_order_id", &external),
                ("evidence_reference", "it-supplier-original-debit-receipt"),
            ],
        )?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        data(funds.session, &funds.admin, "POST", &target, Some(&debit_payload))?
    };
    expect_money(&usage, "amount", debit)?;
    expect_money(&usage, "settled_amount", "0.00")?;
    let usage_id = nonempty(&usage, "id")?;
    let readback = funds.detail()?;
    let expected_balance = if over { "30.00" } else { "40.00" };
    verify_balances(&readback, expected_balance, "0.00", expected_balance)?;
    expect_money(&readback["reservations"][0], "consumed_amount", "60.00")?;
    expect_field(&readback["usages"][0], "id", &json!(usage_id))?;
    let debits = array(&readback["ledger"], "deposit debit ledger")?
        .iter()
        .filter(|entry| entry["evidence"]["external_transaction_id"] == transaction)
        .collect::<Vec<_>>();
    let [entry] = debits.as_slice() else {
        return Err(format!("expected one matching debit ledger fact: {readback}").into());
    };
    expect_money(entry, "amount", debit)?;
    expect_field(&entry["evidence"], "external_order_id", &json!(external))?;
    if matches!(case.id.as_str(), "TC_1372" | "TC_3478") {
        let replay = data(funds.session, &funds.admin, "POST", &target, Some(&debit_payload))?;
        if replay != usage || funds.detail()?["ledger"] != readback["ledger"] {
            return Err("replaying external debit changed the usage or appended another ledger entry".into());
        }
        if !over {
            let mut again = debit_payload.clone();
            again["operation_key"] = json!("it-deposit-duplicate-external-transaction");
            let payload = serde_json::to_vec(&again)?;
            let duplicate = funds
                .session
                .send(
                    "POST",
                    &target,
                    &[
                        ("authorization", &format!("Bearer {}", funds.admin)),
                        ("content-type", "application/json"),
                    ],
                    Some(&payload),
                )?
                .json()?;
            if duplicate["success"] == true {
                expect_field(&duplicate["data"], "id", &json!(usage_id))?;
            }
            let after_duplicate = funds.detail()?;
            expect_field(&after_duplicate, "ledger", &readback["ledger"])?;
            expect_field(&after_duplicate, "usages", &readback["usages"])?;
            return verify_balances(&after_duplicate, "40.00", "0.00", "40.00");
        }
        expect_field(&readback["account"], "reconciliation_required", &json!(true))?;
        expect_money(&funds.payable(&plan.payable)?, "settled_total", "0.00")?;
        let bank_payments = data(
            funds.session,
            &funds.admin,
            "GET",
            &format!("/admin/supplier-payments?supplier_id={}", funds.supplier),
            None,
        )?;
        expect_field(&bank_payments, "total", &json!(1))?;
        let secondary =
            approved_api_purchase(funds.session, source, "IT-DEPOSIT-EXECUTION-BLOCKED-BY-RISK", 1)?;
        let secondary = funds.plan(secondary, 1, "it-deposit-blocked-by-risk")?;
        let denied = funds.reserve(&secondary, "it-deposit-block-risk", 422)?;
        expected_error(&denied, "BUSINESS_RULE_BLOCKED")?;
        return expect_field(&funds.detail()?, "ledger", &readback["ledger"]);
    }
    let fields = [
        ("deposit_account_id", funds.account.as_str()),
        ("deposit_usage_id", usage_id.as_str()),
        ("payable_entry_id", plan.entry.as_str()),
        ("operation_key", "it-supplier-deposit-follow-up"),
        ("external_transaction_id", "it-supplier-confirmed-original-return"),
        ("external_order_id", &external),
        ("evidence_reference", "it-supplier-original-return-receipt"),
    ];
    let response = doc_request(funds.session, case, &funds.admin, &fields)?;
    expect_field(&response, "success", &json!(true))?;
    let result = &response["data"];
    expect_field(result, "id", &json!(usage_id))?;
    let after = funds.detail()?;
    if case.id == "TC_1373" {
        expect_money(result, "settled_amount", "60.00")?;
        expect_field(&after["usages"][0], "settled_amount", &result["settled_amount"])?;
        let payable = funds.payable(&plan.payable)?;
        expect_money(&payable, "settled_total", "60.00")?;
        return expect_money(&payable, "open_total", "0.00");
    }
    expect_money(result, "returned_amount", "10.00")?;
    expect_field(&after["usages"][0], "returned_amount", &result["returned_amount"])?;
    verify_balances(&after, "50.00", "0.00", "50.00")
}

const CONTRACTS: &[(&str, &str, &str)] = &[
    (
        "supplier_deposit",
        "TC_1377",
        "success=true，预置版本 1 的预留、失败未扣款订单终态和匹配核对凭据。返回释放记录并恢复可用额度",
    ),
    (
        "supplier_deposit",
        "TC_3204",
        "success=false，code=PERMISSION_DENIED，其余释放事实与版本有效，附件存在但过期或未完成必需治理，原资金继续保留占用",
    ),
    (
        "purchase_payment_request",
        "TC_879",
        "已批准的预存款付款申请绑定一个与批准采购修订一致、尚无预留的可执行 API 订单组，供应商及账户匹配、可用余额足够。由当前指定出纳用开放付款任务及其版本执行，申请版本按 JSON 整数传入。success=true，data 数组返回一条新资金预留，金额等于该组批准商品金额与运费合计。回查账户可用额减少、预留额等额增加，账面余额和应付已付金额保持原值，付款任务仍开放",
    ),
    (
        "supplier_deposit",
        "TC_1371",
        "success=true，预置该账户有效授权、可用余额且付款申请与执行组一致。返回对应预留记录",
    ),
    (
        "supplier_deposit",
        "TC_1372",
        "success=true，预置真实扣款凭据且金额 60.00 在预留额度内。返回预存款使用记录，重复外部交易不会重复扣款",
    ),
    (
        "supplier_deposit",
        "TC_1373",
        "success=true，预置使用记录及可核销同供应商应付。返回核销后的使用记录并回查应付余额",
    ),
    (
        "supplier_deposit",
        "TC_1374",
        "success=true，预置可返还的原扣款及独立退款交易凭据。返回原使用记录的返还结果",
    ),
    (
        "supplier_deposit",
        "TC_3477",
        "准备同一账户账面及可用各 100.00 元，无其他占用；两张独立已批准预存款申请，各绑定有效采购修订和预算 80.00 的执行组，各用独立授权和操作号。暂停发单执行器，同时向 TC_1371 的占用入口提交两组请求。两笔结束后读账户：恰一笔成功，另一笔拒绝，账面 100.00、占用 80.00、可用 20.00；胜方付款额度锁定 80.00，败方未锁定，两张应付净已付均为零，只有一份占用",
    ),
    (
        "supplier_deposit",
        "TC_3478",
        "账户账面 100.00，执行组已获批并独占 60.00；稳定外部交易及原外部单号可核实实际扣款 70.00。回读唯一扣款流水与使用记录均为 70.00，账面 30.00、原占用消耗 60.00、账户待对账，超批 10.00 可追查。不得新增银行付款或把 70.00 强行核销。原请求重放不再扣款；再为另一已批准的 1.00 元执行组申请占用须被拒，原交易仍可查",
    ),
];
