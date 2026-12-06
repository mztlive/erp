use std::io::{Cursor, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::prelude::{BASE64_STANDARD, Engine as _};
use zip::{ZipWriter, write::SimpleFileOptions};

use super::exports::result;
use super::transfers::{
    DATA_TRANSFER_TRIALS, REQUEST_ID, TRANSFERS, create_transfer, exercise_http, private_body,
};
use super::*;
use crate::cases::commerce::fixtures::{CUSTOMER_NAME, CommerceFixture, PRODUCT_NAME, SKU_CODE, UNIT_CODE};

const INQUIRIES: &str = "/admin/sales-inquiries";
const SECONDS_PER_DAY: u64 = 86_400;

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let _serial = DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = CommerceFixture::new(session)?;
    let admin = &fixture.token;
    let sku = fixture.product()?;
    let day = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() / SECONDS_PER_DAY;
    let workbook_sku = if case.id == "TC_2591" { "IT-UNKNOWN-PREVIEW-SKU" } else { SKU_CODE };
    let workbook = inquiry_workbook(workbook_sku, day + 25_569 + 14)?;
    let content = BASE64_STANDARD.encode(workbook);
    let list_path = format!("{INQUIRIES}?customer_id={}&page_size=20", fixture.customer_id);
    let bindings = [("transfer_request_id", REQUEST_ID), ("inquiry_xlsx_base64", content.as_str())];
    if case.id == "TC_2566" {
        expect_field(&get_data(session, admin, &list_path)?, "total", &json!(0))?;
        let vars = [bindings[0], bindings[1], ("customer_id", fixture.customer_id.as_str())];
        let submitted = exercise(case, session, Some(admin), &vars)?;
        ok(&submitted)?;
        let job = &submitted["data"];
        let preview = complete(session, admin, job)?;
        assert_preview(&preview, 0, false)?;
        let context = get_data(session, admin, &format!("{TRANSFERS}/{}/context", text(job, "id")?))?;
        expect_field(&context["context"], "customer_id", &json!(fixture.customer_id))?;
        expect_field(&context, "resume_state", &json!("ready"))?;
        return expect_field(&get_data(session, admin, &list_path)?, "total", &json!(0));
    }
    let inquiry = draft(&fixture, &sku, day)?;
    let id = text(&inquiry, "id")?;
    let before = get_data(session, admin, &format!("{INQUIRIES}/{id}"))?;
    let vars = [bindings[0], bindings[1], ("inquiry_id", id)];
    expect_field(&before, "version", &json!(1))?;
    if case.id == "TC_2568" {
        advance(&fixture, &before, day)?;
        let denied = exercise(case, session, Some(admin), &vars)?;
        failed(&denied, "CONFLICT")?;
        return expect_field(&get_data(session, admin, TRANSFERS)?, "total", &json!(0));
    }
    if case.id == "TC_2567" {
        let submitted = exercise(case, session, Some(admin), &vars)?;
        ok(&submitted)?;
        let preview = complete(session, admin, &submitted["data"])?;
        assert_preview(&preview, 1, false)?;
        let after = get_data(session, admin, &format!("{INQUIRIES}/{id}"))?;
        expect_field(&after, "version", &json!(1))?;
        return expect_field(&after, "draft", &before["draft"]);
    }
    let actor_is_owner = !matches!(case.id.as_str(), "TC_2586" | "TC_2596");
    let job = create_transfer(
        session,
        admin,
        REQUEST_ID,
        "inquiry_preview",
        json!({
            "file_name":"inquiry-fixture.xlsx", "content_base64":content, "inquiry_id":id, "expected_version":1,
        }),
    )?;
    let job_id = text(&job, "id")?;
    let vars = [("transfer_id", job_id)];
    if case.id == "TC_2587" {
        let pending = get_data(session, admin, &format!("{TRANSFERS}/{job_id}"))?;
        expect_field(&pending, "finished_at", &Value::Null)?;
        let context = private_body(&exercise_http(case, session, admin, &vars)?)?;
        expect_field(&context["data"], "resume_state", &json!("pending"))?;
        return expect_field(&context["data"], "can_cancel", &json!(true));
    }
    let preview = complete(session, admin, &job)?;
    assert_preview(&preview, 1, case.id == "TC_2591")?;
    if case.id == "TC_2588" {
        session.change_data_transfer_fixture(&fixture.account, job_id, "expire_context")?;
        let response = private_body(&exercise_http(case, session, admin, &vars)?)?;
        expect_field(&response["data"], "kind", &json!("inquiry_preview"))?;
        expect_field(&response["data"], "resume_state", &json!("expired"))?;
        return expect_field(&response["data"], "context", &json!({}));
    }
    if !actor_is_owner {
        provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, &["*:*"], &[])?;
        let outsider = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
        if case.id == "TC_2586" {
            let authorized = get_data(session, admin, &format!("{TRANSFERS}/{job_id}/context"))?;
            expect_field(&authorized, "resume_state", &json!("ready"))?;
        }
        let denied = exercise(case, session, Some(&outsider), &vars)?;
        failed(&denied, "PERMISSION_DENIED")?;
        return expect_field(&denied, "data", &Value::Null);
    }
    let expected = match case.id.as_str() {
        "TC_2589" => "ready",
        "TC_2590" => {
            advance(&fixture, &before, day)?;
            "stale"
        },
        "TC_2591" => "invalid",
        "TC_2592" => {
            let confirm = fixture.request("POST", &format!("{INQUIRIES}/{id}/imports/confirm"), Some(&json!({
                "command_key":"it-confirm-transfer-preview", "expected_version":1, "preview_id":preview["preview_id"],
                "input_fingerprint":preview["input_fingerprint"], "confirm_merge_duplicates":false,
            })))?;
            expect_field(&confirm, "inquiry_id", &json!(id))?;
            let confirmed = get_data(session, admin, &format!("{INQUIRIES}/{id}"))?;
            expect_field(&confirmed, "version", &json!(2))?;
            let [line] = array(&confirmed["draft"], "lines")? else {
                return Err("expected one confirmed inquiry line".into());
            };
            expect_field(line, "quantity", &json!("2"))?;
            "confirmed"
        },
        id => return Err(format!("unrecognized preview continuation case {id}").into()),
    };
    let body = private_body(&exercise_http(case, session, admin, &vars)?)?;
    let context = &body["data"];
    expect_field(context, "kind", &json!("inquiry_preview"))?;
    expect_field(context, "resume_state", &json!(expected))?;
    expect_field(context, "preview_expires_at", &preview["expires_at"])?;
    expect_field(context, "can_cancel", &json!(false))?;
    expect_field(&context["context"], "inquiry_id", &json!(id))?;
    expect_field(&context["context"], "inquiry_no", &before["inquiry_no"])?;
    if case.id == "TC_2591" {
        ensure(
            text(context, "resume_reason")?.contains("修正文件"),
            "invalid preview lacks a repair instruction",
        )?;
    }
    Ok(())
}

fn draft(fixture: &CommerceFixture<'_>, sku: &Value, day: u64) -> Result<Value> {
    let created = fixture.request("POST", INQUIRIES, Some(&json!({
        "command_key":"it-preview-create-inquiry", "data":{
            "customer_id":fixture.customer_id, "customer_name":CUSTOMER_NAME, "sales_owner_user_id":fixture.account,
            "business_org_unit_id":fixture.org_id, "deadline_at":(day + 30) * SECONDS_PER_DAY,
            "draft":{"lines":[{
                "line_id":"it-preview-baseline-line", "sku_id":sku["id"], "sku_revision_id":sku["current_revision_id"],
                "sku_code":SKU_CODE, "product_name":PRODUCT_NAME, "specification":"标准规格", "unit_code":UNIT_CODE,
                "quantity_scale":0, "quantity":"1", "fulfillment_kind":"physical", "delivery_due_at":(day + 14) * SECONDS_PER_DAY,
                "allocations":[{"allocation_id":"it-preview-baseline-address", "recipient":"测试收货人", "phone":"13800000000",
                    "region_code":"440305", "region_name":"南山区", "address":"测试路1号", "quantity":"1"}],
            }]},
        },
    })))?;
    expect_field(&created, "version", &json!(1))?;
    expect_field(&created, "status", &json!("draft"))?;
    Ok(json!({"id":text(&created, "inquiry_id")?}))
}

fn advance(fixture: &CommerceFixture<'_>, before: &Value, day: u64) -> Result<()> {
    let id = text(before, "id")?;
    let saved = fixture.request(
        "PUT",
        &format!("{INQUIRIES}/{id}/draft"),
        Some(&json!({
            "command_key":"it-preview-change-inquiry", "expected_version":1, "data":before["draft"],
            "deadline_at":(day + 31) * SECONDS_PER_DAY,
        })),
    )?;
    expect_field(&saved, "version", &json!(2))
}

fn complete(session: &TestSession, admin: &str, job: &Value) -> Result<Value> {
    let file = result(session, admin, job)?;
    expect_field(&file, "content_type", &json!("application/json"))?;
    Ok(serde_json::from_slice(&BASE64_STANDARD.decode(text(&file, "content_base64")?)?)?)
}

fn assert_preview(preview: &Value, version: u64, invalid: bool) -> Result<()> {
    text(preview, "preview_id")?;
    text(preview, "input_fingerprint")?;
    expect_field(preview, "expected_version", &json!(version))?;
    ensure(preview["expires_at"].is_i64(), "preview expiration is missing")?;
    let errors = array(preview, "errors")?;
    array(preview, "merges")?;
    if invalid {
        return ensure(
            !errors.is_empty() && errors.iter().any(|issue| issue["row_number"] == 2),
            &format!("expected a validation error for the unknown SKU at row 2: {errors:?}"),
        );
    }
    ensure(errors.is_empty(), &format!("valid workbook produced row errors: {errors:?}"))?;
    let [line] = array(&preview["data"], "lines")? else { return Err("expected one preview item".into()) };
    expect_field(line, "sku_code", &json!(SKU_CODE))?;
    expect_field(line, "quantity", &json!("2"))
}

fn inquiry_workbook(sku: &str, delivery_day: u64) -> Result<Vec<u8>> {
    let workbook = r#"<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="商品清单" r:id="r1"/><sheet name="配送需求" r:id="r2"/><sheet name="填写说明" r:id="r3"/></sheets></workbook>"#;
    let relations = r#"<Relationships><Relationship Target="worksheets/sheet1.xml" Id="r1"/><Relationship Id="r2" Target="worksheets/sheet2.xml"/><Relationship Id="r3" Target="worksheets/sheet3.xml"/></Relationships>"#;
    let products = worksheet(&[
        &["SKU编码", "商品名称", "规格", "单位", "需求数量", "销售价", "需求备注"],
        &[sku, PRODUCT_NAME, "标准规格", UNIT_CODE, "2", "25.00", "集成测试需求"],
    ]);
    let delivery_day = delivery_day.to_string();
    let delivery = worksheet(&[
        &[
            "SKU编码",
            "收件人",
            "联系电话",
            "省",
            "市",
            "区县",
            "详细地址",
            "配送数量",
            "要求交付日期",
            "交付条件",
        ],
        &[
            sku,
            "集成测试收货人",
            "13800000000",
            "广东省",
            "广州市",
            "天河区",
            "测试地址 2 号",
            "2",
            &delivery_day,
            "",
        ],
    ])
    .replace(
        &format!(r#"<c r="I2" t="inlineStr"><is><t>{delivery_day}</t></is></c>"#),
        &format!(r#"<c r="I2" s="1"><v>{delivery_day}</v></c>"#),
    );
    let marker = worksheet(&[&["模板版本", "sales-inquiry-v1"]]);
    let files = [
        ("xl/workbook.xml", workbook),
        ("xl/_rels/workbook.xml.rels", relations),
        ("xl/worksheets/sheet1.xml", &products),
        ("xl/worksheets/sheet2.xml", &delivery),
        ("xl/worksheets/sheet3.xml", &marker),
    ];
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        archive.start_file(name, SimpleFileOptions::default())?;
        archive.write_all(content.as_bytes())?;
    }
    Ok(archive.finish()?.into_inner())
}

fn worksheet(rows: &[&[&str]]) -> String {
    let mut cells = String::new();
    for (row, values) in rows.iter().enumerate() {
        for (column, value) in (b'A'..=b'Z').zip(values.iter()) {
            let cell = format!("{}{}", char::from(column), row + 1);
            cells.push_str(&format!(r#"<c r="{cell}" t="inlineStr"><is><t>{value}</t></is></c>"#));
        }
    }
    format!("<worksheet><sheetData>{cells}</sheetData></worksheet>")
}
