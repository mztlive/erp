//! Purchase payment execution under an assigned cashier and actual bank receipt upload.

use serde_json::{Value, json};

use crate::cases::commerce::fixtures::{PDF, SalesFixture};
use crate::cases::file_asset::PNG;
use crate::cases::supplier_returns::paid_and_returned_purchase;
use crate::catalog::Case;
use crate::client::{HttpResponse, TestSession};
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::financial_attachments::{Attachment, download, multipart_command};
use super::purchase_fixtures::{
    ApprovedPurchase, PendingPurchase, decision_body, expense_body, open_approval_task,
};
use super::purchase_payment::payment_approver;
use super::{
    account_id, array, assign_home_department, data, doc_request, expect_money, expected_error, nonempty,
    provision_account, scenario,
};

const REQUESTS: &str = "/admin/purchase-payment-requests";
const PAYMENT_NUMBER: &str = "ERP-IT-SUPPLIER-PAYMENT";
const KEY: &str = "erp-it-purchase-payment-execute";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(module, id, contract)| scenario(module, id, contract, run)).collect()
}

pub(in crate::cases) struct Payment<'a> {
    session: &'a TestSession,
    admin: &'a str,
    pub cashier: String,
    pub purchase_id: String,
    pub supplier_id: String,
    pub entry_id: String,
    pub id: String,
    bank_id: String,
    request: Value,
    pub task: Value,
}

impl<'a> Payment<'a> {
    pub fn approved(
        session: &'a TestSession,
        admin: &'a str,
        sale: &Value,
        amount: &str,
        attachment: Option<&str>,
    ) -> Result<Self> {
        let cashier = provision_cashier(session, admin, &[])?;
        let purchase = PendingPurchase::from_expense(session, admin, &nonempty(sale, "id")?)?;
        purchase.approve(&purchase.decision("erp-it-payment-execution-purchase-approve")?)?;
        let approved = purchase.verify_approved("106.00")?;
        Self::for_approved_purchase(&purchase, &approved, cashier, amount, attachment, None)
    }

    pub fn approved_for_purchase(
        purchase: &PendingPurchase<'a>,
        approved: &ApprovedPurchase,
        amount: &str,
        extra_cashier_permissions: &[&str],
    ) -> Result<Self> {
        let cashier = provision_cashier(purchase.session, purchase.admin, extra_cashier_permissions)?;
        Self::for_approved_purchase(purchase, approved, cashier, amount, None, None)
    }

    fn for_approved_purchase(
        purchase: &PendingPurchase<'a>,
        approved: &ApprovedPurchase,
        (cashier_id, cashier): (String, String),
        amount: &str,
        attachment: Option<&str>,
        bank_override: Option<&str>,
    ) -> Result<Self> {
        let (session, admin) = (purchase.session, purchase.admin);
        let account = nonempty(&approved.payable, "id")?;
        let entry_id = nonempty(&approved.payable["entries"][0], "id")?;
        let bank_id = match bank_override {
            Some(bank) => bank.to_owned(),
            None => nonempty(&approved.candidate["bank_accounts"][0], "id")?,
        };
        let approver = payment_approver(session, admin)?;
        let attachments: Vec<&str> = attachment.into_iter().collect();
        let draft = data(
            session,
            admin,
            "POST",
            REQUESTS,
            Some(&json!({"data":{
                "supplier_id":purchase.supplier_id,"payee_bank_account_id":bank_id,
                "lines":[{"payable_account_id":account,"amount":amount}],"desired_payment_date":"2027-02-01",
                "reason":"支付采购合同款","attachment_ids": attachments,
            }})),
        )?;
        let id = nonempty(&draft, "id")?;
        let submitted = data(
            session,
            admin,
            "POST",
            &format!("{REQUESTS}/{id}/submit"),
            Some(&json!({
                "expected_version":draft["version"],"idempotency_key":"erp-it-payment-execution-submit",
            })),
        )?;
        expect_field(&submitted, "status", &json!("in_approval"))?;
        let approval = open_approval_task(session, &approver, "purchase_payment_request", &id)?;
        data(
            session,
            &approver,
            "POST",
            "/admin/approval-decisions",
            Some(&decision_body(&approval, "erp-it-payment-execution-approve")?),
        )?;
        let request = data(session, admin, "GET", &format!("{REQUESTS}/{id}"), None)?;
        expect_field(&request, "status", &json!("approved"))?;
        expect_field(&request["payee_account"], "account_id", &json!(bank_id))?;
        let task_id = nonempty(&request, "work_item_id")?;
        let task = data(session, &cashier, "GET", &format!("/admin/work-items/{task_id}"), None)?;
        expect_field(&task, "owner_user_id", &json!(cashier_id))?;
        expect_field(&task, "status", &json!("OPEN"))?;
        expect_field(&task, "business_object_id", &json!(id))?;
        expect_money(&request["current_lines"][0], "current_reserved_total", amount)?;
        Ok(Self {
            session,
            admin,
            cashier,
            purchase_id: purchase.purchase_id.clone(),
            supplier_id: purchase.supplier_id.clone(),
            entry_id,
            id,
            bank_id,
            request,
            task,
        })
    }

    pub fn command(&self) -> Value {
        json!({
            "payment_request_id":self.id,"expected_request_version":self.request["version"],
            "work_item_id":self.task["id"],"expected_task_version":self.task["task_version"],
            "expected_payee_bank_account_id":self.bank_id,"expected_payee_bank_account_version":self.request["payee_account"]["version"],
            "payment":{"payment_no":PAYMENT_NUMBER,"supplier_id":self.supplier_id,"paid_at":1795132800_u64,
                "amount":self.request["total_amount"],"bank_receipt_asset_id":"pending-file:receipt"},
            "allocations":[{"payable_entry_id":self.entry_id,"allocated_amount":self.request["total_amount"]}],"idempotency_key":KEY,
        })
    }

    fn execute(&self, token: &str, command: &Value) -> Result<HttpResponse> {
        multipart_command(
            self.session,
            token,
            &format!("{REQUESTS}/{}/payments/commit", self.id),
            command,
            Attachment {
                reference: "pending-file:receipt",
                filename: "test-receipt.png",
                mime: "image/png",
                content: PNG,
            },
        )
    }

    pub fn post(&self, command: &Value) -> Result<Value> {
        let response = self.execute(&self.cashier, command)?;
        let path = format!("{REQUESTS}/{}/payments/commit", self.id);
        response.expect_status("POST", &path, 200)?;
        let response = response.json()?;
        expect_field(&response, "success", &json!(true))?;
        let result = &response["data"];
        expect_field(result, "status", &json!("posted"))?;
        expect_field(result, "supplier_id", &json!(self.supplier_id))?;
        let amount = nonempty(&self.request, "total_amount")?;
        expect_money(result, "amount", &amount)?;
        verify_allocation_amount(result, &self.entry_id, &amount)?;
        nonempty(&result["bank_receipt"], "asset_id")?;
        Ok(result.clone())
    }

    fn detail(&self) -> Result<Value> {
        data(self.session, self.admin, "GET", &format!("{REQUESTS}/{}", self.id), None)
    }

    fn assert_payment_count(&self, expected: u64) -> Result<()> {
        let payments = data(
            self.session,
            self.admin,
            "GET",
            &format!("/admin/supplier-payments?supplier_id={}", self.supplier_id),
            None,
        )?;
        expect_field(&payments, "total", &json!(expected))
    }
}

pub(super) fn provision_cashier(
    session: &TestSession,
    admin: &str,
    extra_permissions: &[&str],
) -> Result<(String, String)> {
    let name = "finance-assigned-cashier";
    let mut permissions = vec![
        "purchase_payment_request:detail",
        "purchase_payment_request:pay",
        "party_bank_account:reveal",
        "work_item:list",
        "work_item:detail",
        "supplier_payment:detail",
        "payable_account:detail",
        "file_asset:upload",
    ];
    permissions.extend_from_slice(extra_permissions);
    let id = provision_account(session, admin, name, &permissions)?;
    assign_home_department(session, admin, &id)?;
    data(
        session,
        admin,
        "POST",
        "/admin/finance-responsibility-rules",
        Some(&json!({
            "operation":"SUPPLIER_PAYMENT","scope":"DEFAULT","owner_user_ids":[id],"strategy":"ROUND_ROBIN","status":"active",
        })),
    )?;
    Ok((id, session.login(name, session.admin_password())?))
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session).map_err(|error| format!("CSV_BLOCKED sales fixture: {error}"))?;
    let sale = sales
        .create_effective("ERP-IT-SUPPLIER-PAYMENT-SALE", 1)
        .map_err(|error| format!("CSV_BLOCKED effective sales fixture: {error}"))?;
    let admin = session.login_admin()?;
    if case.id == "TC_2521" {
        return historical_pdf_receipt(case, &sales, &sale, &admin);
    }
    if case.id == "TC_3444" {
        return payment_after_default_change(session, &admin, &sale);
    }
    if matches!(case.id.as_str(), "TC_873" | "TC_2710") {
        return supplier_credit(case, &sales, &sale);
    }
    let material = if matches!(case.id.as_str(), "TC_881" | "TC_882" | "TC_885" | "TC_2709") {
        Some(sales.base.upload_pdf("payment-request-material.pdf")?)
    } else {
        None
    };
    let amount = if case.id == "TC_2708" { "106.00" } else { "1.00" };
    let fixture = Payment::approved(session, &admin, &sale, amount, material.as_deref())
        .map_err(|error| format!("CSV_BLOCKED approved payment fixture: {error}"))?;
    let request_vars =
        [("purchase_payment_request_id", fixture.id.as_str()), ("supplier_id", fixture.supplier_id.as_str())];
    if let Some(asset) = material {
        let path = bind_template(
            &case.url,
            &[("purchase_payment_request_id", &fixture.id), ("file_asset_id", &asset)],
        )?;
        let preview = matches!(case.id.as_str(), "TC_882" | "TC_2709");
        let (mime, disposition) =
            if preview { ("application/pdf", "inline") } else { ("application/octet-stream", "attachment") };
        return download(session, &admin, &path, PDF, mime, disposition);
    }
    if case.id == "TC_2708" {
        let response = doc_request(session, case, &admin, &request_vars)?;
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response["data"], "total", &json!(0))?;
        return expect_field(&response["data"], "items", &json!([]));
    }
    if case.id == "TC_872" {
        let response = doc_request(session, case, &fixture.cashier, &request_vars)?;
        expect_field(&response, "success", &json!(true))?;
        return expect_field(&response, "data", &json!([]));
    }
    if case.id == "TC_875" {
        let path = bind_template(&case.url, &request_vars)?;
        let command = json!({
            "work_item_id":fixture.task["id"],"expected_task_version":fixture.task["task_version"],
            "expected_bank_account_id":fixture.bank_id,"expected_bank_account_version":fixture.request["payee_account"]["version"],
        });
        let result = data(session, &fixture.cashier, "POST", &path, Some(&command))?;
        expect_field(&result, "bank_account_id", &json!(fixture.bank_id))?;
        expect_field(&result, "account_number", &json!("99900001234"))?;
        let audits = data(
            session,
            &admin,
            "GET",
            "/admin/audit-logs?action=purchase_payment_request.account.reveal&success=true",
            None,
        )?;
        return expect_field(&audits, "total", &json!(1));
    }
    if case.id == "TC_2711" {
        let path = bind_template(&case.url, &request_vars)?;
        let response = session.request(
            "POST",
            &path,
            Some(&fixture.cashier),
            Some(&json!({
                "work_item_id":fixture.task["id"], "task_version":fixture.task["task_version"],
                "expected_version":fixture.request["version"],"idempotency_key":KEY,
            })),
            case.expected_status,
        )?;
        expected_error(&response, "INVALID_REQUEST")?;
        return verify_unpaid(&fixture);
    }
    if case.id == "TC_870" {
        return close(case, &fixture, &fixture.request);
    }
    let mut command = fixture.command();
    if matches!(case.id.as_str(), "TC_3442" | "TC_3443") {
        alter_frozen_bank(session, &admin, &fixture.supplier_id, &fixture.bank_id, case.id == "TC_3442")?;
        let path = bind_template(&case.url, &request_vars)?;
        let response = fixture.execute(&fixture.cashier, &command)?;
        response.expect_status("POST", &path, case.expected_status)?;
        expected_error(&response.json()?, "CONFLICT")?;
        verify_unpaid(&fixture)?;
        let task = data(
            session,
            &fixture.cashier,
            "GET",
            &format!("/admin/work-items/{}", nonempty(&fixture.task, "id")?),
            None,
        )?;
        expect_field(&task, "status", &json!("OPEN"))?;
        expect_field(&task, "task_version", &fixture.task["task_version"])?;
        return expect_field(&fixture.detail()?, "payee_account", &fixture.request["payee_account"]);
    }
    if matches!(case.id.as_str(), "TC_884" | "TC_2705") {
        let reviewer = if case.id == "TC_2705" {
            let user = "finance-payment-observer";
            provision_account(session, &admin, user, &["purchase_payment_request:detail"])?;
            let viewer = session.login(user, session.admin_password())?;
            let visible = data(session, &viewer, "GET", &format!("{REQUESTS}/{}", fixture.id), None)
                .map_err(|error| format!("CSV_BLOCKED observer cannot read approved request: {error}"))?;
            expect_field(&visible, "id", &json!(fixture.id))?;
            viewer
        } else {
            command["payment_request_id"] = json!("different-request-fixture");
            fixture.cashier.clone()
        };
        let path = bind_template(&case.url, &request_vars)?;
        let response = fixture.execute(&reviewer, &command)?;
        response.expect_status("POST", &path, case.expected_status)?;
        expected_error(
            &response.json()?,
            if case.id == "TC_2705" { "PERMISSION_DENIED" } else { "INVALID_REQUEST" },
        )?;
        return verify_unpaid(&fixture);
    }
    let payment = fixture.post(&command)?;
    let payment_id = nonempty(&payment, "id")?;
    let readback = fixture.detail()?;
    let [posted] = array(&readback["payments"], "posted payment application history")? else {
        return Err(format!("expected one payment for {}: {readback}", fixture.id).into());
    };
    expect_field(posted, "payment_id", &json!(payment_id))?;
    expect_money(posted, "effective_amount", "1.00")?;
    fixture.assert_payment_count(1)?;
    let vars = [
        ("purchase_order_id", fixture.purchase_id.as_str()),
        ("supplier_id", fixture.supplier_id.as_str()),
        ("supplier_payment_id", payment_id.as_str()),
    ];
    match case.id.as_str() {
        "TC_877" => Ok(()),
        "TC_2706" => {
            let replay = fixture.post(&command)?;
            expect_field(&replay, "id", &json!(payment_id))?;
            expect_field(&fixture.detail()?, "payments", &readback["payments"])?;
            fixture.assert_payment_count(1)
        },
        "TC_2704" => close(case, &fixture, &readback),
        "TC_737" | "TC_739" | "TC_801" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let result = &response["data"];
            if case.id == "TC_739" {
                expect_field(result, "id", &json!(payment_id))?;
                return verify_allocation(result, &fixture.entry_id);
            }
            let rows = if case.id == "TC_737" {
                expect_field(result, "total", &json!(1))?;
                nonempty(result, "scope_version")?;
                &result["items"]
            } else {
                result
            };
            let [row] = array(rows, "linked supplier payments")? else {
                return Err(format!("expected one linked supplier payment: {result}").into());
            };
            if case.id == "TC_801" {
                expect_field(row, "payment_id", &json!(payment_id))?;
                expect_field(row, "payment_no", &json!(PAYMENT_NUMBER))?;
                return expect_money(row, "allocated_amount", "1.00");
            }
            expect_field(row, "id", &json!(payment_id))?;
            expect_field(row, "supplier_id", &json!(fixture.supplier_id))
        },
        "TC_740" => {
            let path = bind_template(&case.url, &vars)?;
            let response =
                session.send("GET", &path, &[("authorization", &format!("Bearer {admin}"))], None)?;
            response.expect_status("GET", &path, 200)?;
            if response.body != PNG
                || response.headers.get("content-type").and_then(|value| value.to_str().ok())
                    != Some("image/png")
                || response.headers.get("cache-control").and_then(|value| value.to_str().ok())
                    != Some("private, no-store")
            {
                return Err("bank receipt preview changed bytes, MIME, or cache policy".into());
            }
            Ok(())
        },
        "TC_802" => {
            download(session, &admin, &bind_template(&case.url, &vars)?, PNG, "image/png", "attachment")
        },
        _ => Err(format!("unrecognized payment execution case {}", case.id).into()),
    }
}

fn historical_pdf_receipt(case: &Case, sales: &SalesFixture<'_>, sale: &Value, admin: &str) -> Result<()> {
    let session = sales.base.session;
    let fixture = Payment::approved(session, admin, sale, "1.00", None)?;
    let mut command = fixture.command();
    command["payment"]["payment_no"] = json!("ERP-IT-HISTORICAL-PDF-PAYMENT");
    let posted = fixture.post(&command)?;
    let id = nonempty(&posted, "id")?;
    let image = nonempty(&posted["bank_receipt"], "asset_id")?;
    let path = bind_template(&case.url, &[("supplier_payment_id", &id)])?;
    let initial = session.send("GET", &path, &[("authorization", &format!("Bearer {admin}"))], None)?;
    initial.expect_status("GET", &path, 200)?;
    if initial.body != PNG {
        return Err("original authorized payment did not have the expected PNG receipt".into());
    }
    let pdf = sales.base.upload_pdf("erp-it-historical-bank-receipt.pdf")?;
    let uploader = account_id(session, admin, "admin")?;
    let prepared = session
        .finance_scenario(json!({
            "operation":"historical_bank_receipt","payment_id":id,"original_image_id":image,
            "pdf_id":pdf,"uploader_id":uploader,
        }))
        .map_err(|error| format!("CSV_BLOCKED historical PDF attachment to a posted payment: {error}"))?;
    expect_field(&prepared, "payment_id", &json!(id))?;
    expect_field(&prepared, "bank_receipt_asset_id", &json!(pdf))?;
    let current = fixture.detail()?;
    let [fact] =
        array(&current["payments"], "historical supplier payment still used by the approved request")?
    else {
        return Err("historical receipt link changed the number of payments".into());
    };
    expect_field(fact, "payment_id", &json!(id))?;
    expect_field(&fact["receipt"], "file_asset_id", &json!(pdf))?;
    expect_field(&fact["receipt"], "content_type", &json!("application/pdf"))?;
    let response = doc_request(session, case, admin, &[("supplier_payment_id", &id)])?;
    expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
    let message = nonempty(&response, "errorMessage")?;
    if !message.contains("当前银行回单类型不支持在线预览") {
        return Err(format!("expected an explicit unsupported receipt preview message, got {message}").into());
    }
    Ok(())
}

fn payment_after_default_change(session: &TestSession, admin: &str, sale: &Value) -> Result<()> {
    let cashier = provision_cashier(session, admin, &[])?;
    let purchase = PendingPurchase::from_expense(session, admin, &nonempty(sale, "id")?)?;
    purchase.approve(&purchase.decision("it-purchase-before-default-bank-change")?)?;
    let approved = purchase.verify_approved("106.00")?;
    let banks = session
        .finance_scenario(json!({"operation":"prepare_supplier_banks","supplier_id":purchase.supplier_id}))
        .map_err(|error| format!("CSV_BLOCKED could not prepare three active supplier banks: {error}"))?;
    let frozen = nonempty(&banks, "frozen_id")?;
    let original_default = nonempty(&banks, "default_id")?;
    let alternate = nonempty(&banks, "alternate_id")?;
    let path = format!("/admin/suppliers/{}", purchase.supplier_id);
    let before = data(session, admin, "GET", &path, None)?;
    let old_frozen = supplier_bank(&before, &frozen)?;
    expect_field(old_frozen, "is_default", &json!(false))?;
    expect_field(old_frozen, "status", &json!("active"))?;
    expect_field(supplier_bank(&before, &original_default)?, "is_default", &json!(true))?;
    expect_field(supplier_bank(&before, &alternate)?, "is_default", &json!(false))?;
    let fixture = Payment::for_approved_purchase(&purchase, &approved, cashier, "1.00", None, Some(&frozen))?;
    expect_field(&fixture.request["payee_account"], "version", &old_frozen["version"])?;

    let changed = session.finance_scenario(json!({
        "operation":"switch_supplier_default","supplier_id":purchase.supplier_id,
        "old_default_id":original_default,"new_default_id":alternate,
    }))?;
    expect_field(&changed, "default_id", &json!(alternate))?;
    let after = data(session, admin, "GET", &path, None)?;
    if supplier_bank(&after, &frozen)? != old_frozen {
        return Err("changing the default bank altered the active frozen account".into());
    }
    expect_field(supplier_bank(&after, &original_default)?, "is_default", &json!(false))?;
    expect_field(supplier_bank(&after, &alternate)?, "is_default", &json!(true))?;

    let committed = fixture.post(&fixture.command())?;
    let id = nonempty(&committed, "id")?;
    let posted = data(session, admin, "GET", &format!("/admin/supplier-payments/{id}"), None)?;
    expect_money(&posted, "amount", "1.00")?;
    verify_allocation(&posted, &fixture.entry_id)?;
    let current = fixture.detail()?;
    expect_field(&current, "status", &json!("paid"))?;
    let [payment] = array(&current["payments"], "payments on the fully settled request")? else {
        return Err(format!("expected one receipt-bearing payment: {current}").into());
    };
    expect_field(payment, "payment_id", &json!(id))?;
    expect_field(&payment["receipt"], "file_asset_id", &committed["bank_receipt"]["asset_id"])?;
    let receipt_path = format!("/admin/supplier-payments/{id}/bank-receipt");
    let receipt =
        session.send("GET", &receipt_path, &[("authorization", &format!("Bearer {admin}"))], None)?;
    receipt.expect_status("GET", &receipt_path, 200)?;
    if receipt.body != PNG {
        return Err("the linked payment receipt did not preserve the uploaded PNG bytes".into());
    }
    let task =
        data(session, admin, "GET", &format!("/admin/work-items/{}", nonempty(&fixture.task, "id")?), None)?;
    expect_field(&task, "status", &json!("COMPLETED"))?;
    fixture.assert_payment_count(1)?;
    expect_field(&posted["payment_recipient"], "bank_account_id", &json!(frozen)).map_err(|error| {
        format!("payment committed and task completed; independent payment recipient readback: {error}")
            .into()
    })
}

fn supplier_bank<'a>(supplier: &'a Value, id: &str) -> Result<&'a Value> {
    array(&supplier["bank_accounts"], "active supplier bank accounts")?
        .iter()
        .find(|bank| bank["id"] == id)
        .ok_or_else(|| format!("supplier bank account {id} is missing: {supplier}").into())
}

fn supplier_credit(case: &Case, sales: &SalesFixture<'_>, sale: &Value) -> Result<()> {
    let (session, admin) = (sales.base.session, sales.base.token.as_str());
    let (original, paid) = paid_and_returned_purchase(sales, sale)
        .map_err(|error| format!("CSV_BLOCKED could not prepare a paid and returned purchase: {error}"))?;
    let (reviewer, refund_token) = sales.base.provision(
        "it-supplier-credit-review",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:list",
            "work_item:detail",
            "supplier_payment:detail",
            "supplier_refund:detail",
            "payable_account:detail",
        ],
    )?;
    sales.base.publish_approval("supplier_refund", &reviewer)?;
    let refund = data(
        session,
        admin,
        "POST",
        "/admin/supplier-refunds/commit",
        Some(&json!({
            "source_fact_id":paid["id"], "amount":"2.00", "reason":"已退货款转为供应商贷项",
            "idempotency_key":"it-supplier-credit-create-refund", "source_purchase_order_id": original.purchase_id,
            "settlement_method":"SUPPLIER_CREDIT",
        })),
    )?;
    let refund_id = nonempty(&refund, "id")?;
    let refund_task = open_approval_task(session, &refund_token, "supplier_refund", &refund_id)?;
    let refund_approval = data(
        session,
        &refund_token,
        "POST",
        "/admin/approval-decisions",
        Some(&decision_body(&refund_task, "it-supplier-credit-approve-refund")?),
    )?;
    expect_field(&refund_approval, "instance_status", &json!("APPROVED"))?;
    let credit_id = format!("SC-{refund_id}");

    let purchase_id = nonempty(
        &data(
            session,
            admin,
            "POST",
            &format!("/admin/sales-orders/{}/expense-purchases", nonempty(sale, "id")?),
            Some(&expense_body(&original.supplier_id)),
        )?,
        "purchase_order_id",
    )?;
    let approver = session.login("finance-purchase-approver", session.admin_password())?;
    let purchase =
        PendingPurchase::from_order(session, admin, approver, purchase_id, original.supplier_id.clone())?;
    purchase.approve(&purchase.decision("it-supplier-credit-approve-target-purchase")?)?;
    let approved = purchase.verify_approved("106.00")?;
    let payable_id = nonempty(&approved.payable, "id")?;
    let entry_id = nonempty(&approved.payable["entries"][0], "id")?;
    let cap = if case.id == "TC_2710" { "1.00" } else { "2.00" };
    let draft = data(
        session,
        admin,
        "POST",
        REQUESTS,
        Some(&json!({"data":{
            "supplier_id":original.supplier_id,"payee_bank_account_id":approved.candidate["bank_accounts"][0]["id"],
            "lines":[{"payable_account_id":payable_id,"amount":cap}],"desired_payment_date":"2027-02-01",
            "reason":"审批供应商贷项核销的原采购付款", "attachment_ids":[],
        }})),
    )?;
    let id = nonempty(&draft, "id")?;
    let path = format!("{REQUESTS}/{id}");
    data(
        session,
        admin,
        "POST",
        &format!("{path}/submit"),
        Some(&json!({
            "expected_version":draft["version"], "idempotency_key":"it-supplier-credit-submit-target",
        })),
    )?;
    let payment_approver = session.login("finance-payment-request-approver", session.admin_password())?;
    let approval = open_approval_task(session, &payment_approver, "purchase_payment_request", &id)?;
    data(
        session,
        &payment_approver,
        "POST",
        "/admin/approval-decisions",
        Some(&decision_body(&approval, "it-supplier-credit-approve-target")?),
    )?;
    let before = data(session, admin, "GET", &path, None)?;
    expect_field(&before, "status", &json!("approved"))?;
    expect_money(&before, "total_amount", cap)?;
    let task_id = nonempty(&before, "work_item_id")?;
    let task = data(session, &original.cashier, "GET", &format!("/admin/work-items/{task_id}"), None)?;
    expect_field(&task, "status", &json!("OPEN"))?;
    let credit_path = format!("{path}/supplier-credits");
    let credits = data(session, &original.cashier, "GET", &credit_path, None)?;
    let [credit] = array(&credits, "available supplier credits")? else {
        return Err(format!("expected exactly one true supplier credit: {credits}").into());
    };
    expect_field(credit, "id", &json!(credit_id))?;
    expect_money(credit, "amount", "2.00")?;
    expect_money(credit, "used_amount", "0.00")?;

    let vars = [
        ("purchase_payment_request_id", id.as_str()),
        ("payment_work_item_id", task_id.as_str()),
        ("task_version", task["task_version"].as_str().ok_or("task version must be a string")?),
        ("supplier_credit_id", credit_id.as_str()),
        ("payable_account_id", payable_id.as_str()),
        ("payable_entry_id", entry_id.as_str()),
        ("idempotency_key", "it-use-supplier-credit"),
    ];
    let mut command: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    command["expected_version"] = before["version"].clone();
    let response = session.request(
        &case.method,
        &bind_template(&case.url, &vars)?,
        Some(&original.cashier),
        Some(&command),
        case.expected_status,
    )?;
    let afterward = data(session, admin, "GET", &path, None)?;
    let refreshed_credits = data(session, &original.cashier, "GET", &credit_path, None)?;
    let payable = data(session, admin, "GET", &format!("/admin/payable-accounts/{payable_id}"), None)?;
    original.assert_payment_count(1)?;
    if case.id == "TC_2710" {
        expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
        if afterward != before || refreshed_credits != credits {
            return Err("over-limit credit use altered the approved request or credit balance".into());
        }
        return expect_money(&payable, "settled_total", "0.00");
    }
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response, "data", &json!("SCU-it-use-supplier-credit"))?;
    expect_field(&afterward, "status", &json!("partially_paid"))?;
    expect_field(&refreshed_credits[0], "id", &json!(credit_id))?;
    expect_money(&refreshed_credits[0], "amount", "2.00")?;
    expect_money(&refreshed_credits[0], "used_amount", "1.00")?;
    expect_money(&payable, "settled_total", "1.00")
}

fn verify_allocation(payment: &Value, entry: &str) -> Result<()> {
    verify_allocation_amount(payment, entry, "1.00")
}

fn verify_allocation_amount(payment: &Value, entry: &str, amount: &str) -> Result<()> {
    let [allocation] = array(&payment["allocations"], "actual payment allocations")? else {
        return Err(format!("expected one payment allocation: {payment}").into());
    };
    expect_field(allocation, "payable_entry_id", &json!(entry))?;
    expect_money(allocation, "allocated_amount", amount)
}

fn verify_unpaid(fixture: &Payment<'_>) -> Result<()> {
    let after = fixture.detail()?;
    for field in ["version", "status", "payments", "work_item_id"] {
        expect_field(&after, field, &fixture.request[field])?;
    }
    expect_money(&after["current_lines"][0], "current_reserved_total", "1.00")?;
    fixture.assert_payment_count(0)
}

pub(super) fn alter_frozen_bank(
    session: &TestSession,
    admin: &str,
    supplier: &str,
    bank: &str,
    replace: bool,
) -> Result<()> {
    let path = format!("/admin/suppliers/{supplier}");
    let before = data(session, admin, "GET", &path, None)?;
    let commercial = &before["commercial_profiles"][0];
    let mut body = json!({
        "idempotency_key":"erp-it-change-frozen-supplier-bank",
        "party_no":before["party_no"],"supplier_no":before["supplier_no"],"legal_name":before["legal_name"],
        "expected_party_version":before["party_version"],"expected_supplier_version":before["version"],
        "settlement_mode":commercial["settlement_mode"],"reconciliation_cycle":commercial["reconciliation_cycle"],
        "payment_term_snapshot":commercial["payment_term_snapshot"],"invoice_type":commercial["invoice_type"],
        "invoice_tax_rate":commercial["invoice_tax_rate"],"signing_entity_party_id":commercial["signing_entity_party_id"],
        "payment_entity_party_id":commercial["payment_entity_party_id"],"maintainer_user_id":before["maintainer_user_id"],
        "capability_codes":[],"qualifications":[],"effective_from":"2024-01-01","change_reason":"更新收款账户测试",
    });
    if replace {
        body["bank_account"] = json!({"bank_name":"集成测试替代账户银行","account_number":"88800005678"});
    } else {
        body["bank_routing_number"] = json!("000123456789");
    }
    data(session, admin, "PUT", &format!("/admin/supplier-profiles/{supplier}"), Some(&body))?;
    let after = data(session, admin, "GET", &path, None)?;
    let previous = array(&before["bank_accounts"], "supplier initial bank accounts")?
        .iter()
        .find(|row| row["id"] == bank)
        .ok_or("missing initial frozen bank account")?;
    let accounts = array(&after["bank_accounts"], "supplier changed bank accounts")?;
    let changed =
        accounts.iter().find(|row| row["id"] == bank).ok_or("missing original bank after change")?;
    let old = previous["version"].as_u64().ok_or("missing original bank version")?;
    let new = changed["version"].as_u64().ok_or("missing new bank version")?;
    if new <= old {
        return Err("supplier mutation did not advance the frozen bank account version".into());
    }
    if replace {
        expect_field(changed, "status", &json!("disabled"))?;
        if !accounts
            .iter()
            .any(|row| row["id"] != bank && row["status"] == "active" && row["is_default"] == true)
        {
            return Err(
                format!("disabled frozen account lacks an active alternate default: {accounts:?}").into()
            );
        }
    } else {
        expect_field(changed, "status", &json!("active"))?;
    }
    Ok(())
}

fn close(case: &Case, fixture: &Payment<'_>, before: &Value) -> Result<()> {
    let path = bind_template(&case.url, &[("purchase_payment_request_id", &fixture.id)])?;
    let response = fixture.session.request(
        "POST",
        &path,
        Some(fixture.admin),
        Some(&json!({
            "expected_version":before["version"],"reason":"业务调整，申请终止","idempotency_key":KEY,
        })),
        case.expected_status,
    )?;
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response["data"], "status", &json!("closed"))?;
    let after = fixture.detail()?;
    expect_field(&after, "payments", &before["payments"])?;
    expect_money(&after["current_lines"][0], "current_reserved_total", "0.00")
}

const CONTRACTS: &[(&str, &str, &str)] = &[
    (
        "payable",
        "TC_2521",
        "使用授权可读且已关联历史 PDF 回单的付款样本。success=false，code=BUSINESS_RULE_BLOCKED，提示当前银行回单类型不支持在线预览",
    ),
    (
        "purchase_payment_request",
        "TC_873",
        "success=true，以开放付款任务和同供应商可用贷项执行，data 为新核销标识，回查贷项可用余额减少 1.00。数值版本取对应测试数据的当前值",
    ),
    (
        "purchase_payment_request",
        "TC_2710",
        "已批准银行转账申请行的未付金额为 1.00，供应商贷项本身可用额超过 1.01。以当前任务版本执行，success=false，code=BUSINESS_RULE_BLOCKED，申请与贷项余额均保持",
    ),
    (
        "purchase_payment_request",
        "TC_3444",
        "申请唯一一行批准 1.00、未付，冻结的有效非默认账户 A 版本未变；将默认账户从 B 切换到 C，回查 A 的身份、版本、归属及有效状态均与冻结值一致。由指定出纳填入 A 的冻结 ID 与整数版本、当前申请整数版本和任务版本，上传合法回单。回查付款详情的 payment_recipient 为 A、金额 1.00，有且仅有一笔 1.00 核销和一份回单关联。申请付清，任务完成，B 与 C 均无本次付款。",
    ),
    (
        "purchase_payment_request",
        "TC_3442",
        "独立准备已批准未付申请、开放出纳任务和 1.00 占用。冻结账户为 A，供应商另有有效默认账户 B。批准后停用 A。由当前出纳使用 A 的冻结 ID 与版本、重新读取的申请整数版本和当前任务版本，使用新操作号上传有效回单。申请及开放任务保持，原占用 1.00，净已付 0.00；回查没有新增付款、核销或回单关联，B 未收款。",
    ),
    (
        "purchase_payment_request",
        "TC_3443",
        "独立准备已批准未付申请、开放出纳任务和 1.00 占用。冻结账户为 A，供应商另有有效默认账户 B。批准后更新 A 的开户资料，A 仍有效但版本增加。由当前出纳使用 A 的冻结 ID 与版本、重新读取的申请整数版本和当前任务版本，使用新操作号上传有效回单。申请及开放任务保持，原占用 1.00，净已付 0.00；回查没有新增付款、核销或回单关联，B 未收款。",
    ),
    ("payable", "TC_737", "success=true，data.items 只含该供应商的可见付款记录，返回 total 和 scope_version"),
    ("payable", "TC_739", "success=true，data 返回指定付款记录及可见核销分配"),
    (
        "payable",
        "TC_740",
        "以带有合规 PNG 回单的付款执行，Content-Type=image/png，Cache-Control=private, no-store，字节与原文件一致",
    ),
    ("purchase_order", "TC_801", "success=true，data 为付款数组，包含该采购单已核销的付款记录"),
    ("purchase_order", "TC_802", "以该采购单关联付款执行，返回回单字节及附件下载头"),
    (
        "purchase_payment_request",
        "TC_870",
        "success=true，以可关闭且仍有剩余的申请执行，data.status=closed，未支付余额解除占用。数值版本取对应测试数据的当前值",
    ),
    (
        "purchase_payment_request",
        "TC_872",
        "success=true，以符合当前办理条件的付款申请执行，data 返回同供应商可用贷项数组",
    ),
    (
        "purchase_payment_request",
        "TC_875",
        "success=true，以负责开放付款任务的出纳及准确版本执行，data 返回完整测试账号，产生敏感数据查看审计。数值版本取对应测试数据的当前值",
    ),
    (
        "purchase_payment_request",
        "TC_877",
        "success=true，以已批准申请、开放付款任务及当前冻结账号版本执行，data 返回已过账付款，金额 1.00 并核销对应分录。数值版本取对应测试数据的当前值",
    ),
    (
        "purchase_payment_request",
        "TC_881",
        "以申请绑定的当前材料执行，返回字节，Content-Disposition 为 attachment",
    ),
    (
        "purchase_payment_request",
        "TC_882",
        "以绑定且通过安全检查的 PDF 材料执行，返回其字节，Content-Type=application/pdf，Content-Disposition 包含 inline",
    ),
    (
        "purchase_payment_request",
        "TC_884",
        "以有文件上传和付款办理权限的账号执行。success=false，code=INVALID_REQUEST，提示付款命令与申请不一致，无付款记录",
    ),
    (
        "purchase_payment_request",
        "TC_885",
        "以第一版历史提交已关联该材料且有历史材料读取权限的样本执行。响应字节与历史附件一致，Content-Type=application/octet-stream，Content-Disposition=attachment",
    ),
    (
        "purchase_payment_request",
        "TC_2704",
        "已付清且没有未核销预存款占用，使用有关闭资格的原办理链路。data.status=closed，净已付金额及原付款记录保持不变，新增释放额度为零",
    ),
    (
        "purchase_payment_request",
        "TC_2705",
        "以能读取该已批准申请但不具备付款执行岗位权限的测试账号执行。code=PERMISSION_DENIED，申请版本、应付占用、付款以及凭证关系统计保持原值",
    ),
    (
        "purchase_payment_request",
        "TC_2706",
        "第一次付款已过账。以原付款人和相同申请、任务、账户、版本、业务数据和回单字节重试，data.id 为原付款记录，净已付及核销只增加一次",
    ),
    (
        "purchase_payment_request",
        "TC_2708",
        "样本供应商可见且所有应付余额已占用或结清，success=true，items=[]、total=0",
    ),
    (
        "purchase_payment_request",
        "TC_2709",
        "绑定的 PDF 材料通过当前授权及文件完整性检查。响应 Cache-Control=private, no-store，X-Content-Type-Options=nosniff，Content-Disposition=inline",
    ),
    (
        "purchase_payment_request",
        "TC_2711",
        "以批准的银行转账申请、原执行任务和版本执行。success=false，code=INVALID_REQUEST，提示原申请未选择供应商预存款方式，无预存款扣减及核销",
    ),
];
