use serde_json::{Value, json};

use super::catalog_assets::Multipart;
use super::{Admin, customer, empty, error, message_contains, number, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::expect_field;

const WORKBOOK: &[u8] = include_bytes!("fixtures/catalog-price-list.xlsx");
const WORKBOOK_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const REQUEST: &str = "IT-CATALOG-INGEST";
const BRAND_REQUEST: &str = "00000000-0000-4000-8000-000000000101";
const IMPORT_FORM: &str = "/admin/products/import";
const UPLOADS: &str = "/admin/products/import-uploads";
const PRODUCT_JOBS: &str = "/admin/products/import-jobs";
const BRAND_JOBS: &str = "/admin/product-brands/import/jobs";
const JOBS: &str = "/admin/background-jobs";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    if case.id == "TC_1922" {
        let job = admin.send(
            "POST",
            BRAND_JOBS,
            &json!({
                "request_id": BRAND_REQUEST, "file_name": "fixture.xlsx",
                "rows": [{"row_number": 2, "name": "运行中品牌导入夹具"}]
            }),
        )?;
        return verify_running_download(case, &admin, &admin, &job, "brand_import_job_id");
    }
    if case.url.starts_with(BRAND_JOBS) {
        return verify_brand_job(case, &admin);
    }
    customer::enroll_admin(&admin)?;
    if case.id == "TC_286" {
        return verify_workbook(case, &admin);
    }
    let uploader =
        admin.with_permissions(&["product:create", "product:list", "product:detail", "file_asset:create"])?;
    customer::enroll_test_account(&admin, &uploader)?;
    if case.id == "TC_1923" {
        let job = submit_workbook(&uploader)?;
        return verify_running_download(case, &admin, &uploader, &job, "product_import_job_id");
    }
    if matches!(case.id.as_str(), "TC_272" | "TC_1912") {
        return verify_bad_form(case, &uploader);
    }
    if case.url.starts_with(UPLOADS) {
        return verify_direct(case, &uploader);
    }
    verify_workbook(case, &uploader)
}

fn verify_running_download(
    case: &Case,
    admin: &Admin<'_>,
    owner: &Admin<'_>,
    job: &Value,
    variable: &str,
) -> Result<()> {
    let id = text(job, "id")?;
    let profile = owner.get("/account/profile")?;
    admin.session.change_job_fixture("claim_import", id, text(&profile, "userid")?)?;
    let path = format!("{JOBS}/{id}");
    let before = admin.get(&path)?;
    expect_field(&before, "status", &json!("running"))?;
    expect_field(&before, "version", &json!(2))?;
    expect_field(&before, "requested_by", &profile["userid"])?;
    let response = owner.case(case, &[(variable, id)], &[])?;
    error(&response, "CONFLICT", None)?;
    message_contains(&response, "结束")?;
    expect_field(&response, "data", &Value::Null)?;
    let after = admin.get(&path)?;
    expect_field(&after, "version", &before["version"])?;
    expect_field(&after, "processed_count", &before["processed_count"])
}

fn workbook_form(with_file: bool, file_name: &str) -> Multipart {
    let mut form = Multipart::default();
    form.text("request_id", REQUEST);
    if with_file {
        form.file("file", file_name, WORKBOOK_MIME, WORKBOOK);
    }
    form
}

fn verify_bad_form(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let response =
        workbook_form(case.id == "TC_1912", "产品报价表.csv").send(admin, &case.method, &case.url)?;
    response.expect_status(&case.method, &case.url, case.expected_status)?;
    let body = response.json()?;
    expect_field(&body, "success", &json!(false))?;
    error(&body, "INVALID_REQUEST", None)?;
    if case.id == "TC_1912" {
        let message = text(&body, "errorMessage")?;
        if !message.to_ascii_lowercase().contains("xlsx") {
            return Err(format!("expected the XLSX restriction in response: {message}").into());
        }
    } else {
        message_contains(&body, "文件")?;
    }
    empty(&admin.get(PRODUCT_JOBS)?)
}

fn submit_workbook(admin: &Admin<'_>) -> Result<Value> {
    let response = workbook_form(true, "product_workbook.xlsx").send(admin, "POST", IMPORT_FORM)?;
    response.expect_status("POST", IMPORT_FORM, 200)?;
    let body = response.json()?;
    expect_field(&body, "success", &json!(true))?;
    let job = &body["data"];
    text(job, "id")?;
    expect_field(job, "file_name", &json!("product_workbook.xlsx"))?;
    expect_field(job, "status", &json!("pending"))?;
    expect_field(job, "total_count", &json!(2))?;
    expect_field(job, "processed_count", &json!(0))?;
    Ok(job.clone())
}

fn verify_workbook(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let job = submit_workbook(admin)?;
    let id = text(&job, "id")?;
    let path = format!("{PRODUCT_JOBS}/{id}");
    if case.id == "TC_271" {
        let saved = admin.get(&path)?;
        for field in ["id", "status", "file_name", "total_count", "version"] {
            expect_field(&saved, field, &job[field])?;
        }
        return Ok(());
    }
    if case.id == "TC_286" {
        seed_supplier(admin)?;
        if admin.session.tick_product_import()? != 1 {
            return Err("product worker did not claim the workbook fixture".into());
        }
        let saved = admin.get(&path)?;
        expect_field(&saved, "processed_count", &json!(2))?;
        expect_field(&saved, "success_count", &json!(1))?;
        expect_field(&saved, "failed_count", &json!(1))?;
    }
    let response = admin.case(case, &[("product_import_job_id", id)], &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_281" => {
            let listed = one(data, 10)?;
            expect_field(listed, "id", &job["id"])?;
            expect_field(listed, "status", &job["status"])?;
            expect_field(listed, "total_count", &job["total_count"])
        },
        "TC_283" => {
            for field in ["id", "status", "version", "file_name"] {
                expect_field(data, field, &job[field])?;
            }
            Ok(())
        },
        "TC_284" => {
            expect_field(data, "total", &json!(2))?;
            let [first, second] = page(data, 1, 10)? else {
                return Err("expected two workbook item rows".into());
            };
            for (row, number, name) in [(first, 2, "导入报价成功行"), (second, 3, "导入报价失败行")]
            {
                expect_field(row, "source_row_no", &json!(number))?;
                expect_field(row, "name", &json!(name))?;
                expect_field(row, "status", &Value::Null)?;
            }
            Ok(())
        },
        "TC_286" => {
            let Some([row]) = data["rows"].as_array().map(Vec::as_slice) else {
                return Err(format!("expected only the failed workbook row: {data}").into());
            };
            expect_field(row, "source_row_no", &json!(3))?;
            if row["cells"][7] != "导入报价失败行" || row["cells"][9] != "invalid-price" {
                return Err(format!("failed workbook row did not preserve the original cells: {row}").into());
            }
            text(row, "result_summary")?;
            Ok(())
        },
        _ => unreachable!(),
    }
}

fn verify_direct(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let bytes = WORKBOOK.len() as u64;
    let numbers = [("product_workbook_bytes", bytes)];
    let common = [("request_id", REQUEST)];
    let initialized = if case.id == "TC_273" {
        admin.case(case, &common, &numbers)?["data"].clone()
    } else {
        admin.send(
            "POST",
            UPLOADS,
            &json!({"file_name": "fixture.xlsx", "byte_size": bytes, "request_id": REQUEST}),
        )?
    };
    let upload = text(&initialized, "upload_id")?;
    let key = text(&initialized, "object_key")?;
    let vars = [("request_id", REQUEST), ("upload_id", upload), ("upload_object_key", key)];
    expect_field(&initialized, "total_parts", &json!(1))?;
    if number(&initialized, "part_size")? < bytes || number(&initialized, "part_url_ttl_secs")? == 0 {
        return Err(format!("invalid direct upload plan: {initialized}").into());
    }
    if case.id == "TC_273" {
        return Ok(());
    }
    let part_path = format!("{UPLOADS}/{upload}/parts/1?object_key={key}&request_id={REQUEST}");
    let part = if case.id == "TC_275" {
        admin.case(case, &vars, &numbers)?["data"].clone()
    } else {
        admin.get(&part_path)?
    };
    let url = text(&part, "url")?;
    if !url.contains("partNumber=1") || !url.contains("uploadId=") || number(&part, "expires_in_secs")? == 0 {
        return Err(format!("presigned URL omitted multipart fields for part one: {part}").into());
    }
    match case.id.as_str() {
        "TC_275" => Ok(()),
        "TC_277" => {
            let etag = admin.session.upload_fixture_part(url, WORKBOOK)?;
            let mut vars = vars.to_vec();
            // The placeholder is already quoted by the case JSON.
            vars.push(("uploaded_part_etag", etag.trim_matches('"')));
            let response = admin.case(case, &vars, &numbers)?;
            let id = text(&response["data"], "id")?;
            let saved = admin.get(&format!("{PRODUCT_JOBS}/{id}"))?;
            expect_field(&saved, "id", &response["data"]["id"])?;
            expect_field(&saved, "file_name", &json!("fixture.xlsx"))?;
            expect_field(&saved, "total_count", &json!(2))
        },
        "TC_279" => {
            let response = admin.case(case, &vars, &numbers)?;
            expect_field(&response, "data", &Value::Null)?;
            let rejected = admin
                .session
                .upload_fixture_part(url, WORKBOOK)
                .expect_err("aborted upload accepted a signed part");
            if !rejected.to_string().contains("404") {
                return Err(format!("aborted upload was not rejected as absent: {rejected}").into());
            }
            empty(&admin.get(PRODUCT_JOBS)?)
        },
        _ => unreachable!(),
    }
}

fn seed_supplier(admin: &Admin<'_>) -> Result<()> {
    admin.send(
        "POST",
        "/admin/unit-of-measures",
        &json!({"unit_code": "JIAN", "name": "件", "symbol": "件", "quantity_scale": 0}),
    )?;
    admin.send("POST", "/admin/product-brands", &json!({"name": "报价表测试品牌"}))?;
    admin.send(
        "POST",
        "/admin/product-categories",
        &json!({"name": "报价表测试分类", "product_kind": "PHYSICAL"}),
    )?;
    let company = admin.send(
        "POST",
        "/admin/companies",
        &json!({"party_no": "IT-IMPORT-COMPANY", "legal_name": "报价表夹具公司", "status": "active"}),
    )?;
    let current = admin.get("/account/profile")?;
    admin.send("POST", "/admin/supplier-profiles", &json!({
        "idempotency_key": "it-import-workbook-supplier", "party_no": "IT-IMPORT-SUP-PARTY", "supplier_no": "IT-IMPORT-SUP",
        "legal_name": "报价表夹具供应商", "settlement_mode": "monthly", "reconciliation_cycle": "monthly",
        "payment_term_snapshot": "PERIOD_MONTH_15", "invoice_type": "vat_special", "invoice_tax_rate": "0.13",
        "signing_entity_party_id": company["id"], "payment_entity_party_id": company["id"], "maintainer_user_id": current["userid"],
        "capability_codes": ["physical"], "qualifications": [], "capability_owners": [{"capability_code": "physical", "owner_user_id": current["userid"]}],
        "effective_from": "2026-01-01", "change_reason": "报价表导入测试",
    }))?;
    Ok(())
}

fn verify_brand_job(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let vars = [("request_id", BRAND_REQUEST)];
    let jobs = format!("{JOBS}?domain_job_type=BRAND_IMPORT");
    if case.id == "TC_1921" {
        let response = admin.case(case, &vars, &[])?;
        error(&response, "INVALID_REQUEST", None)?;
        message_contains(&response, "行号")?;
        return empty(&admin.get(&jobs)?);
    }
    let original = if matches!(case.id.as_str(), "TC_1913" | "TC_1914") {
        admin.send("POST", BRAND_JOBS, &json!({"request_id": BRAND_REQUEST, "file_name": "fixture.xlsx", "rows": [{"row_number": 2, "name": "集成测试资料"}]}))?
    } else {
        Value::Null
    };
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    if case.id == "TC_1913" {
        expect_field(data, "id", &original["id"])?;
        expect_field(one(&admin.get(&jobs)?, 20)?, "id", &original["id"])?;
        return Ok(());
    }
    if case.id == "TC_1914" {
        error(&response, "CONFLICT", None)?;
        let saved = admin.get(&format!("{JOBS}/{}", text(&original, "id")?))?;
        expect_field(&saved, "version", &original["version"])?;
        return expect_field(one(&admin.get(&jobs)?, 20)?, "id", &original["id"]);
    }
    let id = text(data, "id")?;
    let total = if case.id == "TC_1915" { 2 } else { 1 };
    expect_field(data, "status", &json!("pending"))?;
    expect_field(data, "total_count", &json!(total))?;
    if admin.session.tick_brand_import()? != 1 {
        return Err("production brand worker did not claim its fixture task".into());
    }
    let completed = admin.get(&format!("{JOBS}/{id}"))?;
    expect_field(&completed, "processed_count", &json!(total))?;
    expect_field(&completed, "success_count", &json!(1))?;
    expect_field(&completed, "failed_count", &json!(total - 1))?;
    let brand_list =
        admin.get("/admin/product-brands?name=%E9%9B%86%E6%88%90%E6%B5%8B%E8%AF%95%E8%B5%84%E6%96%99")?;
    expect_field(one(&brand_list, 20)?, "name", &json!("集成测试资料"))?;
    if total == 2 {
        let failures = admin.get(&format!("{BRAND_JOBS}/{id}/failures"))?;
        let Some([row]) = failures["rows"].as_array().map(Vec::as_slice) else {
            return Err(format!("expected one failed import row: {failures}").into());
        };
        expect_field(row, "row_number", &json!(3))?;
        let Some([result]) = failures["results"].as_array().map(Vec::as_slice) else {
            return Err(format!("expected one failure summary for the original Excel row: {failures}").into());
        };
        expect_field(result, "row_number", &json!(3))?;
        text(result, "message")?;
    }
    Ok(())
}
