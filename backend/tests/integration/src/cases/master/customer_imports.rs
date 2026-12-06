use serde_json::{Value, json};

use super::{Admin, customer, empty, error, message_contains, one, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::expect_field;

const IMPORT: &str = "/admin/customers/import/jobs";
const JOBS: &str = "/admin/background-jobs";
const JOB_LIST: &str = "/admin/background-jobs?domain_job_type=CUSTOMER_IMPORT";
const REQUEST: &str = "IT-CUSTOMER-IMPORT-SCENARIO";
const NAME: &str = "集成测试客户主体";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    customer::enroll_admin(&admin)?;
    let vars = [("request_id", REQUEST)];
    match case.id.as_str() {
        "TC_2108" | "TC_2109" => {
            let response = admin.case(case, &vars, &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            message_contains(&response, if case.id == "TC_2108" { "1–1000 行" } else { "行号" })?;
            empty(&admin.get(JOB_LIST)?)
        },
        "TC_430" | "TC_2088" => {
            let response = admin.case(case, &vars, &[])?;
            complete_job(&admin, &response["data"], if case.id == "TC_2088" { 1 } else { 0 })?;
            if case.id == "TC_2088" {
                let path = format!("{IMPORT}/{}/result-rows?status=failed", text(&response["data"], "id")?);
                assert_failed_rows(&admin.get(&path)?, &[3])?;
            }
            Ok(())
        },
        "TC_2086" | "TC_2087" => {
            let original = submission(&admin, json!([{"row_number": 2, "legal_name": NAME}]))?;
            let response = admin.case(case, &vars, &[])?;
            let saved = admin.get(&format!("{JOBS}/{}", text(&original, "id")?))?;
            expect_field(&saved, "version", &original["version"])?;
            expect_field(one(&admin.get(JOB_LIST)?, 20)?, "id", &original["id"])?;
            if case.id == "TC_2087" {
                return error(&response, "CONFLICT", None);
            }
            expect_field(&response["data"], "id", &original["id"])
        },
        "TC_432" | "TC_2107" => {
            let original = submission(
                &admin,
                json!([
                    {"row_number": 2, "legal_name": ""}, {"row_number": 3, "legal_name": NAME}, {"row_number": 5, "legal_name": "  "},
                ]),
            )?;
            complete_job(&admin, &original, 2)?;
            let id = text(&original, "id")?;
            if case.id == "TC_432" {
                let response = admin.case(case, &[("customer_import_job_id", id)], &[])?;
                return assert_failed_rows(&response["data"], &[2, 5]);
            }
            let viewer = admin.with_permissions(&["customer:create"])?;
            let response = viewer.case(case, &[("customer_import_job_id", id)], &[])?;
            error(&response, "PERMISSION_DENIED", None)?;
            expect_field(&response, "data", &Value::Null)?;
            let authorized = admin.get(&format!("{IMPORT}/{id}/result-rows?status=failed"))?;
            assert_failed_rows(&authorized, &[2, 5])
        },
        "TC_2110" => {
            let submitted = submission(&admin, json!([{"row_number": 2, "legal_name": NAME}]))?;
            let id = text(&submitted, "id")?;
            let before = admin.get(&format!("{JOBS}/{id}"))?;
            expect_field(&before, "status", &json!("pending"))?;
            expect_field(&before, "finished_at", &Value::Null)?;
            let response = admin.case(case, &[("customer_import_job_id", id)], &[])?;
            error(&response, "CONFLICT", None)?;
            expect_field(&response, "data", &Value::Null)?;
            message_contains(&response, "结束")
        },
        _ => Err(format!("unmapped customer import case {}", case.id).into()),
    }
}

fn submission(admin: &Admin<'_>, rows: Value) -> Result<Value> {
    admin.send("POST", IMPORT, &json!({"request_id": REQUEST, "file_name": "fixture.xlsx", "rows": rows}))
}

fn complete_job(admin: &Admin<'_>, submitted: &Value, failed: u64) -> Result<()> {
    let id = text(submitted, "id")?;
    expect_field(submitted, "status", &json!("pending"))?;
    expect_field(submitted, "total_count", &json!(1 + failed))?;
    if admin.session.tick_customer_import()? != 1 {
        return Err("production customer worker did not claim the import fixture".into());
    }
    let actual = admin.get(&format!("{JOBS}/{id}"))?;
    expect_field(&actual, "processed_count", &json!(1 + failed))?;
    expect_field(&actual, "failed_count", &json!(failed))?;
    expect_field(&actual, "success_count", &json!(1))?;
    let customers = admin.get("/admin/customers/all-authorized")?;
    let saved = one(&customers, 20)?;
    expect_field(saved, "legal_name", &json!(NAME))?;
    text(saved, "party_id")?;
    Ok(())
}

fn assert_failed_rows(data: &Value, expected: &[u64]) -> Result<()> {
    let rows = data.as_array().ok_or("expected customer import result array")?;
    let actual: Vec<_> = rows.iter().filter_map(|row| row["row_number"].as_u64()).collect();
    if actual != expected || rows.len() != expected.len() {
        return Err(format!("expected failed Excel rows {expected:?}, got {actual:?}").into());
    }
    for row in rows {
        text(row, "message")?;
    }
    Ok(())
}
