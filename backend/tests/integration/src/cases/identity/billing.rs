use std::io::{Cursor, Read};

use base64::prelude::{BASE64_STANDARD, Engine as _};
use zip::ZipArchive;

use super::exports::{csv_rows, export};
use super::transfers::DATA_TRANSFER_TRIALS;
use super::*;
use crate::cases::commerce::fixtures::{CUSTOMER_NAME, SalesFixture};
use crate::cases::finance::invoice_workflow::Billing;
use crate::cases::finance::payment_execution::Payment;

const AMOUNT: &str = "106.00";

pub(super) fn invoice(case: &Case, session: &TestSession) -> Result<()> {
    let _transfer = (case.module == "personal_data_transfers")
        .then(|| DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|error| error.into_inner()));
    let sales = SalesFixture::new(session)?;
    let root = &sales.base.token;
    let billing = Billing::new(session, root, &sales, 6)?;
    let request = billing.submit(AMOUNT, "it-identity-invoice-submission")?;
    let id = text(&request, "id")?;
    let number = text(&request, "request_no")?;
    let task = billing.approval_task(id)?;
    if case.id == "TC_109" {
        let path = "/admin/approval-instances?view=mine&document_type=sales_invoice_request&limit=10";
        let current = get_data(session, &billing.approver, path)?;
        let instance = find(array(&current, "items")?, "document_id", id)?;
        let body = approvals::private_response(
            case,
            session,
            &billing.approver,
            &[("invoice_instance_id", text(instance, "instance_id")?)],
        )?;
        let data = &body["data"];
        expect_field(&data["source"], "document_id", &json!(billing.sale_id))?;
        expect_field(data, "gross_total", &json!("120.00"))?;
        expect_field(&data["amounts"], "current_reserved", &json!(AMOUNT))?;
        let matching = find(array(data, "requests")?, "request_no", number)?;
        expect_field(matching, "is_current", &json!(true))?;
        expect_field(matching, "amount", &json!(AMOUNT))?;
        array(data, "warnings")?;
        return Ok(());
    }
    let approved = billing.decide(id, &task, "APPROVE")?;
    let approval_queue_task = billing.execution_task(&approved)?;
    let sale = sales.order(&billing.sale_id)?;
    let sale_no = text(&sale, "order_no")?;
    let names = ["申请单号", "销售单", "申请金额", "申请人", "当前处理人", "状态", "范围版本"];
    if case.id == "TC_2547" {
        let file = export(case, session, root, &[])?;
        let rows = csv_rows(&file, &names)?;
        let [row] = rows.as_slice() else {
            return Err(format!("expected exactly one approved invoice request in export: {rows:?}").into());
        };
        for (index, expected) in [
            (0, number),
            (1, sale_no),
            (3, text(&approved, "applicant_user_id")?),
            (4, text(&approved, "handler_user_id")?),
        ] {
            ensure(
                row.get(index) == Some(expected),
                &format!("invoice export column {index} did not match {expected}: {row:?}"),
            )?;
        }
        ensure(
            row.get(2).is_some_and(|value| value.parse::<f64>() == Ok(106.0)),
            "invoice export did not retain requested amount",
        )?;
        return ensure(
            row.get(6).is_some_and(|scope| !scope.is_empty()),
            "invoice export omitted its scope version",
        );
    }
    let task_id = text(&approval_queue_task, "id")?;
    let registered = if case.id == "TC_2557" {
        let queue = get_data(
            session,
            &billing.issuer,
            "/admin/work-items?scope=mine&work_item_type=SALES_INVOICE_EXECUTION&page_size=20",
        )?;
        find(array(&queue, "items")?, "id", task_id)?;
        &billing.issuer
    } else {
        root
    };
    let file = export(case, session, registered, &[])?;
    let name = if case.id == "TC_2557" { "工作台开票任务.xlsx" } else { "开票申请.xlsx" };
    expect_field(&file, "file_name", &json!(name))?;
    expect_field(&file["metadata"], "row_count", &json!(1))?;
    let workbook = read_workbook(&file)?;
    for value in [number, sale_no, CUSTOMER_NAME, "申请单号", "开票类型"] {
        ensure(workbook.contains(&format!("<t>{value}</t>")), &format!("billing workbook omitted {value}"))?;
    }
    if case.id == "TC_2557" {
        ensure(
            workbook.contains(&format!("<t>{task_id}</t>")),
            "workbench workbook was not linked to the visible task",
        )?;
    }
    Ok(())
}

pub(super) fn payment(case: &Case, session: &TestSession) -> Result<()> {
    let _serial = DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|error| error.into_inner());
    let sales = SalesFixture::new(session)?;
    let root = &sales.base.token;
    let sale = sales.create_effective("IT-PAYMENT-TASK-EXPORT-SALE", 6)?;
    let payment = Payment::approved(session, root, &sale, "1.00", None)?;
    let task_id = text(&payment.task, "id")?;
    let request =
        get_data(session, &payment.cashier, &format!("/admin/purchase-payment-requests/{}", payment.id))?;
    let number = text(&request, "request_no")?;
    let queue = get_data(
        session,
        &payment.cashier,
        "/admin/work-items?scope=mine&work_item_type=SUPPLIER_PAYMENT_EXECUTION&page_size=20",
    )?;
    find(array(&queue, "items")?, "id", task_id)?;
    let audit_path = "/admin/audit-logs?action=purchase_payment_request.account.reveal&success=true";
    let before = get_data(session, root, audit_path)?;
    let file = export(case, session, &payment.cashier, &[])?;
    expect_field(&file, "file_name", &json!("工作台付款任务.xlsx"))?;
    expect_field(&file["metadata"], "row_count", &json!(1))?;
    expect_field(&file["metadata"], "detail_row_count", &json!(1))?;
    let workbook = read_workbook(&file)?;
    for value in [number, "99900001234", "付款申请号", "本次待付金额（元）"] {
        ensure(workbook.contains(&format!("<t>{value}</t>")), &format!("payment workbook omitted {value}"))?;
    }
    let after = get_data(session, root, audit_path)?;
    let baseline = before["total"].as_u64().ok_or("missing reveal audit total")?;
    expect_field(&after, "total", &json!(baseline + 1))
}

fn read_workbook(file: &Value) -> Result<String> {
    expect_field(
        file,
        "content_type",
        &json!("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    )?;
    let bytes = BASE64_STANDARD.decode(text(file, "content_base64")?)?;
    let mut package = ZipArchive::new(Cursor::new(bytes))?;
    let mut workbook = String::new();
    package.by_name("xl/workbook.xml")?.read_to_string(&mut workbook)?;
    ensure(workbook.contains("<sheet "), "workbook package has no worksheet")?;
    let mut values = String::new();
    package.by_name("xl/sharedStrings.xml")?.read_to_string(&mut values)?;
    Ok(values)
}
