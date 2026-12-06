use std::io::{Cursor, Read, Write};

use base64::prelude::{BASE64_STANDARD, Engine as _};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use super::exports;
use super::transfers::{DATA_TRANSFER_TRIALS, REQUEST_ID, create_transfer};
use super::*;
use crate::cases::commerce::fixtures::{CommerceFixture, SKU_CODE};
use crate::cases::commerce::inquiry_flow::submitted_for_sku;
use crate::cases::supplier::purchase_offering;

const SUPPLIER: &str = "集成测试商务供应商";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let _serial = DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|error| error.into_inner());
    let base = CommerceFixture::new(session)?;
    let sku = base.product()?;
    let sku_id = text(&sku, "id")?;
    let excluded = purchase_offering(session, &base.token, &base.account, sku_id, "19.00", "0.13")?;
    let offerings = base.request("GET", &format!("/admin/supplier-offerings?sku_id={sku_id}"), None)?;
    let offerings = array(&offerings, "items")?;
    let selected = find(offerings, "supplier_name", SUPPLIER)?;
    let selected = text(selected, "supplier_id")?;
    let other = find(offerings, "supplier_id", text(&excluded, "supplier_id")?)?;
    let other_name = text(other, "supplier_name")?;
    let (inquiry, task, line) = submitted_for_sku(&base, &sku, &base.account)?;
    let detail_path = format!("/admin/procurement-inquiries/{inquiry}?task_id={task}");
    let detail = base.request("GET", &detail_path, None)?;
    let work = find(array(&detail, "work_items")?, "id", &task)?;
    ensure(array(work, "line_ids")?.contains(&json!(line)), "selected row is not in the procurement task")?;
    let inquiry_version = detail["version"].to_string();
    let task_version = work["version"].to_string();
    let mut fields = vec![
        ("transfer_request_id", REQUEST_ID),
        ("inquiry_id", inquiry.as_str()),
        ("inquiry_task_id", task.as_str()),
        ("actual_inquiry_version", inquiry_version.as_str()),
        ("actual_procurement_task_version", task_version.as_str()),
        ("inquiry_line_id", line),
        ("supplier_id", selected),
    ];
    let archive = if case.id == "TC_2556" {
        submit(case, &base, &fields, &detail["version"], &work["version"])?
    } else {
        let archive = create_transfer(
            session,
            &base.token,
            "it-quote-preview-empty-workbook",
            "supplier_quote_archive",
            json!({
            "inquiry_id":inquiry, "task_id":task, "expected_version":detail["version"], "task_version":work["version"],
                "line_ids":[line], "supplier_ids":[selected],
            }),
        )?;
        exports::result(session, &base.token, &archive)?
    };
    let workbook = single_workbook(&archive)?;
    let mut sheet = ZipArchive::new(Cursor::new(&workbook))?;
    let mut strings = String::new();
    sheet.by_name("xl/sharedStrings.xml")?.read_to_string(&mut strings)?;
    for expected in [SKU_CODE, SUPPLIER, selected, line, sku_id] {
        ensure(strings.contains(expected), &format!("quotation sheet omitted selected value {expected}"))?;
    }
    ensure(!strings.contains(other_name), "quotation sheet contains the unselected supplier")?;
    if case.id == "TC_2556" {
        return Ok(());
    }
    let quote_path = format!("/admin/procurement-inquiries/{inquiry}/internal-quotes?task_id={task}");
    let prior_quotes = base.request("GET", &quote_path, None)?;
    let input = BASE64_STANDARD.encode(fill_supplier_reply(workbook)?);
    fields.push(("quote_xlsx_base64", &input));
    let preview = submit(case, &base, &fields, &detail["version"], &work["version"])?;
    let preview: Value = serde_json::from_slice(&BASE64_STANDARD.decode(text(&preview, "content_base64")?)?)?;
    ensure(preview["issues"] == json!([]), &format!("valid supplier reply was flagged: {preview}"))?;
    let [row] = array(&preview, "rows")? else { return Err("expected exactly one reply preview row".into()) };
    let quote = &row["quote"];
    expect_field(quote, "line_id", &json!(line))?;
    expect_field(quote, "supplier_id", &json!(selected))?;
    expect_field(&quote["terms"], "unit_cost_gross", &json!("21"))?;
    expect_field(&quote["terms"], "input_tax_rate", &json!("0.13"))?;
    expect_field(&quote["terms"], "available_quantity", &json!("1"))?;
    ensure(
        base.request("GET", &quote_path, None)? == prior_quotes,
        "preview changed the original internal quotation list",
    )?;
    let current = base.request("GET", &detail_path, None)?;
    expect_field(&current, "version", &detail["version"])?;
    expect_field(find(array(&current, "work_items")?, "id", &task)?, "version", &work["version"])
}

fn submit(
    case: &Case,
    base: &CommerceFixture<'_>,
    fields: &[(&str, &str)],
    inquiry_version: &Value,
    task_version: &Value,
) -> Result<Value> {
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, fields)?)?;
    payload["input"]["expected_version"] = inquiry_version.clone();
    payload["input"]["task_version"] = task_version.clone();
    let response = base.session.request(
        &case.method,
        &case.url,
        Some(&base.token),
        Some(&payload),
        case.expected_status,
    )?;
    ok(&response)?;
    let result = exports::result(base.session, &base.token, &response["data"])?;
    expect_field(&result["metadata"], "kind", &payload["kind"])?;
    Ok(result)
}

fn single_workbook(result: &Value) -> Result<Vec<u8>> {
    expect_field(result, "content_type", &json!("application/zip"))?;
    let bytes = BASE64_STANDARD.decode(text(result, "content_base64")?)?;
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    ensure(archive.len() == 1, "archive did not limit output to the selected supplier")?;
    let mut file = archive.by_index(0)?;
    ensure(file.name()? == format!("1-{SUPPLIER}报价表.xlsx"), "archive member has the wrong supplier name")?;
    let mut workbook = Vec::new();
    file.read_to_end(&mut workbook)?;
    Ok(workbook)
}

fn fill_supplier_reply(workbook: Vec<u8>) -> Result<Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(workbook))?;
    let mut output = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let mut file = archive.by_index(index)?;
        let name = file.name()?.into_owned();
        output.start_file(&name, SimpleFileOptions::default())?;
        if name == "xl/worksheets/sheet1.xml" {
            let mut sheet = String::new();
            file.read_to_string(&mut sheet)?;
            for (cell, value) in
                [("K5", "21.00"), ("L5", "13"), ("M5", "1"), ("N5", "0"), ("O5", "集成测试报价")]
            {
                let start = sheet.find(&format!("<c r=\"{cell}\"")).ok_or("missing quote input cell")?;
                let end = start + sheet[start..].find("/>").ok_or("expected a blank reply cell")? + 2;
                ensure(!sheet[start..end - 2].contains('>'), "generated reply cell was not blank")?;
                let replacement = format!(r#"<c r="{cell}" t="inlineStr"><is><t>{value}</t></is></c>"#);
                sheet.replace_range(start..end, &replacement);
            }
            output.write_all(sheet.as_bytes())?;
        } else {
            std::io::copy(&mut file, &mut output)?;
        }
    }
    Ok(output.finish()?.into_inner())
}
