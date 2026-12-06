use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::{Admin, changed, customer, documents, empty, error, message_contains, number, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

const SNAPSHOTS: &str = "/admin/bulk-selection-snapshots";
const JOBS: &str = "/admin/background-jobs";
const DOC: &str = "00000000000040008000000000000021";
const OTHER_DOC: &str = "00000000000040008000000000000022";
const RUN: &str = "bulk-integration";
const JOB_NO: &str = "IT-JOB-bulk-integration";
const HASH: &str = "sha256:bulk-integration-fixture";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    let missing = [
        ("missing_snapshot_id", ABSENT_FIXTURE_ID),
        ("missing_background_job_id", ABSENT_FIXTURE_ID),
        ("snapshot_id", ABSENT_FIXTURE_ID),
        ("background_job_id", ABSENT_FIXTURE_ID),
    ];
    match case.id.as_str() {
        "TC_193" => error(&admin.case(case, &[], &[])?, "INVALID_REQUEST", Some("page")),
        "TC_202" | "TC_204" => error(&admin.case(case, &missing, &[])?, "QUERY_INVALID", None),
        "TC_200" | "TC_206" | "TC_1818" | "TC_1836" => {
            error(&admin.case(case, &missing, &[])?, "NOT_FOUND", None)
        },
        "TC_215" | "TC_1815" | "TC_1844" => {
            let response = admin.case(case, &missing, &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            message_contains(&response, if case.id == "TC_215" { "页码" } else { "排序" })
        },
        "TC_1820" => empty(&admin.case(case, &missing, &[])?["data"]),
        "TC_1831" | "TC_1835" => verify_completed_job(case, &admin),
        "TC_198" | "TC_1817" | "TC_1819" => verify_snapshot_checkpoint(case, &admin),
        "TC_211" | "TC_1832" | "TC_1834" => verify_job_checkpoint(case, &admin),
        "TC_212" | "TC_213" | "TC_1833" | "TC_1843" => verify_cancel_all(case, &admin),
        "TC_1816" => reject_confirm_expired(case, &admin),
        "TC_1821" | "TC_1822" | "TC_1823" | "TC_1824" | "TC_1825" | "TC_1842" | "TC_1845" => {
            verify_job_access(case, &admin)
        },
        "TC_1837" | "TC_1838" | "TC_1839" | "TC_1840" | "TC_1841" => verify_snapshot_access(case, &admin),
        _ if case.url.starts_with(SNAPSHOTS) => verify_snapshot(case, &admin),
        _ => verify_job(case, &admin),
    }
}

fn verify_snapshot_checkpoint(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let doc = doc_fixture(admin, DOC)?;
    let mut input = snapshot(DOC, &number(&doc, "version")?.to_string(), "export");
    if case.id == "TC_1819" {
        let other = doc_fixture(admin, OTHER_DOC)?;
        let other_item = &mut input["items"];
        other_item.as_array_mut().ok_or("snapshot items fixture must be an array")?.push(json!({
            "object_type": "sales_order", "object_id": OTHER_DOC,
            "expected_hash": HASH, "expected_version": number(&other, "version")?.to_string()
        }));
    }
    let created = admin.send("POST", SNAPSHOTS, &input)?;
    let id = text(&created, "id")?;
    let owner = text(&created, "created_by")?;
    let path = format!("{SNAPSHOTS}/{id}");
    let snapshots = format!("{SNAPSHOTS}?selection_type=export");
    let (operation, variable, version, status, code) = match case.id.as_str() {
        "TC_198" => ("advance_pending_snapshot", "pending_snapshot_id", 2, "pending", "CONFLICT"),
        "TC_1817" => ("execute_snapshot", "executing_snapshot_id", 3, "executing", "BUSINESS_RULE_BLOCKED"),
        _ => ("execute_snapshot", "snapshot_id", 3, "executing", ""),
    };
    admin.session.change_job_fixture(operation, id, owner)?;
    let before = admin.get(&snapshots)?;
    let initial = one(&before, 20)?;
    expect_field(initial, "id", &created["id"])?;
    expect_field(initial, "version", &json!(version))?;
    expect_field(initial, "status", &json!(status))?;
    let items = format!("{path}/items?page=1&page_size=10");
    if case.id == "TC_1819" {
        admin.session.change_job_fixture("record_mixed_snapshot_items", id, owner)?;
        let complete = admin.get(&items)?;
        let [success, failed] = page(&complete, 1, 10)? else {
            return Err(format!("expected two executed frozen items: {complete}").into());
        };
        let results = [success, failed];
        if !results.iter().any(|record| record["object_id"] == DOC && record["result_status"] == "success")
            || !results
                .iter()
                .any(|record| record["object_id"] == OTHER_DOC && record["result_status"] == "failed")
        {
            return Err(format!(
                "expected distinct success/failure results for the frozen items: {complete}"
            )
            .into());
        }
        let response = admin.case(case, &[(variable, id)], &[])?;
        let item = one(&response["data"], 10)?;
        expect_field(item, "object_id", &json!(OTHER_DOC))?;
        return expect_field(item, "result_status", &json!("failed"));
    }
    let before_items = admin.get(&items)?;
    let response = admin.case(case, &[(variable, id)], &[])?;
    error(&response, code, None)?;
    if admin.get(&snapshots)? != before || admin.get(&items)? != before_items {
        return Err("rejected operation modified the frozen snapshot".into());
    }
    Ok(())
}

fn verify_job_checkpoint(case: &Case, admin: &Admin<'_>) -> Result<()> {
    if case.id == "TC_211" {
        doc_fixture(admin, DOC)?;
        let created = job(admin, JOB_NO, "batch")?;
        let id = text(&created, "id")?;
        admin.session.change_job_fixture("advance_pending_job", id, text(&created, "requested_by")?)?;
        let path = format!("{JOBS}/{id}");
        let before = admin.get(&path)?;
        expect_field(&before, "status", &json!("pending"))?;
        expect_field(&before, "version", &json!(2))?;
        error(&admin.case(case, &[("pending_background_job_id", id)], &[])?, "CONFLICT", None)?;
        return unchanged_job(admin, &path, &before);
    }
    customer::enroll_admin(admin)?;
    let customer = customer::create_profile(admin, false)?;
    let workbook = include_bytes!("fixtures/catalog-price-list.xlsx");
    let transfer = admin.send(
        "POST",
        "/account/data-transfers",
        &json!({
            "request_id": "it-background-transfer-import", "kind": "inquiry_creation_preview", "input": {
                "file_name": "fixture-inquiry.xlsx", "content_base64": STANDARD.encode(workbook),
                "customer_id": customer["customer_id"]
            }
        }),
    )?;
    let id = text(&transfer, "id")?;
    expect_field(&transfer, "job_type", &json!("import"))?;
    expect_field(&transfer, "domain_job_type", &json!("DATA_TRANSFER"))?;
    admin.session.change_job_fixture("claim_import", id, text(&transfer, "requested_by")?)?;
    let path = format!("{JOBS}/{id}");
    let before = admin.get(&path)?;
    expect_field(&before, "status", &json!("running"))?;
    expect_field(&before, "version", &json!(2))?;
    if case.id == "TC_1832" {
        error(&admin.case(case, &[("running_transfer_job_id", id)], &[])?, "BUSINESS_RULE_BLOCKED", None)?;
    } else {
        doc_fixture(admin, DOC)?;
        let pending = job(admin, JOB_NO, "import")?;
        let companion = format!("{JOBS}/{}", text(&pending, "id")?);
        expect_field(&pending, "status", &json!("pending"))?;
        let response = admin.case(case, &[], &[])?;
        expect_field(&response["data"], "cancelled_count", &json!(1))?;
        expect_field(&response["data"], "skipped_count", &json!(1))?;
        expect_field(&response["data"], "failed_count", &json!(0))?;
        let after = admin.get(&companion)?;
        expect_field(&after, "status", &json!("cancelled"))?;
        changed(&pending, &after)?;
    }
    unchanged_job(admin, &path, &before)
}

fn unchanged_job(admin: &Admin<'_>, path: &str, before: &Value) -> Result<()> {
    let current = admin.get(path)?;
    for field in ["version", "status", "processed_count", "success_count", "skipped_count", "failed_count"] {
        expect_field(&current, field, &before[field])?;
    }
    Ok(())
}

fn verify_completed_job(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let mut rows = vec![json!({"row_number": 2, "name": "后台终态测试品牌"})];
    if case.id == "TC_1835" {
        rows.push(json!({"row_number": 3, "name": ""}));
    }
    let pending = admin.send(
        "POST",
        "/admin/product-brands/import/jobs",
        &json!({
            "request_id": "00000000-0000-4000-8000-000000000183",
            "file_name": "bulk-test.xlsx", "rows": rows
        }),
    )?;
    if admin.session.tick_brand_import()? != 1 {
        return Err("production brand worker did not process the fixture".into());
    }

    let id = text(&pending, "id")?;
    let path = format!("{JOBS}/{id}");
    let completed = admin.get(&path)?;
    expect_field(&completed, "processed_count", &json!(rows.len()))?;
    expect_field(&completed, "success_count", &json!(1))?;
    expect_field(&completed, "failed_count", &json!(rows.len() - 1))?;
    if case.id == "TC_1831" {
        expect_field(&completed, "version", &json!(3))?;
        expect_field(&completed, "status", &json!("succeeded"))?;
        let response = admin.case(case, &[("completed_background_job_id", id)], &[])?;
        error(&response, "BUSINESS_RULE_BLOCKED", None)?;
        let saved = admin.get(&path)?;
        for field in [
            "version",
            "status",
            "total_count",
            "processed_count",
            "success_count",
            "failed_count",
            "skipped_count",
        ] {
            expect_field(&saved, field, &completed[field])?;
        }
        return Ok(());
    }

    let before = admin.get(&format!("{path}/items?page=1&page_size=10"))?;
    expect_field(&before, "total", &json!(2))?;
    let items = page(&before, 1, 10)?;
    if !items.iter().any(|item| item["status"] == "failed") {
        return Err(format!("fixture has no failed task item: {before}").into());
    }
    let response = admin.case(case, &[("background_job_id", id)], &[])?;
    let item = one(&response["data"], 10)?;
    expect_field(item, "status", &json!("success"))?;
    expect_field(item, "source_row_no", &json!(2))?;
    let expected =
        items.iter().find(|item| item["status"] == "success").ok_or("fixture has no successful task item")?;
    expect_field(item, "id", &expected["id"])
}

fn doc_fixture(admin: &Admin<'_>, id: &str) -> Result<Value> {
    documents::register(admin, id, "sales_order", &format!("IT-BULK-{id}"))
}

fn snapshot(document_id: &str, version: &str, kind: &str) -> Value {
    json!({"selection_type": kind, "data_cutoff_at": 1_700_000_000u64, "expires_at": 4_102_444_800u64,
        "items": [{"object_type": "sales_order", "object_id": document_id, "expected_version": version, "expected_hash": HASH}]
    })
}

fn verify_snapshot(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let document = doc_fixture(admin, DOC)?;
    let version = number(&document, "version")?.to_string();
    let mut vars = vec![
        ("document_id", DOC),
        ("missing_document_id", ABSENT_FIXTURE_ID),
        ("document_version", version.as_str()),
        ("document_hash", HASH),
    ];
    let initial = if matches!(case.id.as_str(), "TC_192" | "TC_197" | "TC_199" | "TC_201") {
        let result = admin.send("POST", SNAPSHOTS, &snapshot(DOC, &version, "export"))?;
        if case.id == "TC_192" {
            admin.send("POST", SNAPSHOTS, &snapshot(DOC, &version, "mapping"))?;
            let other = admin.send("POST", SNAPSHOTS, &snapshot(DOC, &version, "export"))?;
            admin.send(
                "POST",
                &format!("{SNAPSHOTS}/{}/confirm", text(&other, "id")?),
                &json!({"version": other["version"]}),
            )?;
        }
        if case.id == "TC_199" {
            admin.send(
                "POST",
                &format!("{SNAPSHOTS}/{}/confirm", text(&result, "id")?),
                &json!({"version": result["version"]}),
            )?
        } else {
            result
        }
    } else {
        Value::Null
    };
    let id = initial["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID);
    vars.extend([("snapshot_id", id), ("pending_snapshot_id", id), ("confirmed_snapshot_id", id)]);
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_192" => {
            let row = one(data, 10)?;
            expect_field(row, "selection_type", &json!("export"))?;
            expect_field(row, "status", &json!("pending"))?;
            expect_field(row, "id", &initial["id"])
        },
        "TC_194" => {
            text(data, "id")?;
            expect_field(data, "status", &json!("pending"))?;
            expect_field(data, "item_count", &json!(1))?;
            expect_field(data, "version", &json!(1))?;
            expect_field(data, "created_by", &admin.get("/account/profile")?["userid"])?;
            let items = admin.get(&format!("{SNAPSHOTS}/{}/items?page=1&page_size=10", text(data, "id")?))?;
            frozen_item(&items, &version)
        },
        "TC_197" | "TC_199" => {
            let status = if case.id == "TC_197" { "confirmed" } else { "expired" };
            expect_field(data, "status", &json!(status))?;
            expect_field(data, "id", &initial["id"])?;
            changed(&initial, data)?;
            let saved = admin.get(&format!("{SNAPSHOTS}?status={status}"))?;
            expect_field(one(&saved, 20)?, "id", &data["id"])?;
            let items = admin.get(&format!("{SNAPSHOTS}/{id}/items?page=1&page_size=10"))?;
            frozen_item(&items, &version)
        },
        "TC_201" => frozen_item(data, &version),
        "TC_195" | "TC_196" | "TC_1812" | "TC_1813" | "TC_1814" => {
            let (code, field) = match case.id.as_str() {
                "TC_195" => ("INVALID_REQUEST", Some("items")),
                "TC_196" => ("NOT_FOUND", None),
                "TC_1812" => ("BUSINESS_RULE_BLOCKED", None),
                "TC_1813" => ("CONFLICT", None),
                _ => ("INVALID_REQUEST", None),
            };
            error(&response, code, field)?;
            empty(&admin.get(SNAPSHOTS)?)
        },
        _ => Err(format!("unmapped bulk snapshot scenario {}", case.id).into()),
    }
}

fn frozen_item(items: &Value, version: &str) -> Result<()> {
    let item = one(items, 10)?;
    text(item, "id")?;
    expect_field(item, "object_id", &json!(DOC))?;
    expect_field(item, "object_type", &json!("sales_order"))?;
    expect_field(item, "expected_version", &json!(version))?;
    expect_field(item, "expected_hash", &json!(HASH))
}

fn job(admin: &Admin<'_>, no: &str, kind: &str) -> Result<Value> {
    let request_id = if no == JOB_NO { format!("IT-REQ-{RUN}") } else { format!("IT-REQ-{no}") };
    admin.send(
        "POST",
        JOBS,
        &json!({"job_no": no, "job_type": kind, "request_id": request_id, "total_count": 1,
        "items": [{"object_type": "sales_order", "object_id": DOC}]}),
    )
}

fn verify_job(case: &Case, admin: &Admin<'_>) -> Result<()> {
    doc_fixture(admin, DOC)?;
    if case.id == "TC_1826" {
        doc_fixture(admin, OTHER_DOC)?;
    }
    let original = if matches!(
        case.id.as_str(),
        "TC_203" | "TC_205" | "TC_208" | "TC_210" | "TC_214" | "TC_1826" | "TC_1827"
    ) {
        job(admin, JOB_NO, "batch")?
    } else {
        Value::Null
    };
    let id = original["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID);
    let vars = [
        ("run_id", RUN),
        ("document_id", DOC),
        ("another_document_id", OTHER_DOC),
        ("background_job_id", id),
        ("pending_background_job_id", id),
    ];
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_203" => {
            let row = one(data, 10)?;
            expect_field(row, "id", &original["id"])?;
            expect_field(row, "job_type", &json!("batch"))?;
            expect_field(row, "status", &json!("pending"))
        },
        "TC_205" | "TC_207" | "TC_208" | "TC_1830" => {
            let id = text(data, "id")?;
            expect_field(data, "status", &json!("pending"))?;
            expect_field(data, "total_count", &json!(1))?;
            for field in ["processed_count", "success_count", "skipped_count", "failed_count"] {
                expect_field(data, field, &json!(0))?;
            }
            number(data, "version")?;
            if case.id == "TC_1830" {
                expect_field(data, "domain_job_type", &json!("IT_TEMP"))?;
                expect_field(data, "domain_job_id", &Value::Null)?;
            }
            if case.id == "TC_208" {
                expect_field(data, "id", &original["id"])?;
            }
            let saved = admin.get(&format!("{JOBS}?job_no={JOB_NO}"))?;
            expect_field(one(&saved, 20)?, "id", &json!(id))?;
            job_item(&admin.get(&format!("{JOBS}/{id}/items?page=1&page_size=10"))?)
        },
        "TC_209" | "TC_1828" | "TC_1829" => {
            let (code, field) = if case.id == "TC_209" {
                ("INVALID_REQUEST", Some("total_count"))
            } else {
                ("BUSINESS_RULE_BLOCKED", None)
            };
            error(&response, code, field)?;
            empty(&admin.get(JOBS)?)
        },
        "TC_210" => {
            expect_field(data, "status", &json!("cancelled"))?;
            changed(&original, data)?;
            expect_field(&admin.get(&format!("{JOBS}/{id}"))?, "status", &data["status"])?;
            job_item(&admin.get(&format!("{JOBS}/{id}/items?page=1&page_size=10"))?)
        },
        "TC_214" => job_item(data),
        "TC_1826" | "TC_1827" => {
            error(&response, "CONFLICT", None)?;
            let saved = admin.get(&format!("{JOBS}?job_no={JOB_NO}"))?;
            expect_field(one(&saved, 20)?, "id", &original["id"])?;
            job_item(&admin.get(&format!("{JOBS}/{id}/items?page=1&page_size=10"))?)
        },
        _ => Err(format!("unmapped background job scenario {}", case.id).into()),
    }
}

fn job_item(data: &Value) -> Result<()> {
    let item = one(data, 10)?;
    expect_field(item, "object_type", &json!("sales_order"))?;
    expect_field(item, "object_id", &json!(DOC))?;
    expect_field(item, "status", &Value::Null)
}

fn verify_cancel_all(case: &Case, admin: &Admin<'_>) -> Result<()> {
    doc_fixture(admin, DOC)?;
    let existing = job(admin, JOB_NO, "batch")?;
    let id = text(&existing, "id")?;
    if matches!(case.id.as_str(), "TC_212" | "TC_213") {
        let other_kind = job(admin, "IT-OTHER-JOB", "sync")?;
        let other = text(&other_kind, "id")?;
        let response = admin.case(case, &[], &[])?;
        let latest = admin.get(&format!("{JOBS}/{id}"))?;
        let unaffected = admin.get(&format!("{JOBS}/{other}"))?;
        expect_field(&unaffected, "status", &other_kind["status"])?;
        expect_field(&unaffected, "version", &other_kind["version"])?;
        if case.id == "TC_213" {
            error(&response, "REQUEST_FIELD_INVALID", Some("job_type"))?;
            expect_field(&latest, "status", &existing["status"])?;
            return expect_field(&latest, "version", &existing["version"]);
        }
        expect_field(&latest, "status", &json!("cancelled"))?;
        changed(&existing, &latest)?;
        let data = &response["data"];
        expect_field(data, "cancelled_count", &json!(1))?;
        expect_field(data, "skipped_count", &json!(0))?;
        expect_field(data, "failed_count", &json!(0))?;
        return expect_field(data, "failures", &json!([]));
    } else if case.id == "TC_1833" {
        let limited = admin.with_permissions(&["background_job:cancel_all"])?;
        error(&limited.case(case, &[], &[])?, "PERMISSION_DENIED", None)?;
    } else {
        let response = admin.case(case, &[], &[])?;
        let data = &response["data"];
        for field in ["cancelled_count", "skipped_count", "failed_count"] {
            expect_field(data, field, &json!(0))?;
        }
        expect_field(data, "failures", &json!([]))?;
    }
    expect_field(&admin.get(&format!("{JOBS}/{id}"))?, "status", &existing["status"])
}

fn reject_confirm_expired(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let document = doc_fixture(admin, DOC)?;
    let version = number(&document, "version")?.to_string();
    let created = admin.send("POST", SNAPSHOTS, &snapshot(DOC, &version, "export"))?;
    let id = text(&created, "id")?;
    let expired =
        admin.send("POST", &format!("{SNAPSHOTS}/{id}/expire"), &json!({"version": created["version"]}))?;
    expect_field(&expired, "status", &json!("expired"))?;
    expect_field(&expired, "version", &json!(2))?;
    let response = admin.case(case, &[("expired_snapshot_id", id)], &[])?;
    error(&response, "BUSINESS_RULE_BLOCKED", None)?;
    let list = admin.get(&format!("{SNAPSHOTS}?status=expired"))?;
    let saved = one(&list, 20)?;
    for field in ["id", "status", "version"] {
        expect_field(saved, field, &expired[field])?;
    }
    Ok(())
}

fn verify_job_access(case: &Case, admin: &Admin<'_>) -> Result<()> {
    doc_fixture(admin, DOC)?;
    let permissions: &[&str] = match case.id.as_str() {
        "TC_1821" => &["background_job:create", "background_job:list"],
        "TC_1822" | "TC_1845" => &["background_job:create"],
        "TC_1823" => &["background_job:detail"],
        "TC_1824" => &["background_job_item:list"],
        "TC_1825" => &["background_job:cancel"],
        _ => &["background_job:list"],
    };
    let viewer = admin.with_permissions(permissions)?;
    let mine = if matches!(case.id.as_str(), "TC_1821" | "TC_1822" | "TC_1845") {
        job(&viewer, "IT-SECOND-ACTOR-JOB", "batch")?
    } else {
        Value::Null
    };
    let other = if case.id == "TC_1842" { Value::Null } else { job(admin, JOB_NO, "batch")? };
    let vars = [
        ("run_id", RUN),
        ("document_id", DOC),
        ("other_background_job_id", other["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID)),
        ("other_background_job_creator_id", mine["requested_by"].as_str().unwrap_or(ABSENT_FIXTURE_ID)),
    ];
    let actor = if case.id == "TC_1822" { admin } else { &viewer };
    let response = actor.case(case, &vars, &[])?;
    if case.expected_status == 200 {
        let row = one(&response["data"], 10)?;
        expect_field(row, "id", &mine["id"])?;
        return expect_field(row, "requested_by", &mine["requested_by"]);
    }
    error(&response, "PERMISSION_DENIED", None)?;
    expect_field(&response, "data", &Value::Null)?;
    match case.id.as_str() {
        "TC_1825" => {
            let id = text(&other, "id")?;
            let saved = admin.get(&format!("{JOBS}/{id}"))?;
            expect_field(&saved, "status", &other["status"])?;
            expect_field(&saved, "version", &other["version"])?;
            job_item(&admin.get(&format!("{JOBS}/{id}/items?page=1&page_size=10"))?)
        },
        "TC_1842" => empty(&admin.get(JOBS)?),
        _ => Ok(()),
    }
}

fn verify_snapshot_access(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let document = doc_fixture(admin, DOC)?;
    let version = number(&document, "version")?.to_string();
    let permissions: &[&str] =
        if case.id == "TC_1837" { &["background_job:list"] } else { &["bulk_selection_snapshot:list"] };
    let viewer = admin.with_permissions(permissions)?;
    let initial = if case.id == "TC_1838" {
        Value::Null
    } else {
        admin.send("POST", SNAPSHOTS, &snapshot(DOC, &version, "export"))?
    };
    let id = initial["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID);
    let vars = [
        ("document_id", DOC),
        ("document_version", version.as_str()),
        ("document_hash", HASH),
        ("snapshot_id", id),
        ("pending_snapshot_id", id),
    ];
    let response = viewer.case(case, &vars, &[])?;
    error(&response, "PERMISSION_DENIED", None)?;
    expect_field(&response, "data", &Value::Null)?;
    let list = admin.get(SNAPSHOTS)?;
    if case.id == "TC_1838" {
        return empty(&list);
    }
    let saved = one(&list, 20)?;
    for field in ["id", "status", "version"] {
        expect_field(saved, field, &initial[field])?;
    }
    Ok(())
}
