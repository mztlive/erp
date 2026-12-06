use std::time::Duration;

use super::*;
use crate::spec::ABSENT_FIXTURE_ID;

const UPDATE_KEY: &str = "supplier-update-fixture";
const REVISED_NAME: &str = "集成测试供应商修订版";
const CONTACT_MOBILE: &str = "13900001111";
const HISTORIC_NUMBER: &str = "IT-HISTORY-SUPPLIER";
const HISTORIC_PARTY: &str = "IT-HISTORY-SUPPLIER-PARTY";
const HISTORIC_CONTACT: &str = "集成历史供应商联系人";

pub(super) fn creation(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let mut vars = fixture.vars().to_vec();
    vars.push(("operation_key", "supplier-create-case"));
    let original = match case.id.as_str() {
        "TC_1291" | "TC_3115" => {
            Some(fixture.create_supplier(session, &fixture.supplier_profile("supplier-create-case"))?)
        },
        _ => None,
    };
    let result = response(case, session, Some(&fixture.admin), &vars)?;
    match case.id.as_str() {
        "TC_1289" => {
            let data = &result["data"];
            expect_field(data, "supplier_no", &json!(SUPPLIER_NUMBER))?;
            expect_field(data, "supplier_version", &json!(1))?;
            string(data, "supplier_id")?;
            string(data, "revision_id")?;
        },
        "TC_1290" => error(&result, "REQUEST_FIELD_INVALID", Some("legal_name"))?,
        "TC_1291" => expect_field(&result, "data", &original.unwrap()["data"])?,
        "TC_3113" => {
            error(&result, "INVALID_REQUEST", None)?;
            check(
                string(&result, "errorMessage")?.contains("清空"),
                "expected create-only clear-field error",
            )?;
        },
        "TC_3114" => {
            error(&result, "INVALID_REQUEST", None)?;
            check(
                string(&result, "errorMessage")?.contains("负责人"),
                "expected missing capability owner error",
            )?;
        },
        "TC_3115" => {
            error(&result, "CONFLICT", None)?;
            let receipt = fixture.send(
                session,
                "GET",
                "/admin/supplier-profile-commands/supplier-create-case",
                None,
                200,
            )?;
            expect_field(&receipt, "data", &original.unwrap()["data"])?;
        },
        _ => unreachable!(),
    }
    let results = supplier_list(session, &fixture.admin, SUPPLIER_NUMBER)?;
    let expected_total = u64::from(matches!(case.id.as_str(), "TC_1289" | "TC_1291" | "TC_3115"));
    expect_field(&results, "total", &json!(expected_total))?;
    if expected_total == 1 {
        let items = array(&results, "items")?;
        expect_field(&items[0], "legal_name", &json!(SUPPLIER_NAME))?;
        expect_field(&items[0], "supplier_no", &json!(SUPPLIER_NUMBER))?;
    }
    Ok(())
}

pub(super) fn update(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let created = fixture.make_supplier(session)?;
    let supplier_id = string(&created["data"], "supplier_id")?;
    let original = detail(session, &fixture.admin, supplier_id)?;
    if case.id == "TC_3117" {
        let mut prior = fixture.supplier_profile("supplier-prior-revision");
        prior["legal_name"] = json!("测试已提交的供应商名称");
        prior["change_reason"] = json!("测试锁版本增加");
        prior["expected_party_version"] = original["party_version"].clone();
        prior["expected_supplier_version"] = original["version"].clone();
        fixture.send(
            session,
            "PUT",
            &format!("/admin/supplier-profiles/{supplier_id}"),
            Some(&prior),
            200,
        )?;
    }
    let before = detail(session, &fixture.admin, supplier_id)?;
    let mut vars = fixture.vars().to_vec();
    vars.extend([
        ("supplier_id", supplier_id),
        ("operation_key", UPDATE_KEY),
        ("revised_supplier_name", REVISED_NAME),
    ]);
    let result = response(case, session, Some(&fixture.admin), &vars)?;
    let after = detail(session, &fixture.admin, supplier_id)?;
    match case.id.as_str() {
        "TC_1294" => {
            expect_field(&result["data"], "supplier_id", &json!(supplier_id))?;
            expect_field(&after, "legal_name", &json!(REVISED_NAME))?;
            check(
                after["version"].as_u64() > before["version"].as_u64(),
                "supplier lock version must increase",
            )?;
            check(
                result["data"]["revision_id"] != created["data"]["revision_id"],
                "expected a new profile revision",
            )?;
            expect_field(&after, "current_commercial_profile_revision_id", &result["data"]["revision_id"])?;
        },
        "TC_1295" => error(&result, "REQUEST_FIELD_INVALID", Some("expected_supplier_version"))?,
        "TC_3116" => error(&result, "INVALID_REQUEST", None)?,
        "TC_3117" => error(&result, "CONFLICT", None)?,
        _ => unreachable!(),
    }
    if case.expected_status >= 400 {
        for field in ["party_version", "version", "legal_name", "current_commercial_profile_revision_id"] {
            expect_field(&after, field, &before[field])?;
        }
    }
    Ok(())
}

pub(super) fn historical_party_version(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let mut profile = fixture.supplier_profile("it-history-supplier-party-version");
    profile["party_no"] = json!(HISTORIC_PARTY);
    profile["supplier_no"] = json!(HISTORIC_NUMBER);
    let created = fixture.create_supplier(session, &profile)?;
    let id = string(&created["data"], "supplier_id")?;
    let original = detail(session, &fixture.admin, id)?;
    expect_field(&original, "party_version", &json!(1))?;
    expect_field(&original, "version", &json!(1))?;
    let party_id = string(&original, "party_id")?;
    session.change_master_history_fixture("advance_supplier_party_revision", party_id)?;
    let before = detail(session, &fixture.admin, id)?;
    expect_field(&before, "version", &json!(1))?;
    expect_field(&before, "party_version", &json!(2))?;
    let party_path = format!("/admin/parties/{party_id}");
    let before_party = fixture.send(session, "GET", &party_path, None, 200)?;
    let response = response(
        case,
        session,
        Some(&fixture.admin),
        &[
            ("supplier_id", id),
            ("operation_key", UPDATE_KEY),
            ("party_no", HISTORIC_PARTY),
            ("supplier_no", HISTORIC_NUMBER),
            ("revised_supplier_name", REVISED_NAME),
            ("maintainer_user_id", &fixture.maintainer_id),
            ("business_date", BUSINESS_DATE),
            ("signing_party_id", &fixture.company_id),
            ("payer_party_id", &fixture.company_id),
        ],
    )?;
    error(&response, "CONFLICT", None)?;
    check(before == detail(session, &fixture.admin, id)?, "stale profile command changed the supplier")?;
    check(
        before_party == fixture.send(session, "GET", &party_path, None, 200)?,
        "stale profile command changed the supplier party",
    )
}

pub(super) fn reveal_denied(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let mut profile = fixture.supplier_profile("it-historic-supplier-reveal");
    profile["party_no"] = json!(HISTORIC_PARTY);
    profile["supplier_no"] = json!(HISTORIC_NUMBER);
    profile["contact"] = json!({"contact_name": HISTORIC_CONTACT, "mobile": CONTACT_MOBILE});
    let account_name = "it-supplier-detail-only";
    let restricted =
        if case.id == "TC_3121" {
            let role = fixture.send(
                session,
                "POST",
                "/admin/roles",
                Some(&json!({
                    "name": "供应商详情测试角色", "permissions": ["supplier:detail", "supplier:update"]
                })),
                200,
            )?;
            fixture.send(session, "POST", "/admin/admins", Some(&json!({
            "account": account_name, "name": "供应商详情测试人员", "password": session.admin_password(),
            "role_ids": [role["data"]]
        })), 200)?;
            let user = account_id(session, &fixture.admin, account_name)?;
            let org = fixture.send(session, "GET", "/admin/org-units", None, 200)?;
            organization_change(
                session,
                &fixture.admin,
                &org["data"]["version"],
                "it-supplier-detail-org",
                json!({
                    "operation": "transfer_member", "user_id": user, "org_unit_id": fixture.org_id
                }),
            )?;
            profile["maintainer_user_id"] = json!(user);
            Some(session.login(account_name, session.admin_password())?)
        } else {
            None
        };
    let created = fixture.create_supplier(session, &profile)?;
    let id = string(&created["data"], "supplier_id")?;
    let supplier = detail(session, &fixture.admin, id)?;
    let [field] = array(&supplier, "sensitive_fields")? else {
        return Err("expected a single sensitive field for the default supplier contact".into());
    };
    expect_field(field, "masked_value", &json!("****1111"))?;
    let legitimate = string(field, "reveal_token")?;
    if let Some(reader) = restricted {
        expect_field(&detail(session, &reader, id)?, "id", &json!(id))?;
        let denied = response(case, session, Some(&reader), &[("supplier_reveal_token", legitimate)])?;
        error(&denied, "PERMISSION_DENIED", None)?;
        expect_field(&denied, "requiredPermission", &json!("supplier_sensitive:reveal"))?;
        return expect_field(&denied, "data", &Value::Null);
    }
    let valid = fixture.send(
        session,
        "POST",
        "/admin/supplier-sensitive-fields/reveal",
        Some(&json!({
            "reveal_token": legitimate
        })),
        200,
    )?;
    expect_field(&valid["data"], "value", &json!(CONTACT_MOBILE))?;
    let expired = session.read_master_history_fixture("issue_expired_supplier_mobile_token", id)?;
    let token = string(&expired, "reveal_token")?;
    let denied = response(case, session, Some(&fixture.admin), &[("expired_supplier_reveal_token", token)])?;
    error(&denied, "INVALID_REQUEST", None)?;
    check(
        string(&denied, "errorMessage")?.contains("重新申请查看"),
        "expected expired token retry guidance",
    )?;
    expect_field(&denied, "data", &Value::Null)
}

pub(super) fn directory(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let fixture_key = "supplier-profile-fixture";
    let created = fixture.make_supplier(session)?;
    let supplier_id = string(&created["data"], "supplier_id")?;
    let mut vars = fixture.vars().to_vec();
    vars.extend([
        ("operation_key", fixture_key),
        ("supplier_id", supplier_id),
        ("unmatched_supplier_no", "IT-NONMATCHING-SUPPLIER-01"),
        ("unused_operation_key", "unused-supplier-command"),
        ("org_unit_id", &fixture.org_id),
    ]);
    let result = response(case, session, Some(&fixture.admin), &vars)?;
    let data = &result["data"];
    match case.id.as_str() {
        "TC_1298" => expect_field(&result, "data", &created["data"]),
        "TC_1299" => {
            expect_field(&result, "data", &Value::Null)?;
            expect_field(&supplier_list(session, &fixture.admin, SUPPLIER_NUMBER)?, "total", &json!(1))
        },
        "TC_1302" => {
            let items = array(data, "items")?;
            check(items.len() == 1, "expected one order-matching supplier")?;
            expect_field(&items[0], "id", &json!(supplier_id))?;
            expect_field(&items[0], "supplier_no", &json!(SUPPLIER_NUMBER))?;
            expect_field(&items[0], "maintainer_user_id", &json!(fixture.maintainer_id))?;
            expect_field(data, "total", &json!(1))
        },
        "TC_1304" => {
            expect_field(data, "id", &json!(supplier_id))?;
            expect_field(data, "supplier_no", &json!(SUPPLIER_NUMBER))?;
            expect_field(data, "party_no", &json!("IT-SUPPLIER-PARTY"))?;
            expect_field(data, "legal_name", &json!(SUPPLIER_NAME))?;
            expect_field(&data["current_profile"], "id", &created["data"]["revision_id"])?;
            expect_field(&data["current_profile"], "payment_term_snapshot", &json!("PERIOD_MONTH_15"))
        },
        "TC_1305" => {
            expect_field(&result, "data", &Value::Null)?;
            let readback =
                fixture.send(session, "GET", &format!("/admin/suppliers/{supplier_id}"), None, 404)?;
            error(&readback, "NOT_FOUND", None)?;
            expect_field(&supplier_list(session, &fixture.admin, SUPPLIER_NUMBER)?, "total", &json!(0))
        },
        "TC_1307" => error(&result, "REQUEST_FIELD_INVALID", Some("target_user_id")),
        // Filtering on a valid authorization-sensitive field should stay explicit at the HTTP boundary.
        "TC_1303" | "TC_3122" => error(&result, "QUERY_INVALID", None),
        "TC_1310" => {
            expect_field(data, "total", &json!(0))?;
            expect_field(data, "items", &json!([]))
        },
        _ => unreachable!(),
    }
}

pub(super) fn reveal(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let mut profile = fixture.supplier_profile("supplier-reveal-fixture");
    profile["contact"] = json!({"contact_name":"供应商测试联系人","mobile":CONTACT_MOBILE});
    let created = fixture.create_supplier(session, &profile)?;
    let supplier_id = string(&created["data"], "supplier_id")?;
    let supplier = detail(session, &fixture.admin, supplier_id)?;
    let field = array(&supplier, "sensitive_fields")?
        .iter()
        .find(|item| item["masked_value"].as_str().is_some_and(|value| value.ends_with("1111")))
        .ok_or("expected one masked synthetic contact mobile")?;
    check(field["masked_value"] != CONTACT_MOBILE, "supplier contact leaked its unmasked mobile")?;
    let token = string(field, "reveal_token")?;
    let result = response(case, session, Some(&fixture.admin), &[("supplier_reveal_token", token)])?;
    expect_field(&result["data"], "value", &json!(CONTACT_MOBILE))
}

fn supplier_list(session: &TestSession, token: &str, keyword: &str) -> Result<Value> {
    let result = session.request(
        "GET",
        &format!("/admin/suppliers?keyword={keyword}&page=1&page_size=10"),
        Some(token),
        None,
        200,
    )?;
    Ok(result["data"].clone())
}

fn detail(session: &TestSession, token: &str, supplier_id: &str) -> Result<Value> {
    let result =
        session.request("GET", &format!("/admin/suppliers/{supplier_id}"), Some(token), None, 200)?;
    Ok(result["data"].clone())
}

pub(super) fn import(case: &Case, session: &TestSession) -> Result<()> {
    const IMPORT_KEY: &str = "supplier-import-case";
    let fixture = SupplierSetup::new(session)?;
    if case.id == "TC_1286" {
        return download_failed_import(case, session, &fixture);
    }
    let mut vars = fixture.vars().to_vec();
    vars.push(("operation_key", IMPORT_KEY));
    let result = match case.id.as_str() {
        "TC_3110" | "TC_3111" => {
            let count = if case.id == "TC_3110" { 500 } else { 501 };
            let rows: Vec<Value> = (2..count + 2).map(import_row).collect();
            let payload = serde_json::to_vec(&json!({"rows": rows}))?;
            let authorization = format!("Bearer {}", fixture.admin);
            let result = session.send_with_timeout(
                &case.method,
                &case.url,
                &[("authorization", &authorization), ("content-type", "application/json")],
                Some(&payload),
                Duration::from_secs(120),
            )?;
            result.expect_status(&case.method, &case.url, case.expected_status)?;
            let body = result.json()?;
            expect_field(&body, "status", &json!(case.expected_status))?;
            body
        },
        _ => response(case, session, Some(&fixture.admin), &vars)?,
    };
    match case.id.as_str() {
        "TC_1284" => {
            let operation = &result["data"];
            string(operation, "id")?;
            let replay = response(case, session, Some(&fixture.admin), &vars)?;
            expect_field(&replay["data"], "id", &operation["id"])
        },
        "TC_1285" => error(&result, "REQUEST_FIELD_INVALID", Some("request_id")),
        "TC_1287" | "TC_3112" => {
            let rows = array(&result, "data")?;
            let expected_count = if case.id == "TC_1287" { 1 } else { 2 };
            check(rows.len() == expected_count, "expected an import result for each submitted row")?;
            expect_field(&rows[0], "row_number", &json!(2))?;
            expect_field(&rows[0], "supplier_no", &json!(SUPPLIER_NUMBER))?;
            let supplier_id = string(&rows[0], "supplier_id")?;
            expect_field(
                &detail(session, &fixture.admin, supplier_id)?,
                "supplier_no",
                &json!(SUPPLIER_NUMBER),
            )?;
            if case.id == "TC_3112" {
                expect_field(&rows[1], "row_number", &json!(3))?;
                expect_field(&rows[1], "status", &json!("failed"))?;
            }
            Ok(())
        },
        "TC_1288" => {
            let rows = array(&result, "data")?;
            check(rows.len() == 1, "expected a single failed import row")?;
            expect_field(&rows[0], "row_number", &json!(2))?;
            expect_field(&rows[0], "status", &json!("failed"))?;
            check(string(&rows[0], "message")?.contains("模板"), "expected invalid template column error")
        },
        "TC_3109" | "TC_3111" => {
            error(&result, "INVALID_REQUEST", None)?;
            check(string(&result, "errorMessage")?.contains("500"), "error must describe the 500 row bound")?;
            expect_field(&supplier_list(session, &fixture.admin, "IT-SUPPLIER")?, "total", &json!(0))
        },
        "TC_3110" => {
            expect_field(&result, "success", &json!(true))?;
            let rows = array(&result, "data")?;
            check(rows.len() == 500, "expected all 500 import rows in response")?;
            for (index, row) in rows.iter().enumerate() {
                expect_field(row, "row_number", &json!(index + 2))?;
            }
            Ok(())
        },
        _ => unreachable!(),
    }
}

fn download_failed_import(case: &Case, session: &TestSession, fixture: &SupplierSetup) -> Result<()> {
    let mut failed = import_row(3);
    failed["cells"] = json!([]);
    let created = fixture.send(
        session,
        "POST",
        "/admin/supplier-profiles/import/jobs",
        Some(&json!({
            "request_id": "it-supplier-terminal-import", "file_name": "suppliers.xlsx",
            "rows": [import_row(2), failed]
        })),
        200,
    )?;
    let job = &created["data"];
    let id = string(job, "id")?;
    expect_field(job, "status", &json!("pending"))?;
    check(session.tick_supplier_import()? == 1, "production supplier worker did not claim the fixture")?;
    let path = format!("/admin/background-jobs/{id}");
    let completed = fixture.send(session, "GET", &path, None, 200)?;
    let completed = &completed["data"];
    expect_field(completed, "status", &json!("partially_succeeded"))?;
    expect_field(completed, "processed_count", &json!(2))?;
    expect_field(completed, "success_count", &json!(1))?;
    expect_field(completed, "failed_count", &json!(1))?;
    let saved = supplier_list(session, &fixture.admin, "IT-SUPPLIER-2")?;
    expect_field(&saved, "total", &json!(1))?;
    let output = response(case, session, Some(&fixture.admin), &[("supplier_import_job_id", id)])?;
    let data = &output["data"];
    let [row] = array(data, "rows")? else {
        return Err(format!("expected only the failed supplier source row: {data}").into());
    };
    let [result] = array(data, "results")? else {
        return Err(format!("expected one paired supplier import result: {data}").into());
    };
    expect_field(row, "row_number", &json!(3))?;
    expect_field(row, "cells", &failed["cells"])?;
    expect_field(result, "row_number", &row["row_number"])?;
    expect_field(result, "status", &json!("failed"))?;
    check(string(result, "message")?.contains("模板"), "failed supplier row omitted the template error")
}

fn import_row(row_number: u32) -> Value {
    let mut cells = vec![String::new(); 24];
    cells[1] = format!("供应商边界测试{row_number}");
    cells[7] = COMPANY_NAME.into();
    cells[9] = "月结".into();
    cells[18] = "专票".into();
    json!({"row_number":row_number,"cells":cells,"party_no":format!("IT-SUPPLIER-PARTY-{row_number}"),
        "supplier_no":format!("IT-SUPPLIER-{row_number}"),"effective_from":BUSINESS_DATE})
}

pub(super) fn simple_validation(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let result = response(case, session, Some(&admin), &[("supplier_id", ABSENT_FIXTURE_ID)])?;
    error(&result, "REQUEST_FIELD_INVALID", Some("reveal_token"))
}

pub(super) fn qualified_maintainer(session: &TestSession, fixture: &SupplierSetup) -> Result<String> {
    let role = fixture.send(
        session,
        "POST",
        "/admin/roles",
        Some(&json!({
        "name":"供应商与供给交接测试角色","permissions":["supplier:update","supplier_offering:update"]
        })),
        200,
    )?;
    let role_id = role["data"].as_str().ok_or("fixture role creation did not return an ID")?;
    let account = "supplier-it-qualified-owner";
    fixture.send(session,"POST","/admin/admins",Some(&json!({
        "account":account,"name":"供应商交接接收人","password":session.admin_password(),"role_ids":[role_id]
    })),200)?;
    let target = account_id(session, &fixture.admin, account)?;
    let organization = fixture.send(session, "GET", "/admin/org-units", None, 200)?;
    organization_change(
        session,
        &fixture.admin,
        &organization["data"]["version"],
        "supplier-qualified-owner-membership",
        json!({"operation":"transfer_member","user_id":target,"org_unit_id":fixture.org_id}),
    )?;
    Ok(target)
}

pub(super) fn handover(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let target = qualified_maintainer(session, &fixture)?;
    let supplier = if case.id == "TC_1309" {
        super::offerings::physical_supplier(&fixture, session)?
    } else {
        fixture.make_supplier(session)?
    };
    let id = string(&supplier["data"], "supplier_id")?;
    if case.id == "TC_3123" {
        let mut prior = fixture.supplier_profile("raise-supplier-version");
        prior["legal_name"] = json!(REVISED_NAME);
        prior["expected_party_version"] = json!(1);
        prior["expected_supplier_version"] = json!(1);
        fixture.send(session, "PUT", &format!("/admin/supplier-profiles/{id}"), Some(&prior), 200)?;
    }
    let before = detail(session, &fixture.admin, id)?;
    let foreign_capability = if case.id == "TC_3124" {
        let mut input = fixture.supplier_profile("second-physical-supplier-fixture");
        input["party_no"] = json!("IT-SUPPLIER-FOREIGN-PARTY");
        input["supplier_no"] = json!("IT-SUPPLIER-FOREIGN");
        input["legal_name"] = json!("另一供应商集成档案");
        input["capability_codes"] = json!(["physical"]);
        input["capability_owners"] =
            json!([{"capability_code":"physical","owner_user_id":fixture.maintainer_id}]);
        let foreign = fixture.create_supplier(session, &input)?;
        let foreign_id = string(&foreign["data"], "supplier_id")?;
        let supplier = detail(session, &fixture.admin, foreign_id)?;
        Some(string(&array(&supplier, "capabilities")?[0], "id")?.to_owned())
    } else {
        None
    };
    let capability_id =
        if case.id == "TC_1309" { string(&array(&before, "capabilities")?[0], "id")? } else { "" };
    let result = response(
        case,
        session,
        Some(&fixture.admin),
        &[
            ("supplier_id", id),
            ("qualified_owner_id", &target),
            ("operation_key", "handover-supplier-case"),
            ("capability_id", capability_id),
            ("other_supplier_capability_id", foreign_capability.as_deref().unwrap_or_default()),
        ],
    )?;
    let after = detail(session, &fixture.admin, id)?;
    match case.id.as_str() {
        "TC_1306" => {
            expect_field(&result["data"], "maintainer_user_id", &json!(target))?;
            expect_field(&after, "maintainer_user_id", &json!(target))
        },
        "TC_1308" => {
            let candidates = array(&result, "data")?;
            check(
                candidates.iter().any(|person| person["user_id"] == target),
                "eligible maintainer missing from candidates",
            )?;
            check(
                candidates.iter().all(|person| person["user_id"] != fixture.maintainer_id),
                "current maintainer appears in candidates",
            )
        },
        "TC_1309" => {
            expect_field(&result["data"], "capability_id", &json!(capability_id))?;
            expect_field(&result["data"], "owner_user_id", &json!(target))?;
            expect_field(&array(&after, "capabilities")?[0], "owner_user_id", &json!(target))
        },
        "TC_3123" | "TC_3124" => {
            let code = if case.id == "TC_3123" { "CONFLICT" } else { "NOT_FOUND" };
            error(&result, code, None)?;
            expect_field(&after, "maintainer_user_id", &before["maintainer_user_id"])?;
            expect_field(&after, "version", &before["version"])
        },
        _ => unreachable!(),
    }
}
