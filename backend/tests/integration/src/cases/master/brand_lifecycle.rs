use serde_json::{Value, json};

use super::{Admin, empty, error, number, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::expect_field;

const BRANDS: &str = "/admin/product-brands";
const IMPORTS: &str = "/admin/product-brands/import/jobs";
const JOBS: &str = "/admin/background-jobs";
const REQUEST: &str = "8054830c-7cf4-4436-8565-8dc338281637";
const FIRST: (&str, &str) = ("IT Brand Lifecycle 2", "IT-BRAND-LIFECYCLE-2");
const SECOND: (&str, &str) = ("IT Brand Lifecycle 3", "IT-BRAND-LIFECYCLE-3");
const THIRD: (&str, &str) = ("IT Brand Lifecycle 4", "IT-BRAND-LIFECYCLE-4");
const INVALID: (&str, &str) = ("IT Brand Conflicting Row 4", "IT-BRAND-LIFECYCLE-2");
const NOT_EXECUTED: (&str, &str) = ("IT Brand Remaining Row 5", "IT-BRAND-LIFECYCLE-5");

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    if matches!(case.id.as_str(), "TC_235" | "TC_3486" | "TC_3487") {
        return verify_failure_source(case, &admin);
    }
    verify_interruption(case, &admin)
}

fn row(number: u32, brand: (&str, &str)) -> Value {
    json!({"row_number": number, "name": brand.0, "brand_code": brand.1})
}

fn payload(rows: &[Value]) -> Value {
    json!({"request_id": REQUEST, "file_name": "brand-lifecycle.xlsx", "rows": rows})
}

fn isolated_creator<'a>(admin: &Admin<'a>) -> Result<(String, Admin<'a>)> {
    let role = admin.send(
        "POST",
        "/admin/roles",
        &json!({
            "name": "集成测试独立品牌导入角色", "permissions": ["product_brand:create"]
        }),
    )?;
    let role = role.as_str().ok_or("brand creator role creation omitted its ID")?.to_owned();
    let account = "it-isolated-brand-creator";
    admin.send(
        "POST",
        "/admin/admins",
        &json!({
            "account": account, "name": "集成测试独立品牌导入人",
            "password": admin.session.admin_password(), "role_ids": [&role]
        }),
    )?;
    let token = admin.session.login(account, admin.session.admin_password())?;
    Ok((role, Admin { session: admin.session, token }))
}

fn run_slice(admin: &Admin<'_>, rows: u64) -> Result<()> {
    if admin.session.tick_brand_import_slice(rows)? != 1 {
        return Err("production brand worker did not select the only fixture import job".into());
    }
    Ok(())
}

fn counts(job: &Value, status: &str, total: u64, success: u64, skipped: u64, failed: u64) -> Result<()> {
    expect_field(job, "status", &json!(status))?;
    for (field, expected) in [
        ("total_count", total),
        ("processed_count", success + skipped + failed),
        ("success_count", success),
        ("skipped_count", skipped),
        ("failed_count", failed),
    ] {
        expect_field(job, field, &json!(expected))?;
    }
    Ok(())
}

fn verify_interruption(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let isolated = if case.id == "TC_3484" { Some(isolated_creator(admin)?) } else { None };
    let submitter = isolated.as_ref().map_or(admin, |(_, actor)| actor);
    let body = payload(&[row(2, FIRST), row(3, SECOND), row(4, THIRD)]);
    let created = submitter.send("POST", IMPORTS, &body)?;
    let id = text(&created, "id")?;
    let path = format!("{JOBS}/{id}");
    run_slice(admin, 1)?;
    let after_first = admin.get(&path)?;
    counts(&after_first, "running", 3, 1, 0, 0)?;
    let committed = verify_brand_and_audit(admin, FIRST)?;
    verify_brand_absent(admin, SECOND)?;
    verify_brand_absent(admin, THIRD)?;
    let expected_status = match case.id.as_str() {
        "TC_3483" => {
            let response = admin.case(
                case,
                &[("brand_import_job_id", id)],
                &[("brand_job_version_after_row_2", number(&after_first, "version")?)],
            )?;
            counts(&response["data"], "cancelled", 3, 1, 0, 0)?;
            if admin.session.tick_brand_import()? != 0 {
                return Err("cancelled brand job was selected by a later worker tick".into());
            }
            "cancelled"
        },
        "TC_3484" => {
            let (role, actor) = isolated.as_ref().ok_or("missing isolated brand creation fixture")?;
            let response = admin.case(case, &[("isolated_brand_creator_role_id", role)], &[])?;
            expect_field(&response, "data", &Value::Null)?;
            verify_permissions_removed(admin, role, actor, &body)?;
            if admin.session.tick_brand_import()? != 1 {
                return Err("production worker did not resume the now-revoked brand import".into());
            }
            if admin.session.tick_brand_import()? != 0 {
                return Err("worker picked up the terminal revoked brand import".into());
            }
            "failed"
        },
        "TC_3485" => {
            let owner = text(&after_first, "requested_by")?;
            admin.session.change_job_fixture("age_brand_import_claim", id, owner)?;
            run_slice(admin, 2)?;
            let response = admin.case(case, &[("brand_import_job_id", id)], &[])?;
            counts(&response["data"], "succeeded", 3, 3, 0, 0)?;
            for brand in [SECOND, THIRD] {
                verify_brand_and_audit(admin, brand)?;
            }
            let items = admin.get(&format!("{path}/items?page=1&page_size=10"))?;
            expect_field(&items, "total", &json!(3))?;
            let items = page(&items, 1, 10)?;
            let mut row_numbers =
                items.iter().map(|item| number(item, "source_row_no")).collect::<Result<Vec<_>>>()?;
            row_numbers.sort_unstable();
            if row_numbers != [2, 3, 4] || items.iter().any(|item| item["status"] != "success") {
                return Err(format!(
                    "resumed brand job must contain one success per original row: {items:?}"
                )
                .into());
            }
            expect_field(
                items.iter().find(|item| item["source_row_no"] == 2).ok_or("missing first committed item")?,
                "result_object_id",
                &committed["id"],
            )?;
            verify_brand_and_audit(admin, FIRST)?;
            return Ok(());
        },
        _ => unreachable!(),
    };
    let after = admin.get(&path)?;
    counts(&after, expected_status, 3, 1, 0, 0)?;
    if expected_status == "failed" && !text(&after, "error_summary")?.contains("权限") {
        return Err(format!("revoked job did not report a permission failure: {after}").into());
    }
    let original = verify_brand_and_audit(admin, FIRST)?;
    expect_field(&original, "id", &committed["id"])?;
    verify_brand_absent(admin, SECOND)?;
    verify_brand_absent(admin, THIRD)
}

fn verify_permissions_removed(admin: &Admin<'_>, role: &str, actor: &Admin<'_>, body: &Value) -> Result<()> {
    let roles = admin.get("/admin/roles")?;
    let record = roles
        .as_array()
        .ok_or("expected role list")?
        .iter()
        .find(|item| item["id"] == role)
        .ok_or("updated brand creator role missing")?;
    expect_field(record, "permissions", &json!([]))?;
    let profile = actor.get("/account/profile")?;
    text(&profile, "userid")?;
    let mut attempt = body.clone();
    attempt["request_id"] = json!("d25f51f9-f23f-4f0b-822a-d5faf3498ede");
    let denied = actor.request("POST", IMPORTS, Some(&attempt), 403)?;
    error(&denied, "PERMISSION_DENIED", None)
}

fn verify_failure_source(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let isolated = if case.id == "TC_235" { None } else { Some(isolated_creator(admin)?) };
    let owner = isolated.as_ref().map_or(admin, |(_, actor)| actor);
    let body = payload(&[row(2, FIRST), row(3, FIRST), row(4, INVALID), row(5, NOT_EXECUTED)]);
    let created = owner.send("POST", IMPORTS, &body)?;
    let id = text(&created, "id")?;
    let path = format!("{JOBS}/{id}");
    run_slice(admin, 3)?;
    let partial = admin.get(&path)?;
    counts(&partial, "partially_succeeded", 4, 1, 1, 1)?;
    let cancelled = admin.send("POST", &format!("{path}/cancel"), &json!({"version": partial["version"]}))?;
    counts(&cancelled, "cancelled", 4, 1, 1, 1)?;
    let vars = [("brand_import_job_id", id)];
    let source = format!("{IMPORTS}/{id}/failures");
    if case.id == "TC_235" {
        let response = owner.case(case, &vars, &[])?;
        return failure_rows(&response["data"]);
    }

    let accessible = owner.get(&source)?;
    failure_rows(&accessible)?;
    let denied = if case.id == "TC_3486" {
        let other = admin.get("/account/profile")?;
        let original = owner.get("/account/profile")?;
        if other["userid"] == original["userid"] {
            return Err("expected an independent task management actor".into());
        }
        expect_field(&admin.get(&path)?, "id", &created["id"])?;
        let response = admin.case(case, &vars, &[])?;
        failure_rows(&owner.get(&source)?)?;
        response
    } else {
        let (role, actor) = isolated.as_ref().ok_or("missing the original creator account")?;
        admin.send("PUT", &format!("/admin/roles/{role}"), &json!({"permissions": []}))?;
        verify_permissions_removed(admin, role, actor, &body)?;
        owner.case(case, &vars, &[])?
    };
    error(&denied, "PERMISSION_DENIED", None)?;
    expect_field(&denied, "data", &Value::Null)?;
    let response = denied.to_string();
    for value in [FIRST.0, FIRST.1, INVALID.0, NOT_EXECUTED.0, NOT_EXECUTED.1, "\"rows\"", "\"results\""] {
        if response.contains(value) {
            return Err(format!("denied brand download exposed source data: {response}").into());
        }
    }
    let after = admin.get(&path)?;
    counts(&after, "cancelled", 4, 1, 1, 1)?;
    expect_field(&after, "version", &cancelled["version"])
}

fn failure_rows(data: &Value) -> Result<()> {
    let Some([failure, remaining]) = data["rows"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected exactly the failed and unexecuted source rows: {data}").into());
    };
    let Some([failed, not_executed]) = data["results"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected results paired with both visible source rows: {data}").into());
    };
    for (row, result, number, brand) in
        [(failure, failed, 4, INVALID), (remaining, not_executed, 5, NOT_EXECUTED)]
    {
        expect_field(row, "row_number", &json!(number))?;
        expect_field(row, "name", &json!(brand.0))?;
        expect_field(row, "brand_code", &json!(brand.1))?;
        expect_field(result, "row_number", &json!(number))?;
        expect_field(result, "status", &json!("failed"))?;
    }
    if !text(failed, "message")?.contains("不一致") || !text(not_executed, "message")?.contains("尚未执行")
    {
        return Err(format!(
            "download results did not distinguish the conflict from the unexecuted row: {data}"
        )
        .into());
    }
    Ok(())
}

fn verify_brand_and_audit(admin: &Admin<'_>, brand: (&str, &str)) -> Result<Value> {
    let listing = admin.get(&format!("{BRANDS}?brand_code={}", brand.1))?;
    let item = one(&listing, 20)?;
    expect_field(item, "name", &json!(brand.0))?;
    expect_field(item, "brand_code", &json!(brand.1))?;
    let logs = admin.get("/admin/audit-logs?action=product_brand.create&success=true&page_size=100")?;
    let matching = logs["items"]
        .as_array()
        .ok_or("brand creation audit page omitted items")?
        .iter()
        .filter(|log| log["resource_id"] == item["id"] && log["success"] == true)
        .count();
    if matching != 1 {
        return Err(format!("brand {} has {matching} creation audits instead of one", brand.1).into());
    }
    Ok(item.clone())
}

fn verify_brand_absent(admin: &Admin<'_>, brand: (&str, &str)) -> Result<()> {
    empty(&admin.get(&format!("{BRANDS}?brand_code={}", brand.1))?)
}
