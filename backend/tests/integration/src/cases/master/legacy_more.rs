use serde_json::{Value, json};

use super::legacy::{BATCHES, JOBS, batch};
use super::{Admin, empty, error, message_contains, number, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

pub(super) const CONFIRMATIONS: &str = "/admin/legacy-import-confirmations";
const ROLE: &str = "role-sales";
const RUN: &str = "legacy-workflow-integration";
const BATCH_NO: &str = "IT-IMP-legacy-workflow-integration";
const DATE: &str = "2026-10-01";
const CONFIRM_KEY: &str = "IT-CONFIRM-legacy-workflow-integration";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    let id = case.id.trim_start_matches("TC_").parse::<u16>()?;
    if id == 2406 {
        let original = admin.send("POST", BATCHES, &batch(ABSENT_FIXTURE_ID, BATCH_NO, DATE))?;
        let data = admin.case(case, &[("import_batch_id", text(&original, "id")?)], &[])?;
        expect_field(&data["data"], "id", &original["id"])?;
        expect_field(&data["data"], "source_system_id", &json!(ABSENT_FIXTURE_ID))?;
        return expect_field(&data["data"], "source_system_name", &Value::Null);
    }
    let source = super::source::create_source(&admin, "IT-IMPORT-WORKFLOW-SOURCE")?;
    let source_id = text(&source, "id")?;
    if id == 2439 {
        let reader = admin.with_permissions(&["legacy_import_batch:list"])?;
        let response = reader.case(case, &[("run_id", RUN), ("source_system_id", source_id)], &[])?;
        denied(&response)?;
        empty(&admin.get(&format!("{BATCHES}?batch_no={BATCH_NO}"))?)?;
        return empty(&admin.get(&format!("{JOBS}?job_no={BATCH_NO}"))?);
    }
    let original = admin.send("POST", BATCHES, &batch(source_id, BATCH_NO, DATE))?;
    let batch = Batch::new(&original)?;
    match id {
        663 | 2410..=2412 | 2440 => verify_apply(case, &admin, &batch, source_id, id),
        673..=675 | 2431..=2433 | 2441 => verify_command(case, &admin, &batch, source_id, id),
        2436..=2438 | 2442 | 2443 => verify_read_access(case, &admin, &batch, id),
        _ => verify_confirmation(case, &admin, &batch, source_id, id),
    }
}

pub(super) struct Batch<'a> {
    pub(super) id: &'a str,
    job: &'a str,
}

impl<'a> Batch<'a> {
    pub(super) fn new(data: &'a Value) -> Result<Self> {
        Ok(Self { id: text(data, "id")?, job: text(data, "background_job_id")? })
    }

    pub(super) fn detail(&self, admin: &Admin<'_>) -> Result<Value> {
        admin.get(&format!("{BATCHES}/{}", self.id))
    }
    pub(super) fn rows(&self, admin: &Admin<'_>) -> Result<Value> {
        admin.get(&format!("{BATCHES}/{}/rows", self.id))
    }
    pub(super) fn job(&self, admin: &Admin<'_>) -> Result<Value> {
        admin.get(&format!("{JOBS}/{}", self.job))
    }
    pub(super) fn confirmations(&self, admin: &Admin<'_>) -> Result<Value> {
        admin.get(&format!("{CONFIRMATIONS}?batch_id={}", self.id))
    }

    pub(super) fn snapshot(&self, admin: &Admin<'_>) -> Result<(Value, Value, Value, Value)> {
        Ok((self.detail(admin)?, self.rows(admin)?, self.job(admin)?, self.confirmations(admin)?))
    }

    pub(super) fn unchanged(&self, admin: &Admin<'_>, before: (Value, Value, Value, Value)) -> Result<()> {
        if self.snapshot(admin)? == before {
            Ok(())
        } else {
            Err("rejected legacy import operation changed its batch, job, rows or confirmations".into())
        }
    }
}

fn denied(body: &Value) -> Result<()> {
    error(body, "PERMISSION_DENIED", None)?;
    expect_field(body, "data", &Value::Null)
}

fn verify_read_access(case: &Case, admin: &Admin<'_>, batch: &Batch<'_>, id: u16) -> Result<()> {
    let permission = match id {
        2436 => "legacy_import_batch:detail",
        _ => "legacy_import_batch:list",
    };
    let reader = admin.with_permissions(&[permission])?;
    let before = batch.snapshot(admin)?;
    let response = reader.case(case, &[("import_batch_id", batch.id)], &[])?;
    denied(&response)?;
    batch.unchanged(admin, before)
}

pub(super) fn install_role(admin: &Admin<'_>) -> Result<()> {
    let templates = admin.get("/admin/role-templates")?;
    let created = admin.send(
        "POST",
        "/admin/role-templates/generate",
        &json!({
            "template_ids": [ROLE], "expected_policy_version": templates["policy_version"],
        }),
    )?;
    let [role] = created.as_array().ok_or("expected generated role array")?.as_slice() else {
        return Err("expected one generated sales role".into());
    };
    expect_field(role, "id", &json!(ROLE))?;
    expect_field(role, "state", &json!("existing"))
}

pub(super) fn confirm(admin: &Admin<'_>, batch: &Batch<'_>, trial: u64, version: u64) -> Result<Value> {
    admin.send(
        "POST",
        CONFIRMATIONS,
        &json!({
            "batch_id": batch.id, "confirmation_scope": "SALES", "batch_version": version,
            "trial_version": trial, "import_rule_version": "it-v1",
        }),
    )
}

pub(super) fn completion(batch: &Batch<'_>, made: &Value, batch_version: &str) -> Result<Value> {
    let work = &made["work_item"];
    Ok(json!({
        "work_item_id": text(made, "work_item_id")?, "expected_task_version": text(work, "task_version")?,
        "expected_subject_version": text(work, "subject_version")?, "idempotency_key": CONFIRM_KEY,
        "decision": {"batch_id": batch.id, "expected_batch_version": batch_version, "expected_trial_version": "1",
            "confirmation_scope": "SALES", "action": "CONFIRM_SCOPE"}
    }))
}

fn verify_apply(case: &Case, admin: &Admin<'_>, batch: &Batch<'_>, source_id: &str, id: u16) -> Result<()> {
    if id == 663 {
        install_role(admin)?;
        let made = confirm(admin, batch, 1, 1)?;
        let version = number(&batch.detail(admin)?, "version")?.to_string();
        admin.send("POST", &format!("{CONFIRMATIONS}/complete"), &completion(batch, &made, &version)?)?;
        expect_field(&batch.detail(admin)?, "status", &json!("ready_to_apply"))?;
    }
    let party = super::parties::create_party(admin, "IT-IMPORT-PARTY")?;
    let external = admin.send("POST", "/admin/external-identity-maps", &json!({
        "source_system_id": source_id, "object_type": "customer", "external_id": "IT-IMPORT-EXT-PARTY",
        "internal_object_type": "party", "internal_object_id": party["id"], "relation_role": "PRIMARY", "valid_from": 1_700_000_000u64,
    }))?;
    let rows = batch.rows(admin)?;
    let row = one(&rows, 20)?;
    let vars = [
        ("import_batch_id", batch.id),
        ("import_row_id", text(row, "id")?),
        ("external_identity_map_id", text(&external, "id")?),
        ("customer_party_id", text(&party, "id")?),
    ];
    let before = batch.snapshot(admin)?;
    let response = if id == 2440 {
        let reader = admin.with_permissions(&["legacy_import_batch:detail"])?;
        reader.case(case, &vars, &[])?
    } else {
        admin.case(case, &vars, &[])?
    };
    match id {
        2440 => denied(&response)?,
        663 => {
            error(&response, "BUSINESS_RULE_BLOCKED", None)?;
            message_contains(&response, "导入")?;
        },
        _ => error(&response, "INVALID_REQUEST", None)?,
    }
    batch.unchanged(admin, before)
}

fn verify_command(case: &Case, admin: &Admin<'_>, batch: &Batch<'_>, source_id: &str, id: u16) -> Result<()> {
    let other = if id == 673 {
        admin.send(
            "POST",
            BATCHES,
            &crate::cases::master::legacy::batch(source_id, "IT-OTHER-WORKFLOW-BATCH", DATE),
        )?
    } else {
        Value::Null
    };
    if id == 2432 {
        install_role(admin)?;
        confirm(admin, batch, 1, 1)?;
        if number(&batch.detail(admin)?, "version")? <= 1 {
            return Err("confirmation did not advance batch fixture version".into());
        }
    }
    let before = batch.snapshot(admin)?;
    let version = number(&before.0, "version")?.to_string();
    let vars = [
        ("run_id", RUN),
        ("import_batch_id", batch.id),
        ("import_batch_version", version.as_str()),
        ("another_import_batch_id", other["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID)),
    ];
    let response = if id == 2441 {
        let reader = admin.with_permissions(&["legacy_import_batch:detail"])?;
        reader.case(case, &vars, &[])?
    } else {
        admin.case(case, &vars, &[])?
    };
    match id {
        2441 => denied(&response)?,
        673 | 2431 => {
            error(&response, "INVALID_REQUEST", None)?;
            message_contains(&response, if id == 673 { "不一致" } else { "原因" })?;
        },
        2432 => error(&response, "CONFLICT", None)?,
        _ => error(&response, "BUSINESS_RULE_BLOCKED", None)?,
    }
    batch.unchanged(admin, before)
}

fn verify_confirmation(
    case: &Case,
    admin: &Admin<'_>,
    batch: &Batch<'_>,
    source_id: &str,
    id: u16,
) -> Result<()> {
    if id == 666 {
        let response = admin.case(case, &[("import_batch_id", batch.id)], &[])?;
        error(&response, "REQUEST_FIELD_INVALID", Some("trial_version"))?;
        return empty(&batch.confirmations(admin)?);
    }
    install_role(admin)?;
    if id == 2421 {
        admin.request("DELETE", "/admin/roles/role-sales", None, 200)?;
        let before = batch.snapshot(admin)?;
        let response = admin.case(case, &[("import_batch_id", batch.id)], &[])?;
        error(&response, "BUSINESS_RULE_BLOCKED", None)?;
        return batch.unchanged(admin, before);
    }
    if id == 664 {
        let response = admin.case(case, &[("import_batch_id", batch.id)], &[])?;
        let data = &response["data"];
        expect_field(data, "batch_id", &json!(batch.id))?;
        expect_field(data, "confirmation_scope", &json!("SALES"))?;
        expect_field(data, "owner_role", &json!(ROLE))?;
        let list = batch.confirmations(admin)?;
        let saved = one(&list, 20)?;
        expect_field(saved, "id", &data["id"])?;
        expect_field(&saved["work_item"], "work_item_id", &data["work_item_id"])
    } else {
        if id == 2428 {
            let mut older_batch = super::legacy::batch(source_id, "IT-OLDER-WORKFLOW-BATCH", DATE);
            older_batch["import_rule_version"] = json!("it-v0");
            let older = admin.send("POST", BATCHES, &older_batch)?;
            let older = Batch::new(&older)?;
            let older_confirmation = admin.send(
                "POST",
                CONFIRMATIONS,
                &json!({
                    "batch_id": older.id, "confirmation_scope": "SALES", "batch_version": 1,
                    "trial_version": 1, "import_rule_version": "it-v0"
                }),
            )?;
            let other_subject = text(&older_confirmation["work_item"], "subject_version")?;
            let made = confirm(admin, batch, 1, 1)?;
            let version = number(&batch.detail(admin)?, "version")?.to_string();
            let work = &made["work_item"];
            if other_subject == text(work, "subject_version")? {
                return Err("comparison trial did not produce a distinct subject-version token".into());
            }
            let before = batch.snapshot(admin)?;
            let response = admin.case(
                case,
                &[
                    ("run_id", RUN),
                    ("import_batch_id", batch.id),
                    ("import_batch_version", &version),
                    ("confirmation_work_item_id", text(&made, "work_item_id")?),
                    ("task_version", text(work, "task_version")?),
                    ("old_task_subject_version", other_subject),
                ],
                &[],
            )?;
            error(&response, "CONFLICT", None)?;
            return batch.unchanged(admin, before);
        }
        let made = confirm(admin, batch, 1, 1)?;
        if id == 2427 {
            return verify_task_version(case, admin, batch, &made);
        }
        if id == 2429 {
            return verify_assignment_protection(case, admin, batch, &made);
        }
        verify_seeded_confirmation(case, admin, batch, &made, id)
    }
}

fn verify_task_version(case: &Case, admin: &Admin<'_>, batch: &Batch<'_>, made: &Value) -> Result<()> {
    let work = &made["work_item"];
    let work_id = text(made, "work_item_id")?;
    expect_field(work, "task_version", &json!("1"))?;
    admin.session.change_master_history_fixture("advance_open_import_work_item_revision", work_id)?;
    let before = batch.snapshot(admin)?;
    let current = &one(&before.3, 20)?["work_item"];
    expect_field(current, "task_version", &json!("2"))?;
    expect_field(current, "subject_version", &work["subject_version"])?;
    expect_field(current, "status", &json!("OPEN"))?;
    let version = number(&before.0, "version")?.to_string();
    let response = admin.case(
        case,
        &[
            ("run_id", RUN),
            ("import_batch_id", batch.id),
            ("import_batch_version", &version),
            ("confirmation_work_item_id", work_id),
            ("task_subject_version", text(work, "subject_version")?),
        ],
        &[],
    )?;
    error(&response, "CONFLICT", None)?;
    batch.unchanged(admin, before)
}

fn verify_assignment_protection(
    case: &Case,
    admin: &Admin<'_>,
    batch: &Batch<'_>,
    made: &Value,
) -> Result<()> {
    let role = admin.send("POST", "/admin/roles", &json!({
        "name": "历史导入确认测试权限",
        "permissions": [
            "legacy_import_batch:detail", "legacy_import_confirmation:list", "legacy_import_confirmation:complete",
            "work_item:list", "work_item:detail"
        ]
    }))?;
    let account = "it-legacy-confirmation-reviewer";
    admin.send(
        "POST",
        "/admin/admins",
        &json!({
            "account": account, "name": "历史导入确认测试员", "password": admin.session.admin_password(),
            "role_ids": [role, ROLE]
        }),
    )?;
    let reader = Admin {
        session: admin.session,
        token: admin.session.login(account, admin.session.admin_password())?,
    };
    let actual = reader.get("/account/profile")?;
    let work = &made["work_item"];
    let work_id = text(made, "work_item_id")?;
    if work["owner_user_id"] == actual["userid"] {
        return Err("confirmation denial fixture unexpectedly owns the target work item".into());
    }
    let visible = batch.confirmations(&reader)?;
    expect_field(&one(&visible, 20)?["work_item"], "work_item_id", &made["work_item_id"])?;
    let before = batch.snapshot(admin)?;
    let version = number(&before.0, "version")?.to_string();
    let response = reader.case(
        case,
        &[
            ("run_id", RUN),
            ("import_batch_id", batch.id),
            ("import_batch_version", &version),
            ("confirmation_work_item_id", work_id),
            ("task_version", text(work, "task_version")?),
            ("task_subject_version", text(work, "subject_version")?),
        ],
        &[],
    )?;
    error(&response, "PERMISSION_DENIED", None)?;
    batch.unchanged(admin, before)
}

fn verify_seeded_confirmation(
    case: &Case,
    admin: &Admin<'_>,
    batch: &Batch<'_>,
    made: &Value,
    id: u16,
) -> Result<()> {
    let vars = [("import_batch_id", batch.id)];
    if id == 2423 {
        let current_version = number(&batch.detail(admin)?, "version")?;
        confirm(admin, batch, 2, current_version)?;
        let response = admin.case(case, &vars, &[])?;
        let data = &response["data"];
        let [first, second] = page(data, 1, 20)? else {
            return Err("expected both trial revisions in the confirmation list".into());
        };
        expect_field(first, "trial_version", &json!(1))?;
        return expect_field(second, "trial_version", &json!(2));
    }
    if matches!(id, 665 | 667 | 2420) {
        let before = batch.snapshot(admin)?;
        let response = admin.case(case, &vars, &[])?;
        let data = &response["data"];
        match id {
            665 => {
                expect_field(data, "id", &made["id"])?;
                expect_field(data, "work_item_id", &made["work_item_id"])?;
            },
            667 => {
                let row = one(data, 10)?;
                expect_field(row, "id", &made["id"])?;
                expect_field(row, "batch_id", &made["batch_id"])?;
                expect_field(row, "confirmation_scope", &json!("SALES"))?;
                expect_field(row, "status", &made["status"])?;
            },
            _ => error(&response, "CONFLICT", None)?,
        }
        return batch.unchanged(admin, before);
    }
    verify_completion(case, admin, batch, made, id)
}

fn verify_completion(case: &Case, admin: &Admin<'_>, batch: &Batch<'_>, made: &Value, id: u16) -> Result<()> {
    let version = number(&batch.detail(admin)?, "version")?.to_string();
    let work = &made["work_item"];
    let vars = [
        ("run_id", RUN),
        ("import_batch_id", batch.id),
        ("import_batch_version", version.as_str()),
        ("confirmation_work_item_id", text(made, "work_item_id")?),
        ("task_version", text(work, "task_version")?),
        ("task_subject_version", text(work, "subject_version")?),
    ];
    let already = if matches!(id, 670 | 2430) {
        admin.send("POST", &format!("{CONFIRMATIONS}/complete"), &completion(batch, made, &version)?)?
    } else {
        Value::Null
    };
    let before = batch.snapshot(admin)?;
    let response = if id == 2444 {
        let reader = admin.with_permissions(&["legacy_import_confirmation:list"])?;
        reader.case(case, &vars, &[])?
    } else {
        admin.case(case, &vars, &[])?
    };
    let data = &response["data"];
    match id {
        669 | 670 | 2426 => {
            let rejected = id == 2426;
            expect_field(data, "result_status", &json!(if rejected { "REJECTED" } else { "CONFIRMED" }))?;
            expect_field(
                data,
                "next_step",
                &json!(if rejected { "FIX_AND_REVALIDATE" } else { "START_APPLY" }),
            )?;
            text(data, "audit_receipt")?;
            expect_field(&data["confirmation"], "id", &made["id"])?;
            expect_field(&data["work_item"], "work_item_id", &made["work_item_id"])?;
            let list = batch.confirmations(admin)?;
            let stored = one(&list, 20)?;
            expect_field(stored, "id", &made["id"])?;
            expect_field(stored, "status", &data["confirmation"]["status"])?;
            expect_field(&stored["work_item"], "status", &data["work_item"]["status"])?;
            if id == 670 {
                expect_field(data, "audit_receipt", &already["audit_receipt"])?;
                batch.unchanged(admin, before)?;
            }
            Ok(())
        },
        671 | 2424 | 2425 | 2430 | 2444 => {
            match id {
                671 => error(&response, "REQUEST_FIELD_INVALID", Some("decision.action"))?,
                2424 | 2425 => error(&response, "INVALID_REQUEST", None)?,
                2444 => denied(&response)?,
                _ => error(&response, "CONFLICT", None)?,
            }
            batch.unchanged(admin, before)
        },
        _ => Err(format!("unmapped legacy confirmation case {}", case.id).into()),
    }
}
