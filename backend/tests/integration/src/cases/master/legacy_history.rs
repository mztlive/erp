use serde_json::{Value, json};

use super::legacy::{BATCHES, JOBS, batch, upload_material};
use super::legacy_more::{Batch, CONFIRMATIONS, completion, confirm, install_role};
use super::{Admin, customer, empty, error, number, one, page, source, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

const RUN: &str = "legacy-history-integration";
const BATCH_NO: &str = "IT-IMP-legacy-history-integration";
const DATE: &str = "2026-10-01";
const CANCELLATION: &str = "IT-CANCEL-legacy-history-integration";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    let source = source::create_source(&admin, "IT-HISTORIC-IMPORT-SOURCE")?;
    let source_id = text(&source, "id")?;
    if case.id == "TC_2403" {
        return deleted_artifact(case, &admin, source_id);
    }
    let cancellation = matches!(case.id.as_str(), "TC_672" | "TC_2434" | "TC_2435");
    let two_rows = cancellation || case.id == "TC_2415";
    let mut payload = batch(source_id, BATCH_NO, DATE);
    if two_rows {
        let mut second = payload["rows"][0].clone();
        second["source_row_key"] = json!("2");
        second["normalized_payload_reference"] = json!("whitelist:IT-legacy-history-integration:2");
        payload["rows"].as_array_mut().ok_or("batch fixture omitted its row array")?.push(second);
    }
    let created = admin.send("POST", BATCHES, &payload)?;
    let batch = Batch::new(&created)?;
    install_role(&admin)?;
    let made = confirm(&admin, &batch, 1, 1)?;
    let version = number(&batch.detail(&admin)?, "version")?.to_string();
    admin.send("POST", &format!("{CONFIRMATIONS}/complete"), &completion(&batch, &made, &version)?)?;
    expect_field(&batch.detail(&admin)?, "status", &json!("ready_to_apply"))?;
    let pending_job = case.id == "TC_2414";
    let stage = if pending_job { "begin_legacy_import_with_pending_job" } else { "begin_legacy_import" };
    session.change_master_history_fixture(stage, batch.id)?;
    expect_field(&batch.detail(&admin)?, "status", &json!("importing"))?;
    expect_field(&batch.job(&admin)?, "status", &json!(if pending_job { "pending" } else { "running" }))?;
    customer::enroll_admin(&admin)?;
    let customer = customer::create_profile(&admin, false)?;
    let party = text(&customer, "party_id")?;
    let mapping = admin.send("POST", "/admin/external-identity-maps", &json!({
        "source_system_id": source_id, "object_type": "customer", "external_id": "IT-HISTORIC-IMPORT-CUSTOMER",
        "internal_object_type": "party", "internal_object_id": party,
        "relation_role": "PRIMARY", "valid_from": 1_700_000_000u64
    }))?;
    let mapping = text(&mapping, "id")?;
    let applied = batch.rows(&admin)?;
    let rows = page(&applied, 1, 20)?;
    let first = row_by_key(rows, "1")?;
    let row = text(first, "id")?;
    expect_field(first, "import_status", &json!("pending_import"))?;
    if cancellation {
        return verify_cancel(case, &admin, &batch, row, mapping, party);
    }
    verify_apply(case, &admin, &batch, source_id, row, mapping, party)
}

fn deleted_artifact(case: &Case, admin: &Admin<'_>, source: &str) -> Result<()> {
    let uploader = admin.with_permissions(&["file_asset:create", "file_asset:detail"])?;
    let file = upload_material(&uploader, "legacy-deleted-whitelist.pdf")?;
    let path = format!("/admin/file-assets/{file}");
    expect_field(&uploader.get(&path)?, "id", &json!(file))?;
    admin.session.change_master_history_fixture("soft_delete_file_asset", &file)?;
    error(&uploader.request("GET", &path, None, 404)?, "NOT_FOUND", None)?;
    let response = admin.case(
        case,
        &[("run_id", RUN), ("source_system_id", source), ("deleted_file_asset_id", &file)],
        &[],
    )?;
    error(&response, "NOT_FOUND", None)?;
    empty(&admin.get(&format!("{BATCHES}?batch_no={BATCH_NO}"))?)?;
    empty(&admin.get(&format!("{JOBS}?job_no={BATCH_NO}"))?)
}

fn row_by_key<'a>(items: &'a [Value], key: &str) -> Result<&'a Value> {
    items
        .iter()
        .find(|row| row["source_row_key"] == key)
        .ok_or_else(|| format!("import fixture row {key} missing from {items:?}").into())
}

fn apply_row(admin: &Admin<'_>, batch: &Batch<'_>, row: &str, mapping: &str, party: &str) -> Result<Value> {
    admin.send("POST", &format!("{BATCHES}/{}/apply", batch.id), &json!({"results": [{
        "row_id": row, "outcome": "imported", "external_identity_map_id": mapping, "target_document_id": party
    }]}))
}

fn verify_apply(
    case: &Case,
    admin: &Admin<'_>,
    subject: &Batch<'_>,
    source: &str,
    row: &str,
    mapping: &str,
    party: &str,
) -> Result<()> {
    let other = if case.id == "TC_2413" {
        let saved = admin.send("POST", BATCHES, &batch(source, "IT-HISTORIC-OTHER-BATCH", DATE))?;
        let other = Batch::new(&saved)?;
        Some((other.id.to_owned(), other.rows(admin)?))
    } else {
        None
    };
    let other_row = match &other {
        Some((_, rows)) => text(one(rows, 20)?, "id")?,
        None => ABSENT_FIXTURE_ID,
    };
    let vars = [
        ("import_batch_id", subject.id),
        ("import_row_id", row),
        ("external_identity_map_id", mapping),
        ("customer_party_id", party),
        ("missing_customer_party_id", ABSENT_FIXTURE_ID),
        ("other_batch_row_id", other_row),
    ];
    if case.id == "TC_662" {
        apply_row(admin, subject, row, mapping, party)?;
        expect_field(&subject.detail(admin)?, "status", &json!("completed"))?;
        expect_field(&subject.job(admin)?, "status", &json!("succeeded"))?;
    }
    let before = subject.snapshot(admin)?;
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_662" => {
            for field in ["id", "status", "success_rows", "failed_rows", "version"] {
                expect_field(data, field, &before.0[field])?;
            }
            subject.unchanged(admin, before)
        },
        "TC_2413" | "TC_2414" => {
            let code = if case.id == "TC_2413" { "INVALID_REQUEST" } else { "BUSINESS_RULE_BLOCKED" };
            error(&response, code, None)?;
            if let Some((id, expected)) = other {
                let after = admin.get(&format!("{BATCHES}/{id}/rows"))?;
                if after != expected {
                    return Err("rejected application modified the foreign batch's rows".into());
                }
            }
            subject.unchanged(admin, before)
        },
        "TC_661" | "TC_2415" | "TC_2416" => {
            let (success, failed) = if case.id == "TC_2416" { (0, 1) } else { (1, 0) };
            expect_field(data, "success_rows", &json!(success))?;
            expect_field(data, "failed_rows", &json!(failed))?;
            let after = subject.detail(admin)?;
            expect_field(&after, "version", &data["version"])?;
            expect_field(&after, "success_rows", &data["success_rows"])?;
            expect_field(&after, "failed_rows", &data["failed_rows"])?;
            let rows = subject.rows(admin)?;
            let rows = page(&rows, 1, 20)?;
            let written = row_by_key(rows, "1")?;
            expect_field(written, "id", &json!(row))?;
            if failed == 1 {
                expect_field(written, "import_status", &json!("failed"))?;
                expect_field(written, "error_code", &json!("CUSTOMER_NOT_FOUND"))?;
            } else {
                expect_field(written, "import_status", &json!("imported"))?;
                expect_field(written, "target_document_id", &json!(party))?;
                expect_field(written, "external_identity_map_id", &json!(mapping))?;
            }
            if case.id == "TC_2415" {
                expect_field(&after, "status", &json!("importing"))?;
                let untouched = row_by_key(rows, "2")?;
                expect_field(untouched, "import_status", &json!("pending_import"))?;
                let old_rows = page(&before.1, 1, 20)?;
                expect_field(untouched, "version", &row_by_key(old_rows, "2")?["version"])?;
            }
            let job = subject.job(admin)?;
            expect_field(&job, "processed_count", &json!(1))?;
            expect_field(&job, "success_count", &json!(success))?;
            expect_field(&job, "failed_count", &json!(failed))
        },
        _ => Err(format!("unmapped historical import application {}", case.id).into()),
    }
}

fn verify_cancel(
    case: &Case,
    admin: &Admin<'_>,
    batch: &Batch<'_>,
    row: &str,
    mapping: &str,
    party: &str,
) -> Result<()> {
    apply_row(admin, batch, row, mapping, party)?;
    let state = batch.snapshot(admin)?;
    expect_field(&state.0, "status", &json!("importing"))?;
    expect_field(&state.2, "processed_count", &json!(1))?;
    expect_field(&state.2, "status", &json!("running"))?;
    let version = number(&state.0, "version")?.to_string();
    let vars = [("run_id", RUN), ("import_batch_id", batch.id), ("import_batch_version", version.as_str())];
    let original = if case.id == "TC_2435" {
        admin.send(
            "POST",
            &format!("{BATCHES}/{}/commands", batch.id),
            &json!({
                "batch_id": batch.id, "expected_batch_version": version, "action": "CANCEL_PENDING",
                "request_id": CANCELLATION, "reason_code": "USER_REQUEST", "comment": "测试取消未应用行"
            }),
        )?
    } else {
        admin.case(case, &vars, &[])?["data"].clone()
    };
    expect_field(&original, "result_status", &json!("CANCELLED"))?;
    expect_field(&original, "next_step", &json!("REVIEW_RESULT"))?;
    expect_field(&original, "affected_items", &json!(1))?;
    let receipt = text(&original, "audit_receipt")?;
    let before = batch.snapshot(admin)?;
    expect_field(&before.0, "status", &json!("partial_failed"))?;
    expect_field(&before.0, "success_rows", &state.0["success_rows"])?;
    expect_field(&before.2, "status", &json!("cancelled"))?;
    expect_field(&before.2, "processed_count", &state.2["processed_count"])?;
    let before_rows = page(&before.1, 1, 20)?;
    let prior_rows = page(&state.1, 1, 20)?;
    if row_by_key(before_rows, "1")? != row_by_key(prior_rows, "1")? {
        return Err("cancellation changed the previously imported row".into());
    }
    match case.id.as_str() {
        "TC_672" => Ok(()),
        "TC_2434" => {
            let replay = admin.case(case, &vars, &[])?;
            expect_field(&replay["data"], "audit_receipt", &json!(receipt))?;
            if replay["data"] != original {
                return Err(format!("replayed cancellation receipt changed: {replay}").into());
            }
            batch.unchanged(admin, before)
        },
        "TC_2435" => {
            error(&admin.case(case, &vars, &[])?, "CONFLICT", None)?;
            batch.unchanged(admin, before)
        },
        _ => unreachable!(),
    }
}
