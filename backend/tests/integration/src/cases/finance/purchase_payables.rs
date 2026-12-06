use serde_json::{Value, json};

use crate::cases::commerce::fixtures::{PDF, SalesFixture};
use crate::catalog::Case;
use crate::client::{HttpResponse, TestSession};
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::financial_attachments::{Attachment, multipart_command, pdf_case, verify_file};
use super::purchase_fixtures::PendingPurchase;
use super::{
    array, create_supplier, data, doc_request, expect_money, expected_error, nonempty, provision_account,
    scenario,
};

const AP: &str = "/admin/payable-accounts";
const INVOICE_ALLOCATIONS: &str = "/admin/purchase-invoice-allocations";
const AMOUNT: &str = "106.00";
const DECISION_KEY: &str = "erp-it-final-purchase-approval";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(id, contract)| scenario("payable", id, contract, purchase_payable)).collect()
}

fn purchase_payable(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)
        .map_err(|error| format!("CSV_BLOCKED could not prepare the sales fixture: {error}"))?;
    let sale = sales
        .create_effective("ERP-IT-PAYABLE-SALES", 1)
        .map_err(|error| format!("CSV_BLOCKED could not approve the sales fixture: {error}"))?;
    let sale_id = nonempty(&sale, "id")?;
    let admin = session.login_admin()?;
    let purchase = PendingPurchase::from_expense(session, &admin, &sale_id)
        .map_err(|error| format!("CSV_BLOCKED could not prepare a pending purchase: {error}"))?;
    let order = purchase.recent_order()?;
    expect_field(&order["totals"], "gross", &json!(AMOUNT))?;
    expect_field(&order, "payable_summary", &Value::Null)?;
    expect_field(&purchase.payable_page()?, "total", &json!(0))?;
    expect_field(&purchase.task, "status", &json!("OPEN"))?;
    if case.id == "TC_732" {
        return reject_early_account(case, &purchase);
    }

    let decision = purchase.decision(DECISION_KEY)?;
    if case.id == "TC_3430" {
        let task_id = nonempty(&purchase.task, "id")?;
        let version = nonempty(&purchase.task, "task_version")?;
        let response = doc_request(
            session,
            case,
            &purchase.approver,
            &[("approval_work_item_id", &task_id), ("task_version", &version), ("request_key", DECISION_KEY)],
        )?;
        expect_field(&response, "success", &json!(true))?;
        purchase.verify_approved(AMOUNT)?;
        return Ok(());
    }

    purchase.approve(&decision)?;
    let first = purchase.verify_approved(AMOUNT)?;
    let revision = nonempty(&first.order, "current_revision_id")?;
    let account = nonempty(&first.payable, "id")?;
    let vars = [("payable_account_id", account.as_str()), ("supplier_id", &purchase.supplier_id)];
    match case.id.as_str() {
        "TC_3431" => {
            let task_id = nonempty(&purchase.task, "id")?;
            let version = nonempty(&purchase.task, "task_version")?;
            let response = doc_request(
                session,
                case,
                &purchase.approver,
                &[
                    ("approval_work_item_id", &task_id),
                    ("task_version", &version),
                    ("request_key", DECISION_KEY),
                ],
            )?;
            expect_field(&response, "success", &json!(true))?;
            let replay = purchase.verify_approved(AMOUNT)?;
            expect_field(&replay.order, "current_revision_id", &json!(revision))?;
            expect_field(&replay.payable, "id", &json!(account))?;
            expect_field(&replay.payable["entries"][0], "id", &first.payable["entries"][0]["id"])
        },
        "TC_3432" | "TC_3433" => {
            let other_supplier = if case.id == "TC_3432" {
                create_supplier(session, &admin, "different-payable-supplier")?
            } else {
                purchase.supplier_id.clone()
            };
            let due_date = nonempty(&first.payable["entries"][0], "due_date")?;
            let response = submit_payable(case, &purchase, &revision, &other_supplier, Some(&due_date))?;
            let outcome = verify_payable_conflict(case, &response);
            let after = purchase
                .verify_approved(AMOUNT)
                .and_then(|verified| verify_same_payable(&verified.payable, &first.payable));
            verify_both(outcome, after)
        },
        "TC_730" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let page = &response["data"];
            expect_field(page, "total", &json!(1))?;
            nonempty(page, "scope_version")?;
            if !page["summary"].is_object() {
                return Err(format!("missing payable summary: {page}").into());
            }
            let [row] = array(&page["items"], "filtered payable accounts")? else {
                return Err(format!("expected a single filtered account: {page}").into());
            };
            expect_field(row, "id", &json!(account))?;
            expect_field(row, "supplier_id", &json!(purchase.supplier_id))
        },
        "TC_734" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            verify_same_payable(&response["data"], &first.payable)
        },
        "TC_2520" => unavailable_purchase_scope(case, &purchase, &account),
        _ => purchase_invoice(case, &purchase, &account),
    }
}

fn unavailable_purchase_scope(case: &Case, purchase: &PendingPurchase<'_>, account: &str) -> Result<()> {
    let (session, admin) = (purchase.session, purchase.admin);
    let login = "it-payable-without-purchase";
    let viewer_id =
        provision_account(session, admin, login, &["payable_account:list", "payable_account:detail"])?;
    let viewer = session.login(login, session.admin_password())?;
    let profile = data(session, &viewer, "GET", "/account/profile", None)?;
    expect_field(&profile, "userid", &json!(viewer_id))?;
    let permissions = array(&profile["permissions"], "effective permissions of the payable reader")?;
    if !permissions.contains(&json!("payable_account:detail"))
        || !permissions.contains(&json!("payable_account:list"))
        || permissions.contains(&json!("purchase_order:detail"))
    {
        return Err(
            format!("CSV_BLOCKED unexpected permission mix for the payable reader: {permissions:?}").into()
        );
    }

    let auth = format!("Bearer {viewer}");
    let headers = [("authorization", auth.as_str())];
    let purchase_path = format!("/admin/purchase-orders/{}", purchase.purchase_id);
    let purchase_access = session.send("GET", &purchase_path, &headers, None)?;
    purchase_access.expect_status("GET", &purchase_path, 403).map_err(|error| {
        format!("CSV_BLOCKED the viewer's source purchase denial was not established: {error}")
    })?;
    expected_error(&purchase_access.json()?, "PERMISSION_DENIED")?;

    let listing =
        session.send("GET", &format!("{AP}?source_document_id={}", purchase.purchase_id), &headers, None)?;
    let listed = if listing.status == 200 {
        let body = listing.json()?;
        expect_field(&body, "success", &json!(true))?;
        let items = array(&body["data"]["items"], "payables accessible to the test reader")?;
        let contains_target = items.iter().any(|row| row["id"] == account);
        format!("HTTP 200, target {}", if contains_target { "present" } else { "absent" })
    } else {
        format!("HTTP {}", listing.status)
    };
    let path = bind_template(&case.url, &[("payable_account_id", account)])?;
    let response = session.send(&case.method, &path, &headers, None)?;
    response.expect_status(&case.method, &path, case.expected_status).map_err(|error| {
        format!("payable detail permission verified in account profile; real purchase detail denied (403), payable list {listed}; {error}")
    })?;
    let body = response.json()?;
    expected_error(&body, "NOT_FOUND")?;
    expect_field(&body, "data", &Value::Null)
}

fn reject_early_account(case: &Case, purchase: &PendingPurchase<'_>) -> Result<()> {
    let response = submit_payable(case, purchase, &purchase.submission_id, &purchase.supplier_id, None)?;
    let outcome = verify_payable_conflict(case, &response);
    let readback = (|| {
        let page = purchase.payable_page()?;
        expect_field(&page, "total", &json!(0))?;
        expect_field(&page, "items", &json!([]))
    })();
    let task_unchanged = (|| {
        expect_field(&purchase.recent_order()?, "status", &json!("IN_APPROVAL"))?;
        let task = purchase.recent_task()?;
        expect_field(&task, "id", &purchase.task["id"])?;
        expect_field(&task, "task_version", &purchase.task["task_version"])
    })();
    verify_both(outcome, verify_both(readback, task_unchanged))
}

fn submit_payable(
    case: &Case,
    purchase: &PendingPurchase<'_>,
    source_revision: &str,
    supplier: &str,
    due_date: Option<&str>,
) -> Result<HttpResponse> {
    let bound = bind_template(
        &case.payload,
        &[
            ("purchase_order_id", &purchase.purchase_id),
            ("purchase_submission_id", source_revision),
            ("purchase_order_revision_id", source_revision),
            ("supplier_id", supplier),
            ("other_supplier_id", supplier),
        ],
    )?;
    let mut body: Value = serde_json::from_str(&bound)?;
    if let Some(due_date) = due_date {
        body["due_date"] = json!(due_date);
    }
    let payload = serde_json::to_vec(&body)?;
    let authorization = format!("Bearer {}", purchase.admin);
    purchase.session.send(
        &case.method,
        AP,
        &[("authorization", &authorization), ("content-type", "application/json")],
        Some(&payload),
    )
}

fn verify_payable_conflict(case: &Case, response: &HttpResponse) -> Result<()> {
    response.expect_status(&case.method, AP, case.expected_status)?;
    expected_error(&response.json()?, "CONFLICT")
}

fn verify_both(result: Result<()>, state: Result<()>) -> Result<()> {
    match (result, state) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Err(response), Err(readback)) => Err(format!("{response}; independent readback: {readback}").into()),
    }
}

fn purchase_invoice(case: &Case, purchase: &PendingPurchase<'_>, account: &str) -> Result<()> {
    let vars = [
        ("payable_account_id", account),
        ("supplier_id", purchase.supplier_id.as_str()),
        ("invoice_no", "20261120000087654321"),
        ("changed_invoice_no", "20261120000087654322"),
        ("idempotency_key", "erp-it-purchase-invoice"),
    ];
    let session = purchase.session;
    let admin = purchase.admin;
    let allocation_path = format!("{INVOICE_ALLOCATIONS}?payable_account_id={account}&page=1&page_size=10");
    let mut first = Value::Null;
    if matches!(case.id.as_str(), "TC_742" | "TC_2516" | "TC_2517") {
        first = data(
            session,
            admin,
            "POST",
            INVOICE_ALLOCATIONS,
            Some(&json!({
                "invoice_no":"20261120000087654321", "invoice_date":"2026-11-20",
                "supplier_id":purchase.supplier_id, "gross_amount":"106.00", "net_amount":"100.00","tax_amount":"6.00",
                "allocations":[{"payable_account_id":account,"allocated_gross_amount":"106.00","allocated_net_amount":"100.00","allocated_tax_amount":"6.00"}],
                "idempotency_key":"erp-it-purchase-invoice",
            })),
        )?;
        verify_invoice(&first, account)?;
    }

    let with_pdf = matches!(case.id.as_str(), "TC_746" | "TC_2519");
    let first_asset = if case.id == "TC_2519" {
        let registered = pdf_case(case, session, admin, &vars)?;
        expect_field(&registered, "success", &json!(true))?;
        first = registered["data"].clone();
        verify_invoice(&first, account)?;
        Some(invoice_asset(purchase, &first)?)
    } else {
        None
    };
    let response = if with_pdf {
        pdf_case(case, session, admin, &vars)?
    } else {
        doc_request(session, case, admin, &vars)?
    };
    match case.id.as_str() {
        "TC_742" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "total", &json!(1))?;
            verify_allocation_list(&response["data"], &first)?;
        },
        "TC_744" => {
            expect_field(&response, "success", &json!(true))?;
            first = response["data"].clone();
            verify_invoice(&first, account)?;
        },
        "TC_746" => {
            expect_field(&response, "success", &json!(true))?;
            first = response["data"].clone();
            verify_invoice(&first, account)?;
            invoice_asset(purchase, &first)?;
        },
        "TC_2519" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response, "data", &first)?;
            let replay_asset = invoice_asset(purchase, &first)?;
            if Some(replay_asset) != first_asset {
                return Err("purchase invoice replay changed the bound attachment ID".into());
            }
        },
        "TC_2516" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response, "data", &first)?;
        },
        "TC_2517" => expected_error(&response, "CONFLICT")?,
        "TC_2518" => expected_error(&response, "BUSINESS_RULE_BLOCKED")?,
        _ => return Err(format!("unrecognized purchase payable scenario {}", case.id).into()),
    }
    let recorded = data(session, admin, "GET", &allocation_path, None)?;
    let read_payable = data(session, admin, "GET", &format!("{AP}/{account}"), None)?;
    if case.id == "TC_2518" {
        expect_field(&recorded, "total", &json!(0))?;
        let invoices = data(session, admin, "GET", "/admin/invoices?invoice_no=20261120000087654321", None)?;
        expect_field(&invoices, "total", &json!(0))?;
        expect_field(&read_payable, "open_invoiceable_total", &json!("106.00"))
    } else {
        expect_field(&recorded, "total", &json!(1))?;
        verify_allocation_list(&recorded, &first)?;
        expect_money(&read_payable, "open_invoiceable_total", "0.00")?;
        expect_field(&read_payable, "invoiced_total", &json!("106.00"))
    }
}

fn verify_same_payable(left: &Value, right: &Value) -> Result<()> {
    let mut left = left.clone();
    let mut right = right.clone();
    left.as_object_mut().ok_or("payable detail is not an object")?.remove("as_of");
    right.as_object_mut().ok_or("prior payable detail is not an object")?.remove("as_of");
    if left != right {
        return Err(format!("stored payable details differ: {left} vs {right}").into());
    }
    Ok(())
}

fn verify_allocation_list(page: &Value, invoice: &Value) -> Result<()> {
    let [row] = array(&page["items"], "visible purchase invoice allocations")? else {
        return Err(format!("expected a single visible allocation: {page}").into());
    };
    let expected = &invoice["allocations"][0];
    for field in ["id", "invoice_id", "payable_account_id", "allocated_gross_amount"] {
        expect_field(row, field, &expected[field])?;
    }
    expect_field(row, "invoice_no", &invoice["invoice_no"])?;
    expect_field(row, "visible_allocated_amount", &expected["allocated_gross_amount"])
}

fn verify_invoice(invoice: &Value, account: &str) -> Result<()> {
    let id = nonempty(invoice, "invoice_id")?;
    expect_field(invoice, "gross_amount", &json!("106.00"))?;
    let [allocation] = array(&invoice["allocations"], "registered purchase invoice allocations")? else {
        return Err(format!("expected a single allocation for purchase invoice {id}: {invoice}").into());
    };
    expect_field(allocation, "invoice_id", &json!(id))?;
    expect_field(allocation, "payable_account_id", &json!(account))?;
    expect_field(allocation, "allocated_gross_amount", &json!("106.00"))?;
    expect_field(allocation, "allocated_net_amount", &json!("100.00"))?;
    expect_field(allocation, "allocated_tax_amount", &json!("6.00"))
}

pub(super) fn register_invoice_with_pdf(purchase: &PendingPurchase<'_>, account: &str) -> Result<Value> {
    let path = format!("{INVOICE_ALLOCATIONS}/with-files");
    let command = json!({
        "invoice_no":"20261120000087654321","invoice_date":"2026-11-20",
        "supplier_id":purchase.supplier_id,"gross_amount":"106.00","net_amount":"100.00","tax_amount":"6.00",
        "allocations":[{"payable_account_id":account,"allocated_gross_amount":"106.00","allocated_net_amount":"100.00","allocated_tax_amount":"6.00"}],
        "idempotency_key":"erp-it-purchase-invoice","attachment_asset_ids":["pending-file:invoice"],
    });
    let response = multipart_command(
        purchase.session,
        purchase.admin,
        &path,
        &command,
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
    verify_invoice(&response["data"], account)?;
    Ok(response["data"].clone())
}

fn invoice_asset(purchase: &PendingPurchase<'_>, invoice: &Value) -> Result<String> {
    let id = nonempty(invoice, "invoice_id")?;
    let files = data(purchase.session, purchase.admin, "GET", &format!("/admin/invoices/{id}/files"), None)?;
    verify_file(&files, &id, "test-invoice.pdf", "application/pdf", PDF.len())
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_730", "success=true，data.items 只含该供应商的可见子账，返回 total、summary 和 scope_version"),
    (
        "TC_732",
        "采购单仅有一轮待末审提交，含税 106.00，尚无正式采购版本及应付。具有建账权限的经办人使用该单供应商、到期日及真实提交快照 ID 请求。应因来源尚未生效返回冲突；按 source_document_id 查应付列表仍为零，末审待办仍开放。",
    ),
    ("TC_734", "success=true，data 返回指定应付子账的金额与范围裁剪结果"),
    ("TC_742", "success=true，data.items 仅包含指定子账的可见进项分配"),
    (
        "TC_744",
        "success=true，以可开票余额不少于 106.00 的应付子账执行，data 返回发票和分配，分配总额与票面一致",
    ),
    ("TC_746", "success=true，以还有可开票余额的子账及有效 PDF 执行，data 返回发票和分配，回查附件绑定"),
    (
        "TC_2516",
        "同一经办账号保持权限。首次登记成功后提交同一命令和幂等键，data.invoice_id 与首次相同，账上仍只有一组分配及一次可开票金额消耗",
    ),
    (
        "TC_2517",
        "先以当前幂等键和另一号码登记成功。success=false，code=CONFLICT，原发票及应付可开票额度保持不变",
    ),
    (
        "TC_2518",
        "使用有 106.00 可开票额度的应付子账，单条分配内部金额守恒但合计不等于票面。success=false，code=BUSINESS_RULE_BLOCKED，无发票或分配写入",
    ),
    (
        "TC_2519",
        "以同一账号、幂等键、业务数据及文件内容成功登记后重试。data 返回首次发票和分配，文件关联及发票消耗仅各产生一次",
    ),
    (
        "TC_2520",
        "用有应付详情功能权限、没有该真实采购来源对象范围的测试账号访问。success=false，code=NOT_FOUND，data=null",
    ),
    (
        "TC_3430",
        "预置待末审采购，提交供应商 A，含税 106.00。末审前按采购 ID 查应付为零；独立审批人用开放任务的当前版本和新操作号批准。重新读取生效采购及其正式版本，再按 source_document_id 读取应付列表和明细：恰有一笔子账，来源为该采购，供应商 A，含税和剩余应付均 106.00；有且仅有一条原始增加分录 106.00。核对持久化子账归属该正式采购修订。",
    ),
    (
        "TC_3431",
        "先按 TC_3430 完成末审，记录正式采购修订、应付子账及原始分录的 ID。由原审批人用首次的任务、版本和幂等键重试。独立回查采购、应付列表与详情，三项 ID 与首次相同，应付仍只有一笔 106.00，原始分录仍只有一条。",
    ),
    (
        "TC_3432",
        "单独准备已生效采购，正式版本供应商 A、含税 106.00，并已正常派生一笔应付。具备建账权限，传入不同的有效供应商 B，其余字段与原来源一致。回查该采购的应付列表及明细，仍仅有原子账和原始分录，供应商为 A、含税 106.00、已付 0.00。",
    ),
    (
        "TC_3433",
        "单独准备已生效采购，正式版本供应商 A、含税 106.00，并已正常派生一笔应付。具备建账权限，同一供应商和正式来源，另报 106.01。回查该采购的应付列表及明细，仍仅有原子账和原始分录，供应商为 A、含税 106.00、已付 0.00。",
    ),
];
