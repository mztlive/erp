use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{Admin, empty, error, message_contains, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

pub(super) const BATCHES: &str = "/admin/legacy-import-batches";
pub(super) const JOBS: &str = "/admin/background-jobs";
const RUN: &str = "legacy-integration";
const BATCH_NUMBER: &str = "IT-IMP-legacy-integration";
const DATE: &str = "2026-10-01";
const MATERIALS: [(&str, &str, &str); 3] = [
    ("sanitized_file_asset_id", "successful_sanitized_file_asset_id", "successful-sanitized.pdf"),
    ("manifest_file_asset_id", "success_manifest_file_asset_id", "success-manifest.pdf"),
    ("diagnostic_file_asset_id", "failure_diagnostic_file_asset_id", "failure-diagnostic.pdf"),
];

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    let missing = [("missing_import_batch_id", ABSENT_FIXTURE_ID)];
    match case.id.as_str() {
        "TC_653" => return error(&admin.case(case, &[], &[])?, "QUERY_INVALID", None),
        "TC_658" | "TC_2407" | "TC_2422" => {
            return error(&admin.case(case, &missing, &[])?, "NOT_FOUND", None);
        },
        "TC_2401" => {
            let response = admin.case(case, &[], &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            return message_contains(&response, "排序");
        },
        _ => {},
    }

    let fixture = super::source::create_source(&admin, "IT-IMPORT-SOURCE")?;
    let source_id = text(&fixture, "id")?;
    let vars = [("run_id", RUN), ("source_system_id", source_id)];
    match case.id.as_str() {
        "TC_654" => {
            let response = admin.case(case, &vars, &[])?;
            verify_batch(&response["data"], source_id)?;
            verify_single_row(&admin, &response["data"])?;
            verify_single_job(&admin, &response["data"])
        },
        "TC_655" | "TC_2405" | "TC_3489" => verify_replay(case, &admin, source_id, &vars),
        "TC_2404" => verify_materials(case, &admin, source_id, &vars),
        "TC_656" | "TC_2402" => {
            let response = admin.case(case, &vars, &[])?;
            if case.id == "TC_656" {
                error(&response, "BUSINESS_RULE_BLOCKED", None)?;
                message_contains(&response, "重复")?;
            } else {
                error(&response, "INVALID_REQUEST", Some("rows"))?;
            }
            empty(&admin.get(&format!("{BATCHES}?batch_no={BATCH_NUMBER}"))?)?;
            empty(&admin.get(&format!("{JOBS}?job_no={BATCH_NUMBER}"))?)
        },
        "TC_2400" => verify_baseline_dates(case, &admin, source_id),
        "TC_652" | "TC_657" | "TC_659" | "TC_660" | "TC_2408" | "TC_2409" | "TC_2417" | "TC_2418"
        | "TC_2419" => verify_existing(case, &admin, &fixture, &vars),
        _ => Err(format!("unmapped legacy import scenario {}", case.id).into()),
    }
}

fn verify_materials(case: &Case, admin: &Admin<'_>, source: &str, vars: &[(&str, &str)]) -> Result<()> {
    // Each scenario owns its upload subject because the production quota spans router slots.
    let uploader = admin.with_permissions(&["file_asset:create", "file_asset:detail"])?;
    let mut ids = Vec::with_capacity(MATERIALS.len());
    for (_, _, name) in MATERIALS {
        ids.push(upload_material(&uploader, name)?);
    }
    if ids.iter().collect::<BTreeSet<_>>().len() != MATERIALS.len() {
        return Err("CSV_BLOCKED upload fixture returned duplicate asset IDs".into());
    }

    let mut vars = vars.to_vec();
    vars.extend(MATERIALS.iter().zip(&ids).map(|(&(variable, _, _), id)| (variable, id.as_str())));
    let response = admin.case(case, &vars, &[])?;
    let created = &response["data"];
    let saved = admin.get(&format!("{BATCHES}/{}", text(created, "id")?))?;
    verify_batch(&saved, source)?;
    verify_single_row(admin, &saved)?;
    verify_single_job(admin, &saved)?;
    let batches = admin.get(&format!("{BATCHES}?batch_no={BATCH_NUMBER}"))?;
    expect_field(one(&batches, 20)?, "id", &saved["id"])?;

    let mut mismatches = Vec::new();
    for (stage, data) in [("create", created), ("readback", &saved)] {
        for ((_, field, _), id) in MATERIALS.iter().zip(&ids) {
            if let Err(mismatch) = expect_field(data, field, &json!(id)) {
                mismatches.push(format!("{stage}: {mismatch}"));
            }
        }
    }
    if mismatches.is_empty() { Ok(()) } else { Err(mismatches.join("\n").into()) }
}

pub(super) fn upload_material(admin: &Admin<'_>, name: &str) -> Result<String> {
    const BOUNDARY: &str = "erp-test-import-material-boundary";
    const PDF: &[u8] =
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../e2e/fixtures/sample-contract.pdf"));
    const PATH: &str = "/admin/file-assets/upload";
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/pdf\r\n\r\n"
    ).into_bytes();
    body.extend_from_slice(PDF);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let content_type = format!("multipart/form-data; boundary={BOUNDARY}");
    let authorization = format!("Bearer {}", admin.token);
    let response = admin.session.send(
        "POST",
        PATH,
        &[("authorization", &authorization), ("content-type", &content_type)],
        Some(&body),
    )?;
    response
        .expect_status("POST", PATH, 200)
        .map_err(|error| format!("CSV_BLOCKED could not upload the import material {name}: {error}"))?;
    let response = response.json()?;
    expect_field(&response, "success", &json!(true))?;
    let data = &response["data"];
    expect_field(data, "file_name", &json!(name))?;
    expect_field(data, "security_scan_status", &json!("content_checked"))?;
    let id = text(data, "id")?;
    expect_field(&admin.get(&format!("/admin/file-assets/{id}"))?, "id", &json!(id))?;
    Ok(id.to_owned())
}

pub(super) fn batch(source: &str, batch_number: &str, date: &str) -> Value {
    json!({
        "batch_no": batch_number, "source_system_id": source, "source_object_set": "CUSTOMER",
        "baseline_date": date, "import_rule_version": "it-v1", "rows": [row("1")],
    })
}

fn row(key: &str) -> Value {
    json!({
        "source_object_type": "CUSTOMER", "source_row_key": key,
        "normalized_payload_reference": format!("whitelist:IT-{RUN}:{key}"),
    })
}

fn verify_batch(data: &Value, source: &str) -> Result<()> {
    text(data, "id")?;
    text(data, "background_job_id")?;
    expect_field(data, "batch_no", &json!(BATCH_NUMBER))?;
    expect_field(data, "source_system_id", &json!(source))?;
    expect_field(data, "source_object_set", &json!("CUSTOMER"))?;
    expect_field(data, "baseline_date", &json!(DATE))?;
    expect_field(data, "import_rule_version", &json!("it-v1"))?;
    expect_field(data, "status", &json!("pending_validation"))?;
    expect_field(data, "total_rows", &json!(1))
}

fn verify_single_row(admin: &Admin<'_>, data: &Value) -> Result<()> {
    let id = text(data, "id")?;
    let rows = admin.get(&format!("{BATCHES}/{id}/rows"))?;
    let row = one(&rows, 20)?;
    expect_field(row, "batch_id", &data["id"])?;
    expect_field(row, "source_object_type", &json!("CUSTOMER"))?;
    expect_field(row, "source_row_key", &json!("1"))?;
    expect_field(row, "import_status", &json!("pending_import"))
}

fn verify_single_job(admin: &Admin<'_>, data: &Value) -> Result<()> {
    let job = admin.get(&format!("{JOBS}/{}", text(data, "background_job_id")?))?;
    expect_field(&job, "request_id", &data["batch_no"])?;
    expect_field(&job, "total_count", &data["total_rows"])?;
    let job_no = text(&job, "job_no")?;
    let jobs = admin.get(&format!("{JOBS}?job_no={job_no}"))?;
    expect_field(one(&jobs, 20)?, "id", &job["id"])
}

fn verify_replay(case: &Case, admin: &Admin<'_>, source: &str, vars: &[(&str, &str)]) -> Result<()> {
    let original_payload = batch(source, BATCH_NUMBER, DATE);
    let original = admin.send("POST", BATCHES, &original_payload)?;
    verify_batch(&original, source)?;
    let original_job = admin.get(&format!("{JOBS}/{}", text(&original, "background_job_id")?))?;
    let path = format!("{BATCHES}/{}", text(&original, "id")?);
    let before_rows = admin.get(&format!("{path}/rows"))?;
    let result = admin.case(case, vars, &[]);
    let saved = admin.get(&path)?;
    for field in ["id", "version", "background_job_id", "total_rows"] {
        expect_field(&saved, field, &original[field])?;
    }
    let after_rows = admin.get(&format!("{path}/rows"))?;
    if before_rows != after_rows {
        return Err(format!("replaying import batch changed its row projection: {after_rows}").into());
    }
    let after_job = admin.get(&format!("{JOBS}/{}", text(&saved, "background_job_id")?))?;
    if original_job != after_job {
        return Err(format!("replaying import batch changed its original task: {after_job}").into());
    }
    verify_single_row(admin, &saved)?;
    verify_single_job(admin, &saved)?;
    let replay = admin.send("POST", BATCHES, &original_payload)?;
    expect_field(&replay, "id", &original["id"])?;
    expect_field(&replay, "background_job_id", &original["background_job_id"])?;
    let response = result?;
    if case.expected_status == 409 {
        error(&response, "CONFLICT", None)
    } else {
        expect_field(&response["data"], "id", &original["id"])?;
        expect_field(&response["data"], "background_job_id", &original["background_job_id"])?;
        expect_field(&response["data"], "total_rows", &json!(1))
    }
}

fn verify_baseline_dates(case: &Case, admin: &Admin<'_>, source: &str) -> Result<()> {
    for (name, date) in
        [("DATE-START", "2026-10-01"), ("DATE-END", "2026-10-31"), ("DATE-OUTSIDE", "2026-11-01")]
    {
        admin.send("POST", BATCHES, &batch(source, name, date))?;
    }
    let response = admin.case(case, &[], &[])?;
    expect_field(&response["data"], "total", &json!(2))?;
    let mut dates = page(&response["data"], 1, 10)?
        .iter()
        .map(|row| text(row, "baseline_date"))
        .collect::<Result<Vec<_>>>()?;
    dates.sort_unstable();
    if dates != ["2026-10-01", "2026-10-31"] {
        return Err(format!("unexpected baseline dates: {dates:?}").into());
    }
    Ok(())
}

fn verify_existing(case: &Case, admin: &Admin<'_>, fixture: &Value, vars: &[(&str, &str)]) -> Result<()> {
    let source = text(fixture, "id")?;
    let mut original = batch(source, BATCH_NUMBER, DATE);
    if case.id == "TC_2408" {
        original["rows"] = json!([row("1"), row("2")]);
        admin.send("POST", BATCHES, &batch(source, "IT-ANOTHER-IMPORT-BATCH", DATE))?;
    } else if case.id == "TC_652" {
        admin.send("POST", BATCHES, &batch(source, "IT-OTHER-NUMBER", DATE))?;
    }
    let created = admin.send("POST", BATCHES, &original)?;
    let id = text(&created, "id")?;
    let mut vars = vars.to_vec();
    vars.push(("import_batch_id", id));
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_652" => {
            let item = one(data, 10)?;
            expect_field(item, "id", &created["id"])?;
            expect_field(item, "source_system_id", &fixture["id"])?;
            expect_field(item, "source_system_name", &fixture["name"])?;
            expect_field(item, "status", &json!("pending_validation"))
        },
        "TC_657" => {
            verify_batch(data, source)?;
            expect_field(data, "id", &created["id"])?;
            expect_field(data, "source_system_name", &fixture["name"])?;
            expect_field(data, "success_rows", &json!(0))?;
            expect_field(data, "failed_rows", &json!(0))?;
            expect_field(data, "background_job_id", &created["background_job_id"])
        },
        "TC_659" | "TC_2408" => {
            let size = if case.id == "TC_659" { 10 } else { 20 };
            let row = one(data, size)?;
            expect_field(row, "batch_id", &created["id"])?;
            expect_field(row, "source_row_key", &json!("1"))?;
            expect_field(row, "source_object_type", &json!("CUSTOMER"))?;
            expect_field(row, "import_status", &json!("pending_import"))
        },
        "TC_660" => error(&response, "QUERY_INVALID", None),
        "TC_2409" => error(&response, "INVALID_REQUEST", Some("results")),
        "TC_2417" | "TC_2418" | "TC_2419" => {
            let code = if case.id == "TC_2419" { "CONFLICT" } else { "BUSINESS_RULE_BLOCKED" };
            error(&response, code, None)?;
            let saved = admin.get(&format!("{BATCHES}/{id}"))?;
            expect_field(&saved, "version", &created["version"])?;
            expect_field(&saved, "status", &created["status"])?;
            empty(&admin.get(&format!("/admin/legacy-import-confirmations?batch_id={id}"))?)
        },
        _ => unreachable!(),
    }
}
