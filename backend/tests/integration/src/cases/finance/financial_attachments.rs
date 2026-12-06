//! Finance multipart registration and document-scoped download scenarios.

use serde_json::{Value, json};

use crate::cases::commerce::fixtures::{Multipart, PDF, SalesFixture};
use crate::cases::file_asset::PNG;
use crate::catalog::Case;
use crate::client::{HttpResponse, TestSession};
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::payment_execution::Payment;
use super::physical_purchase::PhysicalSourcing;
use super::purchase_fixtures::{PendingPurchase, process_resource_grants};
use super::receipt_fixtures::{RECEIPTS, ReceiptFixture};
use super::{array, data, doc_request, expect_money, expected_error, nonempty, scenario};

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(module, id, contract)| scenario(module, id, contract, run)).collect()
}

pub(super) fn pdf_case(
    case: &Case,
    session: &TestSession,
    admin: &str,
    vars: &[(&str, &str)],
) -> Result<Value> {
    let mut vars = vars.to_vec();
    vars.push(("pdf_fixture_path", "fixture.pdf"));
    let path = bind_template(&case.url, &vars)?;
    let payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    let mut form = Multipart::default();
    for part in array(&payload["multipart"], "financial multipart parts")? {
        let name = nonempty(part, "name")?;
        if part.get("file").is_some() {
            form.file(&name, &nonempty(part, "filename")?, &nonempty(part, "content_type")?, PDF);
        } else {
            form.text(&name, &nonempty(part, "value")?);
        }
    }
    let response = form.send(session, "POST", &path, admin)?;
    response.expect_status(&case.method, &path, case.expected_status)?;
    response.json()
}

pub(super) fn multipart_command(
    session: &TestSession,
    admin: &str,
    path: &str,
    command: &Value,
    file: Attachment<'_>,
) -> Result<HttpResponse> {
    let mut form = Multipart::default();
    form.text("command", &serde_json::to_string(command)?);
    form.file(file.reference, file.filename, file.mime, file.content);
    form.send(session, "POST", path, admin)
}

pub(super) struct Attachment<'a> {
    pub reference: &'a str,
    pub filename: &'a str,
    pub mime: &'a str,
    pub content: &'a [u8],
}

pub(super) fn verify_file(rows: &Value, id: &str, filename: &str, mime: &str, size: usize) -> Result<String> {
    let [file] = array(rows, "document-scoped file list")? else {
        return Err(format!("expected a single attachment on {id}, got {rows}").into());
    };
    expect_field(file, "document_id", &json!(id))?;
    expect_field(file, "file_name", &json!(filename))?;
    expect_field(file, "content_type", &json!(mime))?;
    expect_field(file, "byte_size", &json!(size))?;
    nonempty(file, "file_asset_id")
}

pub(super) fn download(
    session: &TestSession,
    admin: &str,
    path: &str,
    content: &[u8],
    mime: &str,
    disposition: &str,
) -> Result<()> {
    let response = session.send("GET", path, &[("authorization", &format!("Bearer {admin}"))], None)?;
    response.expect_status("GET", path, 200)?;
    if response.body != content {
        return Err(format!("download at {path} returned different bytes").into());
    }
    for (header, expected) in [
        ("content-type", mime),
        ("cache-control", "private, no-store"),
        ("x-content-type-options", "nosniff"),
    ] {
        let actual = response.headers.get(header).and_then(|value| value.to_str().ok());
        if actual != Some(expected) {
            return Err(format!("{path} expected {header} {expected}, got {actual:?}").into());
        }
    }
    let actual = response.headers.get("content-disposition").and_then(|value| value.to_str().ok());
    if actual.map(|value| value.split(';').next().unwrap_or(value)) != Some(disposition) {
        return Err(format!("{path} expected content-disposition {disposition}, got {actual:?}").into());
    }
    Ok(())
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    if matches!(case.id.as_str(), "TC_520" | "TC_523" | "TC_524" | "TC_534") {
        return fulfillment_payment(case, session);
    }
    let sales = SalesFixture::new(session).map_err(|error| format!("CSV_BLOCKED sales fixture: {error}"))?;
    let quantity = if matches!(case.id.as_str(), "TC_527" | "TC_528" | "TC_536" | "TC_936") { 6 } else { 1 };
    let sale = sales
        .create_effective("ERP-IT-FINANCIAL-ATTACHMENTS", quantity)
        .map_err(|error| format!("CSV_BLOCKED effective sale fixture: {error}"))?;
    let admin = session.login_admin()?;
    let sale_id = nonempty(&sale, "id")?;
    match case.id.as_str() {
        "TC_525" | "TC_526" | "TC_535" | "TC_2230" => {
            let purchase = PendingPurchase::from_expense(session, &admin, &sale_id)
                .map_err(|error| format!("CSV_BLOCKED expense purchase fixture: {error}"))?;
            purchase.approve(&purchase.decision("finance-attachment-approve")?)?;
            let payable = purchase.verify_approved("106.00")?;
            let account = nonempty(&payable.payable, "id")?;
            let invoice = super::purchase_payables::register_invoice_with_pdf(&purchase, &account)?;
            let invoice_id = nonempty(&invoice, "invoice_id")?;
            let files = format!("/admin/invoices/{invoice_id}/files");
            let list = data(session, &admin, "GET", &files, None)?;
            let asset_id = verify_file(&list, &invoice_id, "test-invoice.pdf", "application/pdf", PDF.len())?;
            let vars = [("invoice_id", invoice_id.as_str()), ("asset_id", asset_id.as_str())];
            match case.id.as_str() {
                "TC_525" => {
                    let response = doc_request(session, case, &admin, &vars)?;
                    expect_field(&response, "success", &json!(true))?;
                    expect_field(&response, "data", &list)
                },
                "TC_535" => not_found(session, case, &admin, &vars),
                _ => download(
                    session,
                    &admin,
                    &bind_template(&case.url, &vars)?,
                    PDF,
                    "application/pdf",
                    "attachment",
                ),
            }
        },
        "TC_2226" => {
            let response = doc_request(session, case, &admin, &[("sales_order_id", &sale_id)])?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response, "data", &json!([]))
        },
        _ => receipt_files(case, session, &admin, &sale),
    }
}

fn fulfillment_payment(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let sale = sales.create_effective("ERP-IT-FINANCE-INBOUND-PAYMENT", 1)?;
    let sourcing = PhysicalSourcing::for_sale(&sales, &sale)?;
    let purchase = sourcing.pending("erp-it-finance-inbound-purchase")?;
    purchase.approve(&purchase.decision("erp-it-finance-inbound-approve")?)?;
    let approved = purchase.verify_approved("106.00")?;
    let payment = Payment::approved_for_purchase(&purchase, &approved, "1.00", &[])
        .map_err(|error| format!("CSV_BLOCKED physical supplier approved payment: {error}"))?;
    let posted = payment.post(&payment.command())?;
    let payment_id = nonempty(&posted, "id")?;
    let admin = purchase.admin;
    process_resource_grants(session)?;
    let receipts = data(
        session,
        admin,
        "GET",
        &format!("/admin/purchase-receipts?purchase_order_id={}&status=DRAFT", purchase.purchase_id),
        None,
    )?;
    let [receipt] = array(&receipts["items"], "inbound receipts for a paid warehouse purchase")? else {
        return Err(
            format!("CSV_BLOCKED expected an open purchase receipt for linked payment: {receipts}").into()
        );
    };
    let receipt_id = nonempty(receipt, "id")?;
    let queue = data(
        session,
        admin,
        "GET",
        &format!(
            "/admin/work-items?scope=mine&work_item_type=FULFILLMENT_OPERATION&sales_order_ids={}",
            sourcing.sales_id
        ),
        None,
    )?;
    let task = array(&queue["items"], "fulfillment work items for a paid warehouse purchase")?
        .iter()
        .find(|task| {
            task["business_object_type"] == "purchase_receipt" && task["business_object_id"] == receipt_id
        })
        .ok_or_else(|| format!("CSV_BLOCKED no open warehouse task for receipt {receipt_id}: {queue}"))?;
    let task_id = nonempty(task, "id")?;
    let vars = [("fulfillment_work_item_id", task_id.as_str()), ("supplier_payment_id", payment_id.as_str())];
    match case.id.as_str() {
        "TC_520" => {
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let view = &response["data"];
            expect_money(view, "gross_amount", "106.00")?;
            expect_money(view, "paid_amount", "1.00")?;
            expect_money(view, "open_amount", "105.00")?;
            nonempty(view, "payment_term_label")?;
            let [row] = array(&view["requests"], "purchase payment request summaries")? else {
                return Err(format!("expected a single linked payment request: {view}").into());
            };
            expect_field(row, "request_id", &json!(payment.id))?;
            expect_money(row, "paid_amount", "1.00")?;
            expect_money(row, "remaining_amount", "0.00")
        },
        "TC_523" => {
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let asset =
                verify_file(&response["data"], &payment_id, "test-receipt.png", "image/png", PNG.len())?;
            expect_field(&posted["bank_receipt"], "asset_id", &json!(asset))
        },
        "TC_524" => {
            download(session, admin, &bind_template(&case.url, &vars)?, PNG, "image/png", "attachment")
        },
        "TC_534" => not_found(session, case, admin, &vars),
        _ => Err(format!("unexpected fulfillment payment case {}", case.id).into()),
    }
}

fn receipt_files(case: &Case, session: &TestSession, admin: &str, sale: &Value) -> Result<()> {
    let receipt = ReceiptFixture::for_sale(session, admin, sale)
        .map_err(|error| format!("CSV_BLOCKED customer receipt fixture: {error}"))?;
    let draft_key = "erp-it-attachment-receipt-draft";
    let receipt_no = "ERP-IT-ATTACHMENT-RECEIPT";
    let amount = "106.00";
    let draft_path = format!("{RECEIPTS}/drafts");
    let mut command = receipt.commit_command(receipt_no, amount, draft_key);
    let draft = match case.id.as_str() {
        "TC_2229" => data(session, admin, "POST", &draft_path, Some(&command))?,
        "TC_936" => {
            let response = pdf_case(
                case,
                session,
                admin,
                &[
                    ("receipt_no", receipt_no),
                    ("party_id", &receipt.party_id),
                    ("customer_id", &receipt.customer_id),
                    ("receivable_entry_id", &receipt.entry_id),
                    ("idempotency_key", draft_key),
                ],
            )?;
            expect_field(&response, "success", &json!(true))?;
            response["data"].clone()
        },
        _ => {
            command["attachment_asset_ids"] = json!(["pending-file:receipt"]);
            let path = format!("{draft_path}/with-files");
            let response = multipart_command(
                session,
                admin,
                &path,
                &command,
                Attachment {
                    reference: "pending-file:receipt",
                    filename: "test-receipt.pdf",
                    mime: "application/pdf",
                    content: PDF,
                },
            )?;
            response.expect_status("POST", &path, 200)?;
            let response = response.json()?;
            expect_field(&response, "success", &json!(true))?;
            response["data"].clone()
        },
    };
    expect_field(&draft, "status", &json!("draft"))?;
    let id = nonempty(&draft, "id")?;
    let draft_files = format!("{RECEIPTS}/{id}/draft-files");
    if case.id == "TC_2229" {
        let response = doc_request(session, case, admin, &[("customer_receipt_id", &id)])?;
        expect_field(&response, "success", &json!(true))?;
        return expect_field(&response, "data", &json!([]));
    }
    let draft_list = data(session, admin, "GET", &draft_files, None)?;
    let asset = verify_file(&draft_list, &id, "test-receipt.pdf", "application/pdf", PDF.len())?;
    if case.id == "TC_936" {
        return expect_field(&draft, "amount", &json!(amount));
    }
    let vars = [("customer_receipt_id", id.as_str()), ("asset_id", asset.as_str())];
    if matches!(case.id.as_str(), "TC_527" | "TC_528" | "TC_536") {
        let submitted = data(
            session,
            admin,
            "POST",
            &format!("{RECEIPTS}/{id}/submit"),
            Some(&json!({
                "allocations":receipt.allocations(amount),"expected_version":draft["version"],
                "idempotency_key":"erp-it-attachment-receipt-submit",
            })),
        )?;
        expect_field(&submitted, "status", &json!("IN_APPROVAL"))?;
        receipt.approve(&id, "erp-it-attachment-receipt-approve")?;
        expect_field(&receipt.receipt(&id)?, "status", &json!("posted"))?;
    }
    match case.id.as_str() {
        "TC_527" | "TC_529" => {
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response, "data", &draft_list)
        },
        "TC_528" | "TC_530" => {
            download(session, admin, &bind_template(&case.url, &vars)?, PDF, "application/pdf", "attachment")
        },
        "TC_536" | "TC_537" => not_found(session, case, admin, &vars),
        _ => Err(format!("unrecognized financial attachment case {}", case.id).into()),
    }
}

fn not_found(session: &TestSession, case: &Case, admin: &str, vars: &[(&str, &str)]) -> Result<()> {
    let response = doc_request(session, case, admin, vars)?;
    expected_error(&response, "NOT_FOUND")?;
    expect_field(&response, "data", &Value::Null)
}

const CONTRACTS: &[(&str, &str, &str)] = &[
    ("financial_files", "TC_520", "success=true，以关联采购的履约任务请求，data 返回对应采购付款摘要"),
    ("financial_files", "TC_523", "success=true，data 返回任务关联采购的付款回单文件数组"),
    (
        "financial_files",
        "TC_524",
        "以任务关联的付款记录执行，返回对应回单字节，Content-Disposition 为 attachment",
    ),
    (
        "financial_files",
        "TC_534",
        "用有对应单据或任务访问权限的账号及真实单据执行。success=false，code=NOT_FOUND，data=null",
    ),
    ("financial_files", "TC_525", "success=true，data 返回指定发票的文件数组，包含文件标识及文件名"),
    ("financial_files", "TC_526", "以该发票绑定的文件执行，返回文件字节，Content-Disposition 为 attachment"),
    ("financial_files", "TC_527", "success=true，以可查看的已过账回款执行，data 为该回款附件数组"),
    (
        "financial_files",
        "TC_528",
        "以该回款绑定的文件执行，返回原文件字节，Content-Disposition 为 attachment",
    ),
    ("financial_files", "TC_529", "success=true，以有编辑资格的回款草稿执行，data 为该草稿的附件数组"),
    (
        "financial_files",
        "TC_530",
        "以有编辑资格且草稿绑定该文件的账号执行，返回原文件字节，Content-Disposition 为 attachment",
    ),
    (
        "financial_files",
        "TC_535",
        "用有对应单据或任务访问权限的账号及真实单据执行。success=false，code=NOT_FOUND，data=null",
    ),
    (
        "financial_files",
        "TC_536",
        "用有对应单据或任务访问权限的账号及真实单据执行。success=false，code=NOT_FOUND，data=null",
    ),
    (
        "financial_files",
        "TC_537",
        "用有对应单据或任务访问权限的账号及真实单据执行。success=false，code=NOT_FOUND，data=null",
    ),
    ("financial_files", "TC_2226", "销售单可见且仅存在未登记的发票草稿，或尚无发票。success=true，data=[]"),
    ("financial_files", "TC_2229", "以有对应编辑资格的登记人读取无附件草稿。success=true，data=[]"),
    (
        "financial_files",
        "TC_2230",
        "样本为已登记发票及可下载 PDF。响应字节哈希与原 PDF 一致，Content-Type=application/pdf，Content-Disposition=attachment，Cache-Control=private, no-store，X-Content-Type-Options=nosniff",
    ),
    ("receivable", "TC_936", "success=true，data 返回当前回款草稿，草稿附件列表可回查上传文件"),
];
