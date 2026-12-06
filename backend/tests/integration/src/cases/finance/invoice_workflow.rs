//! Sales invoice request approval, execution, and attached PDF readback.

use serde_json::{Value, json};

use crate::cases::commerce::fixtures::{CUSTOMER_NAME, Multipart, PDF, SalesFixture};
use crate::cases::sales_returns::ReturnShipment;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::financial_attachments::{Attachment, download, multipart_command, pdf_case, verify_file};
use super::purchase_fixtures::{decision_body, open_approval_task, process_resource_grants};
use super::{
    array, assign_home_department, data, doc_request, expect_money, expected_error, nonempty,
    provision_account, publish_single_node_approval, scenario,
};

const REQUESTS: &str = "/admin/sales-invoice-requests";
const INVOICES: &str = "/admin/invoices";
const BUYER_TAX: &str = "91310115MA1K00000X";
const SELLER_TAX: &str = "91310115MA1K00001X";
const SELLER_NAME: &str = "集成测试商务结算公司";
const INVOICE_NO: &str = "20261120000087654389";
const SUBMIT_KEY: &str = "erp-it-sales-invoice-submit";
const COMMIT_KEY: &str = "erp-it-sales-invoice-commit";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(module, id, contract)| scenario(module, id, contract, run)).collect()
}

pub(in crate::cases) struct Billing<'a> {
    session: &'a TestSession,
    admin: &'a str,
    pub sale_id: String,
    pub account_id: String,
    party_id: String,
    pub approver: String,
    pub issuer: String,
}

impl<'a> Billing<'a> {
    pub fn new(
        session: &'a TestSession,
        admin: &'a str,
        sales: &SalesFixture<'a>,
        quantity: u64,
    ) -> Result<Self> {
        let sale = sales.create_effective("ERP-IT-SALES-INVOICE-SALE", quantity)?;
        Self::for_effective_sale(session, admin, sales, &sale)
    }

    fn for_effective_sale(
        session: &'a TestSession,
        admin: &'a str,
        sales: &SalesFixture<'a>,
        sale: &Value,
    ) -> Result<Self> {
        let sale_id = nonempty(sale, "id")?;
        let page = data(
            session,
            admin,
            "GET",
            &format!("/admin/receivable-accounts?sales_order_id={sale_id}"),
            None,
        )?;
        let [account] = array(&page["items"], "receivable of an effective sale")? else {
            return Err(format!("expected exactly one account: {page}").into());
        };
        let account_id = nonempty(account, "id")?;
        let party_id = nonempty(account, "counterparty_party_id")?;
        let buyer_path = format!("/admin/parties/{party_id}");
        let buyer = data(session, admin, "GET", &buyer_path, None)?;
        expect_field(&buyer["current_revision"], "legal_name", &json!(CUSTOMER_NAME))?;
        data(
            session,
            admin,
            "PUT",
            &buyer_path,
            Some(&json!({
                "version":buyer["version"],"legal_name":CUSTOMER_NAME,"unified_credit_code":BUYER_TAX,"change_reason":"完善开票登记档案",
            })),
        )?;
        let seller_path = format!("/admin/companies/{}", sales.company_id);
        let seller = data(session, admin, "GET", &seller_path, None)?;
        expect_field(&seller, "legal_name", &json!(SELLER_NAME))?;
        data(
            session,
            admin,
            "PUT",
            &seller_path,
            Some(&json!({
                "version":seller["version"],"party_no":seller["party_no"],"legal_name":SELLER_NAME,
                "unified_credit_code":SELLER_TAX,"status":"active",
            })),
        )?;
        let approver_name = "finance-invoice-approver";
        let approver_id = provision_account(
            session,
            admin,
            approver_name,
            &[
                "sales_invoice_request:detail",
                "approval_instance:read",
                "approval_instance:decide",
                "work_item:list",
                "work_item:detail",
            ],
        )?;
        assign_home_department(session, admin, &approver_id)?;
        publish_single_node_approval(session, admin, "sales_invoice_request", &approver_id)?;
        let approver = session.login(approver_name, session.admin_password())?;
        let issuer_name = "finance-assigned-invoice-issuer";
        let issuer_id = provision_account(
            session,
            admin,
            issuer_name,
            &[
                "receivable_account:list",
                "receivable_account:detail",
                "invoice:list",
                "invoice:detail",
                "invoice:create",
                "invoice:post",
                "invoice:reverse",
                "sales_return_case:detail",
                "sales_invoice_request:list",
                "sales_invoice_request:detail",
                "work_item:list",
                "work_item:detail",
                "file_asset:upload",
            ],
        )?;
        assign_home_department(session, admin, &issuer_id)?;
        data(
            session,
            admin,
            "POST",
            "/admin/finance-responsibility-rules",
            Some(&json!({
                "operation":"SALES_INVOICE","scope":"DEFAULT","owner_user_ids":[issuer_id],"strategy":"ROUND_ROBIN","status":"active",
            })),
        )?;
        let issuer = session.login(issuer_name, session.admin_password())?;
        Ok(Self { session, admin, sale_id, account_id, party_id, approver, issuer })
    }

    fn detail(&self, id: &str) -> Result<Value> {
        self.detail_as(id, self.admin)
    }

    fn detail_as(&self, id: &str, token: &str) -> Result<Value> {
        data(self.session, token, "GET", &format!("{REQUESTS}/{id}"), None)
    }

    fn amounts(&self) -> Result<Value> {
        data(self.session, self.admin, "GET", &format!("{REQUESTS}/amounts/{}", self.account_id), None)
    }

    pub fn submit(&self, amount: &str, key: &str) -> Result<Value> {
        let submitted = data(
            self.session,
            self.admin,
            "POST",
            &format!("{REQUESTS}/submit"),
            Some(&json!({
                "receivable_account_id":self.account_id,"data":invoice_data(amount),"idempotency_key":key,
            })),
        )?;
        expect_field(&submitted, "status", &json!("in_approval"))?;
        Ok(submitted)
    }

    pub fn decide(&self, id: &str, approval: &Value, outcome: &str) -> Result<Value> {
        let mut command = decision_body(approval, "erp-it-sales-invoice-approval")?;
        command["decision"] = json!(outcome);
        if outcome == "REJECT" {
            command["reason"] = json!("测试开票资料应退回");
        }
        data(self.session, &self.approver, "POST", "/admin/approval-decisions", Some(&command))?;
        process_resource_grants(self.session)?;
        self.detail_as(id, if outcome == "APPROVE" { &self.issuer } else { self.admin })
    }

    pub fn approval_task(&self, id: &str) -> Result<Value> {
        open_approval_task(self.session, &self.approver, "sales_invoice_request", id)
    }

    pub fn execution_task(&self, request: &Value) -> Result<Value> {
        expect_field(request, "status", &json!("approved"))?;
        let id = nonempty(request, "work_item_id")?;
        let task = data(self.session, &self.issuer, "GET", &format!("/admin/work-items/{id}"), None)?;
        expect_field(&task, "status", &json!("OPEN"))?;
        expect_field(&task, "business_object_id", &json!(self.account_id))?;
        expect_field(&task, "reason_code", &json!("SALES_INVOICE_REQUEST_APPROVED"))?;
        Ok(task)
    }

    fn draft_invoice(&self) -> Value {
        json!({
            "invoice_direction":"sales","invoice_kind":"blue","party_id":self.party_id,"invoice_no":INVOICE_NO,
            "invoice_date":"2026-11-20","gross_amount":"106.00","net_amount":"100.00","tax_amount":"6.00",
        })
    }

    fn alloc(&self) -> Value {
        json!([{"receivable_account_id":self.account_id,"allocated_gross_amount":"106.00","allocated_net_amount":"100.00","allocated_tax_amount":"6.00"}])
    }

    fn invoice_with_pdf(&self, task: &Value) -> Result<Value> {
        let path = format!("{INVOICES}/commit-with-files");
        let body = json!({
            "work_item_id":task["id"],"expected_task_version":task["task_version"],"invoice":self.draft_invoice(),
            "allocations":self.alloc(),"idempotency_key":COMMIT_KEY,"attachment_asset_ids":["pending-file:invoice"],
        });
        let response = multipart_command(
            self.session,
            &self.issuer,
            &path,
            &body,
            Attachment {
                reference: "pending-file:invoice",
                filename: "test-invoice.pdf",
                mime: "application/pdf",
                content: PDF,
            },
        )?;
        response.expect_status("POST", &path, 200)?;
        let response = response.json()?;
        expect_field(&response, "success", &json!(true))?;
        Ok(response["data"].clone())
    }
}

fn invoice_data(amount: &str) -> Value {
    json!({
        "amount":amount,"invoice_title":CUSTOMER_NAME,"tax_number":BUYER_TAX,"invoice_content":"服务费",
        "reason":"按合同开票","lines":[{"content":"服务费","quantity":"1","unit_price":amount}],
    })
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    if matches!(case.id.as_str(), "TC_923" | "TC_931" | "TC_2228") {
        return red_invoice(case, session);
    }
    let mut sales =
        SalesFixture::new(session).map_err(|error| format!("CSV_BLOCKED sales fixture: {error}"))?;
    let admin = session.login_admin()?;
    let quantity =
        if matches!(case.id.as_str(), "TC_918" | "TC_3434" | "TC_3435" | "TC_3445") { 5 } else { 6 };
    let billing = Billing::new(session, &admin, &sales, quantity)
        .map_err(|error| format!("CSV_BLOCKED sales invoice fixture: {error}"))?;
    if case.id == "TC_2227" {
        return deduplicate_sales_invoice_files(case, &billing);
    }
    let mut vars = vec![
        ("sales_order_id", billing.sale_id.as_str()),
        ("receivable_account_id", billing.account_id.as_str()),
        ("party_id", billing.party_id.as_str()),
        ("invoice_title", CUSTOMER_NAME),
        ("tax_number", BUYER_TAX),
        ("invoice_no", INVOICE_NO),
        ("idempotency_key", SUBMIT_KEY),
    ];
    let starting = billing.amounts()?;
    if matches!(case.id.as_str(), "TC_3435" | "TC_3445") {
        return switch_invoice_party(case, &mut sales, &billing, &starting);
    }
    if case.id == "TC_2745" {
        let list = format!("{INVOICES}?invoice_direction=sales&page=1&page_size=10");
        let earlier = data(session, &admin, "GET", &list, None)?;
        let stale = nonempty(&earlier, "scope_version")?;
        let invoice = data(session, &admin, "POST", INVOICES, Some(&billing.draft_invoice()))?;
        let fresh = data(session, &admin, "GET", &list, None)?;
        let invoice_id = nonempty(&invoice, "id")?;
        if !array(&fresh["items"], "new invoice list snapshot")?.iter().any(|row| row["id"] == invoice_id) {
            return Err("CSV_BLOCKED the posted fixture update did not enter the invoice list scope".into());
        }
        let response = doc_request(session, case, &admin, &[("stale_scope_version", &stale)])?;
        expected_error(&response, "DATA_SCOPE_CHANGED")?;
        let message = nonempty(&response, "errorMessage")?;
        return if message.contains("第一页") {
            Ok(())
        } else {
            Err(format!("stale scope did not advise starting on page one: {message}").into())
        };
    }
    if case.id == "TC_918" {
        let response = doc_request(session, case, &admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        return verify_amounts(&billing, &response["data"], ["0.00", "0.00", "0.00", "100.00"]);
    }
    if case.id == "TC_925" {
        let response = pdf_case(case, session, &admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        let draft = &response["data"];
        expect_field(draft, "status", &json!("draft"))?;
        invoice_asset(&billing, &nonempty(draft, "id")?)?;
        return Ok(());
    }
    if case.id == "TC_2739" {
        let response = doc_request(session, case, &admin, &vars)?;
        expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
        verify_amounts(&billing, &billing.amounts()?, ["0.00", "0.00", "0.00", "120.00"])?;
        let list =
            data(session, &admin, "GET", &format!("{REQUESTS}?sales_order_id={}", billing.sale_id), None)?;
        return expect_field(&list, "total", &json!(0));
    }
    if case.id == "TC_2746" {
        let held = billing.submit("120.00", "erp-it-sales-invoice-hold-all")?;
        let held_id = nonempty(&held, "id")?;
        let task = billing.approval_task(&held_id)?;
        let response = doc_request(session, case, &admin, &vars)?;
        expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
        expect_field(&billing.approval_task(&held_id)?, "id", &task["id"])?;
        return verify_amounts(&billing, &billing.amounts()?, ["120.00", "0.00", "0.00", "0.00"]);
    }
    if case.id == "TC_3434" {
        let first = billing.submit("30.00", "erp-it-invoice-reserve-first")?;
        let second = billing.submit("40.00", "erp-it-invoice-reserve-second")?;
        let first_id = nonempty(&first, "id")?;
        let second_id = nonempty(&second, "id")?;
        if first_id == second_id || first_id == billing.account_id || second_id == billing.account_id {
            return Err("opening both reservations did not produce two independent request IDs".into());
        }
        billing.decide(&second_id, &billing.approval_task(&second_id)?, "APPROVE")?;
        let response = doc_request(session, case, &admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        expect_field(&billing.detail(&first_id)?, "status", &json!("in_approval"))?;
        return verify_amounts(&billing, &response["data"], ["30.00", "40.00", "0.00", "30.00"]);
    }
    let submitted = if case.id == "TC_916" {
        let response = doc_request(session, case, &admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        billing.submit("106.00", SUBMIT_KEY)?
    };
    let id = nonempty(&submitted, "id")?;
    let approval = billing.approval_task(&id)?;
    expect_field(&submitted, "receivable_account_id", &json!(billing.account_id))?;
    expect_money(&submitted["data"], "amount", "106.00")?;
    vars.push(("invoice_request_id", &id));
    match case.id.as_str() {
        "TC_916" => verify_amounts(&billing, &billing.amounts()?, ["106.00", "0.00", "0.00", "14.00"]),
        "TC_914" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let rows = &response["data"]["items"];
            let [request] = array(rows, "visible sales invoice requests")? else {
                return Err(format!("expected one invoice request: {rows}").into());
            };
            expect_field(request, "id", &json!(id))?;
            expect_field(request, "sales_order_id", &json!(billing.sale_id))
        },
        "TC_938" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(id))?;
            expect_field(&response["data"], "sales_order_id", &json!(billing.sale_id))?;
            expect_field(&response["data"], "data", &submitted["data"])
        },
        "TC_2740" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(id))?;
            expect_field(&billing.approval_task(&id)?, "id", &approval["id"])?;
            verify_amounts(&billing, &billing.amounts()?, ["106.00", "0.00", "0.00", "14.00"])
        },
        "TC_2741" => {
            let rejected = billing.decide(&id, &approval, "REJECT")?;
            expect_field(&rejected, "status", &json!("rejected"))?;
            let mut vars = vars.to_vec();
            vars[6] = ("idempotency_key", "erp-it-invoice-new-submit-no-version");
            let response = doc_request(session, case, &admin, &vars)?;
            expected_error(&response, "INVALID_REQUEST")?;
            expect_field(&billing.detail(&id)?, "version", &rejected["version"])?;
            expect_field(&billing.amounts()?, "available_amount", &starting["available_amount"])
        },
        "TC_939" | "TC_943" | "TC_2742" => {
            let current = billing.detail(&id)?;
            let cancel = data(
                session,
                &admin,
                "POST",
                &format!("{REQUESTS}/{id}/cancel"),
                Some(&json!({
                    "expected_version":current["version"],"reason":"需变更开票资料","idempotency_key":"erp-it-invoice-cancel",
                })),
            )?;
            expect_field(&cancel, "status", &json!("draft"))?;
            let item = nonempty(&approval, "id")?;
            let closed = data(session, &admin, "GET", &format!("/admin/work-items/{item}"), None)?;
            expect_field(&closed, "status", &json!("CLOSED"))?;
            if case.id == "TC_939" {
                return expect_field(&billing.amounts()?, "available_amount", &starting["available_amount"]);
            }
            let path = bind_template(&case.url, &vars)?;
            let version = cancel["version"].as_u64().ok_or("cancelled invoice draft lacks version")?;
            let mut command: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
            command["expected_version"] = json!(if case.id == "TC_2742" { version - 1 } else { version });
            let response =
                session.request("PUT", &path, Some(&admin), Some(&command), case.expected_status)?;
            if case.id == "TC_2742" {
                expected_error(&response, "CONFLICT")?;
                return expect_field(&billing.detail(&id)?, "data", &cancel["data"]);
            }
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"]["data"], "invoice_title", &json!(CUSTOMER_NAME))?;
            expect_money(&response["data"]["data"], "amount", "106.00")
        },
        _ => execution(case, &billing, &id, &approval, &vars),
    }
}

fn deduplicate_sales_invoice_files(case: &Case, billing: &Billing<'_>) -> Result<()> {
    let request = billing.submit("106.00", "it-invoice-file-dedup-submit")?;
    let request_id = nonempty(&request, "id")?;
    let approval = billing.approval_task(&request_id)?;
    let approved = billing.decide(&request_id, &approval, "APPROVE")?;
    let task = billing.execution_task(&approved)?;
    let allocation = json!({"receivable_account_id":billing.account_id,
        "allocated_gross_amount":"53.00","allocated_net_amount":"50.00","allocated_tax_amount":"3.00"});
    let mut documents = Multipart::default();
    documents.text("command", &json!({
        "work_item_id":task["id"],"expected_task_version":task["task_version"],"invoice":billing.draft_invoice(),
        "allocations":[allocation, allocation], "idempotency_key":"it-invoice-document-dedup",
        "attachment_asset_ids":["pending-file:primary","pending-file:quarantine"],
    }).to_string());
    documents.file("pending-file:primary", "primary-invoice.pdf", "application/pdf", PDF);
    let mut distinct_pdf = PDF.to_vec();
    distinct_pdf.push(b'\n');
    documents.file("pending-file:quarantine", "secondary-invoice.pdf", "application/pdf", &distinct_pdf);
    let path = format!("{INVOICES}/commit-with-files");
    let invoice = documents.send(billing.session, "POST", &path, &billing.issuer)?;
    invoice
        .expect_status("POST", &path, 200)
        .map_err(|error| format!("CSV_BLOCKED formal invoice with two allocations and two files: {error}"))?;
    let report = invoice.json()?;
    expect_field(&report, "success", &json!(true))?;
    let invoice = &report["data"];
    expect_field(invoice, "status", &json!("registered"))?;
    let invoice_id = nonempty(invoice, "id")?;
    let [first, second] = array(&invoice["allocations"], "invoice allocations")? else {
        return Err("expected two persisted allocations on the same issued invoice".into());
    };
    for line in [first, second] {
        expect_field(line, "receivable_account_id", &json!(billing.account_id))?;
        expect_money(line, "allocated_gross_amount", "53.00")?;
    }
    let invoice_files =
        data(billing.session, billing.admin, "GET", &format!("{INVOICES}/{invoice_id}/files"), None)?;
    let files = array(&invoice_files, "issued invoice files")?;
    if files.len() != 2 {
        return Err(format!("expected two registered invoice attachments, received {files:?}").into());
    }
    let attachment_id = |name| -> Result<String> {
        let file = files.iter().find(|file| file["file_name"] == name).ok_or("invoice attachment missing")?;
        nonempty(file, "file_asset_id")
    };
    let retained = attachment_id("primary-invoice.pdf")?;
    let quarantined = attachment_id("secondary-invoice.pdf")?;
    let asset_path = format!("/admin/file-assets/{quarantined}");
    let asset = data(billing.session, billing.admin, "GET", &asset_path, None)?;
    let scan = data(
        billing.session,
        billing.admin,
        "PUT",
        &format!("{asset_path}/scan-result"),
        Some(&json!({
            "version":asset["version"],"security_scan_status":"quarantined",
        })),
    )?;
    expect_field(&scan, "security_scan_status", &json!("quarantined"))?;
    let body = doc_request(billing.session, case, billing.admin, &[("sales_order_id", &billing.sale_id)])?;
    expect_field(&body, "success", &json!(true))?;
    let visible =
        verify_file(&body["data"], &invoice_id, "primary-invoice.pdf", "application/pdf", PDF.len())?;
    if visible != retained {
        return Err("the sales-order file listing returned a different attachment".into());
    }
    let metadata = &body["data"][0];
    for field in ["object_key", "storage_key", "gross_amount", "invoice_gross_amount", "total_amount"] {
        if metadata.get(field).is_some() {
            return Err(format!("sales-order file metadata exposed {field}").into());
        }
    }
    Ok(())
}

fn execution(
    case: &Case,
    billing: &Billing<'_>,
    id: &str,
    approval: &Value,
    vars: &[(&str, &str)],
) -> Result<()> {
    let request = billing.decide(id, approval, "APPROVE")?;
    let task = billing.execution_task(&request)?;
    let (session, admin, issuer) = (billing.session, billing.admin, billing.issuer.as_str());
    if case.id == "TC_941" {
        let path = bind_template(&case.url, vars)?;
        let response = data(
            session,
            admin,
            "POST",
            &path,
            Some(&json!({
                "expected_version":request["version"],"reason":"已明确无需继续开票","idempotency_key":"erp-it-close-invoice-request",
            })),
        )?;
        expect_field(&response, "status", &json!("closed"))?;
        return verify_amounts(billing, &billing.amounts()?, ["0.00", "0.00", "0.00", "120.00"]);
    }
    let task_id = nonempty(&task, "id")?;
    let version = nonempty(&task, "task_version")?;
    let mut vars = vars.to_vec();
    vars.extend([("invoice_work_item_id", task_id.as_str()), ("task_version", version.as_str())]);
    vars[6] = ("idempotency_key", COMMIT_KEY);
    let with_file = matches!(
        case.id.as_str(),
        "TC_927" | "TC_929" | "TC_521" | "TC_522" | "TC_531" | "TC_532" | "TC_533" | "TC_538"
    );
    let invoice = match case.id.as_str() {
        "TC_919" | "TC_2744" => {
            let response = doc_request(session, case, issuer, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            response["data"].clone()
        },
        "TC_921" => {
            let draft = data(session, issuer, "POST", INVOICES, Some(&billing.draft_invoice()))?;
            let draft_id = nonempty(&draft, "id")?;
            let mut post_vars = vars.clone();
            post_vars.push(("invoice_id", &draft_id));
            let response = doc_request(session, case, issuer, &post_vars)?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(draft_id))?;
            response["data"].clone()
        },
        "TC_927" => {
            let response = pdf_case(case, session, issuer, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            response["data"].clone()
        },
        "TC_929" => {
            let command = json!({
                "work_item_id":task_id,"expected_task_version":version,"expected_request_version":request["version"],
                "attachment_asset_ids":["pending-file:invoice"],"idempotency_key":COMMIT_KEY,
            });
            let response = multipart_command(
                session,
                issuer,
                &case.url,
                &command,
                Attachment {
                    reference: "pending-file:invoice",
                    filename: "test-invoice.pdf",
                    mime: "application/pdf",
                    content: PDF,
                },
            )?;
            response.expect_status(&case.method, &case.url, case.expected_status)?;
            let response = response.json()?;
            expect_field(&response, "success", &json!(true))?;
            response["data"].clone()
        },
        _ => billing.invoice_with_pdf(&task)?,
    };
    let invoice_id = nonempty(&invoice, "id")?;
    expect_field(&invoice, "status", &json!("registered"))?;
    expect_field(&invoice, "sales_invoice_request_id", &json!(id))?;
    expect_money(&invoice, "gross_amount", "106.00")?;
    let [allocation] = array(&invoice["allocations"], "sales invoice allocations")? else {
        return Err(format!("expected one invoice allocation: {invoice}").into());
    };
    expect_field(allocation, "receivable_account_id", &json!(billing.account_id))?;
    expect_money(allocation, "allocated_gross_amount", "106.00")?;
    expect_field(&billing.detail(id)?, "status", &json!("completed"))?;
    verify_amounts(billing, &billing.amounts()?, ["0.00", "0.00", "106.00", "14.00"])?;
    if case.id == "TC_2744" {
        let replay = doc_request(session, case, issuer, &vars)?;
        expect_field(&replay, "success", &json!(true))?;
        expect_field(&replay["data"], "id", &json!(invoice_id))?;
        expect_field(&replay["data"], "allocations", &invoice["allocations"])?;
        return verify_amounts(billing, &billing.amounts()?, ["0.00", "0.00", "106.00", "14.00"]);
    }
    if !with_file {
        return Ok(());
    }
    let asset = invoice_asset(billing, &invoice_id)?;
    vars.extend([("invoice_id", invoice_id.as_str()), ("asset_id", asset.as_str())]);
    let path = bind_template(&case.url, &vars)?;
    match case.id.as_str() {
        "TC_521" => {
            let files = data(session, admin, "GET", &path, None)?;
            let linked = verify_file(&files, &invoice_id, "test-invoice.pdf", "application/pdf", PDF.len())?;
            if linked == asset { Ok(()) } else { Err("sales order linked a different invoice file".into()) }
        },
        "TC_531" => {
            let invoices = data(session, admin, "GET", &path, None)?;
            let [row] = array(&invoices, "invoices of completed request")? else {
                return Err(format!("expected only the registered blue invoice: {invoices}").into());
            };
            expect_field(row, "invoice_id", &json!(invoice_id))?;
            let linked =
                verify_file(&row["files"], &invoice_id, "test-invoice.pdf", "application/pdf", PDF.len())?;
            if linked == asset { Ok(()) } else { Err("invoice application linked a different file".into()) }
        },
        "TC_522" | "TC_532" => download(session, admin, &path, PDF, "application/pdf", "attachment"),
        "TC_533" | "TC_538" => {
            let response = doc_request(session, case, admin, &vars)?;
            expected_error(&response, "NOT_FOUND")?;
            expect_field(&response, "data", &Value::Null)
        },
        _ => Ok(()),
    }
}

fn switch_invoice_party(
    case: &Case,
    sales: &mut SalesFixture<'_>,
    original: &Billing<'_>,
    initial: &Value,
) -> Result<()> {
    verify_amounts(original, initial, ["0.00", "0.00", "0.00", "100.00"])?;
    let (session, admin) = (original.session, original.admin);
    let mut draft = sales.editable_draft(1);
    let (amount, buyer, tax, seller, seller_tax) = if case.id == "TC_3435" {
        let pending = original.submit("30.00", "erp-it-source-invoice-pending")?;
        let approved = original.submit("40.00", "erp-it-source-invoice-approved")?;
        let first = nonempty(&pending, "id")?;
        let second = nonempty(&approved, "id")?;
        original.decide(&second, &original.approval_task(&second)?, "APPROVE")?;
        expect_field(&original.approval_task(&first)?, "status", &json!("OPEN"))?;
        verify_amounts(original, &original.amounts()?, ["30.00", "40.00", "0.00", "30.00"])?;
        let seller = "第二我方开票公司";
        let seller_tax = "91310115MA1K00002X";
        let accounted = data(
            session,
            admin,
            "POST",
            "/admin/companies",
            Some(&json!({
                "party_no":"ERP-IT-SECOND-INVOICE-COMPANY","legal_name":seller,"unified_credit_code":seller_tax,"status":"active",
            })),
        )?;
        draft["no_contract_terms"]["settlement_party_id"] = accounted["id"].clone();
        ("50.00", CUSTOMER_NAME, BUYER_TAX, seller, seller_tax)
    } else {
        let buyer = "第二开票采购方";
        let tax = "91310115MA1K00003X";
        let party = data(
            session,
            admin,
            "POST",
            "/admin/parties",
            Some(&json!({
                "party_no":"ERP-IT-OTHER-INVOICE-BUYER","legal_name":buyer,"unified_credit_code":tax,"change_reason":"集成开票归属夹具",
            })),
        )?;
        let customer = data(
            session,
            admin,
            "POST",
            "/admin/customers",
            Some(&json!({
                "party_id":party["id"],"customer_no":"ERP-IT-OTHER-INVOICE-CUSTOMER","valid_from":"2026-01-01","change_reason":"集成开票归属夹具",
            })),
        )?;
        sales.base.customer_id = nonempty(&customer, "id")?;
        ("80.00", buyer, tax, SELLER_NAME, SELLER_TAX)
    };
    draft["lines"][0]["goods"]["unit_price_gross"] = json!(amount);
    let effective = sales.create_effective_with_draft("ERP-IT-OTHER-INVOICE-PARTY", &draft)?;
    let id = nonempty(&effective, "id")?;
    let page = data(session, admin, "GET", &format!("/admin/receivable-accounts?sales_order_id={id}"), None)?;
    let [row] = array(&page["items"], "receivable of second approved sale")? else {
        return Err(format!("expected exactly one second-sale receivable: {page}").into());
    };
    let account = nonempty(row, "id")?;
    if account == original.account_id {
        return Err("second sale did not create an independently identified receivable".into());
    }
    let response = doc_request(session, case, admin, &[("receivable_account_id", &account)])?;
    expect_field(&response, "success", &json!(true))?;
    let summary = &response["data"];
    expect_field(summary, "receivable_account_id", &json!(account))?;
    expect_field(summary, "can_submit", &json!(true))?;
    for (key, value) in [
        ("invoice_title", buyer),
        ("tax_number", tax),
        ("seller_name", seller),
        ("seller_tax_number", seller_tax),
    ] {
        expect_field(summary, key, &json!(value))?;
    }
    expect_money(summary, "available_amount", amount)?;
    for key in ["pending_amount", "approved_remaining_amount", "invoiced_amount"] {
        expect_money(summary, key, "0.00")?;
    }
    Ok(())
}

fn red_invoice(case: &Case, session: &TestSession) -> Result<()> {
    const RED_NO: &str = "20261120000087654390";
    let shipment = ReturnShipment::new(session, "2", false, "100.00")
        .map_err(|error| format!("CSV_BLOCKED shipped and accepted invoice sale: {error}"))?;
    let admin = session.login_admin()?;
    let sale = shipment.stock.sales.order(&shipment.stock.sale_id)?;
    let billing = Billing::for_effective_sale(session, &admin, &shipment.stock.sales, &sale)?;
    let request = billing.submit("106.00", SUBMIT_KEY)?;
    let request_id = nonempty(&request, "id")?;
    let approved = billing.decide(&request_id, &billing.approval_task(&request_id)?, "APPROVE")?;
    let task = billing.execution_task(&approved)?;
    let blue = billing.invoice_with_pdf(&task)?;
    let blue_id = nonempty(&blue, "id")?;
    expect_field(&blue, "status", &json!("registered"))?;
    expect_field(&blue, "sales_invoice_request_id", &json!(request_id))?;

    let draft = shipment.draft("1", false)?;
    let return_id = nonempty(&draft, "id")?;
    shipment.submit(&draft)?;
    shipment.approve(&return_id)?;
    shipment.inspect(&return_id, 1, false)?;
    process_resource_grants(session)?;
    let queue = data(
        session,
        &billing.issuer,
        "GET",
        &format!(
            "/admin/work-items?scope=mine&work_item_type=SALES_RETURN_RED_INVOICE&sales_order_ids={}",
            billing.sale_id
        ),
        None,
    )?;
    let [red_task] = array(&queue["items"], "open sales return red invoice tasks")? else {
        return Err(format!(
            "CSV_BLOCKED expected one actual red invoice task after receiving the return: {queue}"
        )
        .into());
    };
    expect_field(red_task, "status", &json!("OPEN"))?;
    let vars = [
        ("invoice_id", blue_id.as_str()),
        ("red_invoice_no", RED_NO),
        ("receivable_account_id", billing.account_id.as_str()),
        ("sales_return_case_id", return_id.as_str()),
        ("idempotency_key", "erp-it-invoice-red"),
        ("invoice_request_id", request_id.as_str()),
    ];
    let red = match case.id.as_str() {
        "TC_923" => {
            let response = doc_request(session, case, &billing.issuer, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            response["data"].clone()
        },
        "TC_931" => {
            let response = pdf_case(case, session, &billing.issuer, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            response["data"].clone()
        },
        _ => data(
            session,
            &billing.issuer,
            "POST",
            &format!("{INVOICES}/{blue_id}/red-issue"),
            Some(&json!({
                "invoice_no":RED_NO,"amount":"1.00","receivable_account_id":billing.account_id,"sales_return_case_id":return_id,
                "reason":"原票对应项目调整","idempotency_key":"erp-it-invoice-red",
            })),
        )?,
    };
    let red_id = nonempty(&red, "id")?;
    expect_field(&red, "invoice_kind", &json!("red"))?;
    expect_field(&red, "status", &json!("registered"))?;
    expect_field(&red, "original_invoice_id", &json!(blue_id))?;
    let posted = data(session, &admin, "GET", &format!("{INVOICES}/{red_id}"), None)?;
    expect_field(&posted, "id", &json!(red_id))?;
    expect_field(&posted, "original_invoice_id", &json!(blue_id))?;
    if case.id == "TC_931" {
        invoice_asset(&billing, &red_id)?;
    }
    if case.id == "TC_2228" {
        let mut unrelated_draft = billing.draft_invoice();
        unrelated_draft["invoice_no"] = json!("20261120000087654391");
        let draft = data(session, &admin, "POST", INVOICES, Some(&unrelated_draft))?;
        expect_field(&draft, "status", &json!("draft"))?;
        let response = doc_request(session, case, &admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        let [first, second] = array(&response["data"], "registered blue and red invoices of the request")?
        else {
            return Err(format!("expected two registered invoices only: {response}").into());
        };
        expect_field(first, "invoice_id", &json!(red_id))?;
        expect_field(first, "original_invoice_id", &json!(blue_id))?;
        expect_field(second, "invoice_id", &json!(blue_id))?;
    }
    Ok(())
}

fn invoice_asset(billing: &Billing<'_>, invoice: &str) -> Result<String> {
    let files = data(billing.session, billing.admin, "GET", &format!("{INVOICES}/{invoice}/files"), None)?;
    verify_file(&files, invoice, "test-invoice.pdf", "application/pdf", PDF.len())
}

fn verify_amounts(billing: &Billing<'_>, summary: &Value, amounts: [&str; 4]) -> Result<()> {
    expect_field(summary, "receivable_account_id", &json!(billing.account_id))?;
    expect_field(summary, "can_submit", &json!(amounts[3] != "0.00"))?;
    for (field, value) in [
        ("invoice_title", CUSTOMER_NAME),
        ("tax_number", BUYER_TAX),
        ("seller_name", SELLER_NAME),
        ("seller_tax_number", SELLER_TAX),
    ] {
        expect_field(summary, field, &json!(value))?;
    }
    for (field, amount) in
        ["pending_amount", "approved_remaining_amount", "invoiced_amount", "available_amount"]
            .into_iter()
            .zip(amounts)
    {
        expect_money(summary, field, amount)?;
    }
    Ok(())
}

const CONTRACTS: &[(&str, &str, &str)] = &[
    (
        "receivable",
        "TC_3435",
        "沿 TC_3434 的 A（客户甲、我方 X），另办同一客户甲、我方 Y 的生效销售单，形成应收 B。甲、X、Y 的法定名称和税号各异，B 可开票 50.00 且无占用。先按 A 回读，再以 B 的应收子账 ID 查询。data.receivable_account_id=B，invoice_title、tax_number 仍为甲，seller_name、seller_tax_number 从 X 变为 Y。available_amount=50.00，pending_amount 和 approved_remaining_amount 均为 0.00。",
    ),
    (
        "receivable",
        "TC_3445",
        "沿 TC_918 的 A（客户甲、我方 X），另办客户乙、我方 X 的生效销售单，形成应收 C，额度 80.00 且无申请。甲、乙、X 的法定名称和税号各异。先按 A 回读，再以 C 的应收子账 ID 查询。data.receivable_account_id=C，invoice_title、tax_number 从甲变为乙，seller_name、seller_tax_number 仍为 X，available_amount=80.00。",
    ),
    ("receivable", "TC_923", "success=true，以可冲红蓝票及对应有效红冲任务执行，data 返回关联原发票的红字票"),
    (
        "receivable",
        "TC_931",
        "success=true，以可红冲的蓝票和有效红冲任务执行，data 返回关联原票的红字发票及附件",
    ),
    (
        "receivable",
        "TC_2745",
        "先合法获取一页范围版本，再更新样本账务事实使范围版本变更。使用原值查询，success=false，code=DATA_SCOPE_CHANGED，提示从第一页刷新",
    ),
    (
        "financial_files",
        "TC_2227",
        "同一正式销项发票有多条分配指向该销售单，并关联可用文件及隔离状态文件。data 仅含可用文件一次，不返回文件存储键或整票金额",
    ),
    (
        "financial_files",
        "TC_2228",
        "样本申请关联已登记蓝票，另有引用该蓝票的已登记红票和一个草稿。data 含蓝票及红票，红票 original_invoice_id 等于蓝票 ID，草稿不出现，按创建时间和 ID 倒序",
    ),
    ("receivable", "TC_914", "success=true，data.items 包含该销售单的可见开票申请"),
    ("receivable", "TC_916", "success=true，以可申请开票余额足够的应收子账执行，data 返回申请及申请金额"),
    (
        "receivable",
        "TC_918",
        "生效销售单的应收子账 A 可开票总额 100.00，无申请、无发票。客户往来主体甲与我方销售结算主体 X 的法定名称、统一社会信用代码各异且资料齐全。data.receivable_account_id=A，pending_amount、approved_remaining_amount、invoiced_amount 均为 0.00，available_amount=100.00，can_submit=true。invoice_title、tax_number 取甲的法定名称及信用代码；seller_name、seller_tax_number 取 X 的法定名称及信用代码。",
    ),
    (
        "receivable",
        "TC_919",
        "success=true，以开放开票任务和匹配金额的核销分配执行，data 返回已登记发票，关联申请和分配",
    ),
    ("receivable", "TC_921", "success=true，以开放开票任务和对应草稿执行，data 返回原发票及已登记分配"),
    ("receivable", "TC_925", "success=true，data 返回新建发票且附件列表包含本次上传文件"),
    ("receivable", "TC_927", "success=true，以开放开票任务执行，data 返回登记后的发票及其附件"),
    (
        "receivable",
        "TC_929",
        "success=true，以当前开放开票任务、已批准的同版本申请及合格凭证执行。data 返回按申请剩余批准额度登记的发票，可回查文件关系。数值版本取对应测试数据的当前值",
    ),
    ("receivable", "TC_938", "success=true，data 返回该申请及其可见单据范围"),
    (
        "receivable",
        "TC_939",
        "success=true，以可撤回的审批中开票申请执行，data 返回该申请，回查审批已撤回。数值版本取对应测试数据的当前值",
    ),
    (
        "receivable",
        "TC_941",
        "success=true，以可关闭且尚未完成的开票申请执行，data.status=closed。数值版本取对应测试数据的当前值",
    ),
    (
        "receivable",
        "TC_943",
        "success=true，以可编辑且版本匹配的草稿执行，data 返回更新的发票抬头及申请金额。数值版本取对应测试数据的当前值",
    ),
    (
        "receivable",
        "TC_2739",
        "样本应收可开票额度足够。申请总额为 106.00，唯一明细合计 105.99。success=false，code=BUSINESS_RULE_BLOCKED，未占用可开票额度、未创建审批任务",
    ),
    (
        "receivable",
        "TC_2740",
        "第一次提交成功后，原申请人、当前相关权限、来源、全部业务字段及幂等键保持。data 返回原申请的 ID，可开票待释放占用和审批任务数与第一次成功时一致",
    ),
    (
        "receivable",
        "TC_2741",
        "使用可重新提交的已驳回申请和具备提交资格的账号。数据和余额满足条件，省略 expected_version。success=false，code=INVALID_REQUEST，原申请、额度及审批保持",
    ),
    (
        "receivable",
        "TC_2742",
        "以当前版本为 2 的最新草稿并具备编辑资格，提交版本 1。success=false，code=CONFLICT，原抬头和总额版本保持",
    ),
    (
        "receivable",
        "TC_2744",
        "首次新蓝票已成功登记。原操作者保留当前命令资格，命令和幂等键一致。data.id 为原票，同一开票申请的已开额度和分配只增加一次",
    ),
    (
        "receivable",
        "TC_2746",
        "销售已生效且购销双方开票档案完整，但应收可开票余额全被有效申请占用。success=false，code=BUSINESS_RULE_BLOCKED，提示暂无可申请开票金额，原占用不变",
    ),
    (
        "receivable",
        "TC_3434",
        "沿 TC_918 的子账 A，用不同操作号分别提交 30.00 和 40.00，仅批准后者，均未登记发票；两张申请 ID 彼此不同且与 A 不同。用 A 查询，data.receivable_account_id=A，pending_amount=30.00，approved_remaining_amount=40.00，invoiced_amount=0.00，available_amount=30.00。",
    ),
    ("financial_files", "TC_521", "success=true，data 为文件数组，包含绑定到该销售单的发票及文件标识"),
    (
        "financial_files",
        "TC_522",
        "以销售单绑定的发票及文件执行，附件响应字节与原始文件一致，Content-Disposition 为 attachment",
    ),
    ("financial_files", "TC_531", "success=true，以已完成开票的申请执行，data 返回该申请关联发票及附件"),
    (
        "financial_files",
        "TC_532",
        "以申请关联的发票及其文件执行，返回附件字节，Content-Disposition 为 attachment",
    ),
    (
        "financial_files",
        "TC_533",
        "用有对应单据或任务访问权限的账号及真实单据执行。success=false，code=NOT_FOUND，data=null",
    ),
    (
        "financial_files",
        "TC_538",
        "用有对应单据或任务访问权限的账号及真实单据执行。success=false，code=NOT_FOUND，data=null",
    ),
];
