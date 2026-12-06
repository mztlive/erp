use std::sync::{Barrier, Mutex};

use base64::prelude::{BASE64_STANDARD, Engine as _};

use super::*;
use crate::client::HttpResponse;

pub(super) const TRANSFERS: &str = "/account/data-transfers";
pub(super) const REQUEST_ID: &str = "erp-it-identity-transfer";
const CUSTOMER_NAME: &str = "集成测试文件导出客户";
const CUSTOMER_PERMISSIONS: &[&str] = &["customer:list"];
pub(super) static DATA_TRANSFER_TRIALS: Mutex<()> = Mutex::new(());

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let _serial = DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|error| error.into_inner());
    let root = session.login_admin()?;
    let account = "erp-it-transfer-operator";
    provision(session, &root, account, TEST_PASSWORD, &["*:*"], &[])?;
    let admin = session.login(account, TEST_PASSWORD)?;
    match case.id.as_str() {
        "TC_751" | "TC_753" | "TC_754" | "TC_755" | "TC_2579" | "TC_2580" => {
            submission(case, session, &root, &admin)
        },
        "TC_759" | "TC_760" | "TC_762" | "TC_764" | "TC_2584" | "TC_2585" => {
            read_transfer(case, session, &admin)
        },
        "TC_763" | "TC_2577" | "TC_2597" => worker_result(case, session, &root, &admin),
        "TC_2559" | "TC_2560" | "TC_2569" | "TC_2570" | "TC_2574" | "TC_2575" | "TC_2581" => {
            rejection(case, session, &root, &admin)
        },
        _ => platform::validation_for_actor(case, session, &admin),
    }
}

fn customer(session: &TestSession, root: &str, admin: &str) -> Result<Value> {
    let user = get_data(session, admin, "/account/profile")?;
    let org = get_data(session, root, "/admin/org-units")?;
    let id = text(&user, "userid")?;
    if array(&org, "memberships")?.iter().all(|row| row["user_id"] != id || !row["valid_to"].is_null()) {
        let home = find(array(&org, "units")?, "name", "总部")?;
        organization::change(
            session,
            root,
            "erp-it-transfer-home",
            "配置文件任务测试人员归属",
            json!({"operation":"transfer_member","user_id":id,"org_unit_id":home["id"]}),
        )?;
    }
    let response = session.request(
        "POST",
        "/admin/customer-profiles",
        Some(admin),
        Some(&json!({
            "idempotency_key": "erp-it-transfer-customer",
            "legal_name": CUSTOMER_NAME,
            "effective_from": "2026-01-01",
            "change_reason": "集成测试客户导出事实",
        })),
        200,
    )?;
    ok(&response)?;
    Ok(response["data"].clone())
}

pub(super) fn create_transfer(
    session: &TestSession,
    auth: &str,
    request: &str,
    kind: &str,
    input: Value,
) -> Result<Value> {
    let body = session.request(
        "POST",
        TRANSFERS,
        Some(auth),
        Some(&json!({
            "request_id":request, "kind":kind, "input":input,
        })),
        200,
    )?;
    ok(&body)?;
    text(&body["data"], "id")?;
    expect_field(&body["data"], "domain_job_type", &json!("DATA_TRANSFER"))?;
    expect_field(&body["data"], "status", &json!("pending"))?;
    Ok(body["data"].clone())
}

fn owner_list(session: &TestSession, token: &str) -> Result<Value> {
    get_data(session, token, TRANSFERS)
}

fn verify_list(result: &Value, expected: &Value) -> Result<()> {
    expect_field(result, "total", &json!(1))?;
    let [item] = array(result, "items")? else { return Err("expected exactly one visible file task".into()) };
    expect_field(item, "id", &expected["id"])?;
    expect_field(item, "domain_job_type", &json!("DATA_TRANSFER"))?;
    expect_field(item, "requested_by", &expected["requested_by"])
}

pub(super) fn exercise_http(
    case: &Case,
    session: &TestSession,
    token: &str,
    vars: &[(&str, &str)],
) -> Result<HttpResponse> {
    let path = bind_template(&case.url, vars)?;
    let payload = if case.payload.is_empty() { None } else { Some(bind_template(&case.payload, vars)?) };
    let authorization = format!("Bearer {token}");
    let response = session.send(
        &case.method,
        &path,
        &[("Authorization", &authorization), ("Content-Type", "application/json")],
        payload.as_deref().map(str::as_bytes),
    )?;
    response.expect_status(&case.method, &path, case.expected_status)?;
    Ok(response)
}

pub(super) fn private_body(response: &HttpResponse) -> Result<Value> {
    let cache = response.headers.get("cache-control").and_then(|header| header.to_str().ok());
    ensure(cache == Some("private, no-store"), "file task response is cacheable")?;
    let body = response.json()?;
    ok(&body)?;
    expect_field(&body, "status", &json!(response.status))?;
    Ok(body)
}

fn submission(case: &Case, session: &TestSession, root: &str, admin: &str) -> Result<()> {
    if case.id == "TC_753" {
        customer(session, root, admin)?;
        let result = exercise(case, session, Some(admin), &[("transfer_request_id", REQUEST_ID)])?;
        ok(&result)?;
        let transfer = &result["data"];
        let id = text(transfer, "id")?;
        expect_field(transfer, "domain_job_type", &json!("DATA_TRANSFER"))?;
        let saved = get_data(session, admin, &format!("{TRANSFERS}/{id}"))?;
        return expect_field(&saved, "id", &transfer["id"]);
    }

    if case.id == "TC_2580" {
        let gate = Barrier::new(2);
        let (left, right) = std::thread::scope(|threads| {
            let submit = || {
                gate.wait();
                exercise(case, session, Some(admin), &[("transfer_request_id", REQUEST_ID)])
            };
            let left = threads.spawn(submit);
            let right = threads.spawn(submit);
            (left.join(), right.join())
        });
        let left = left.map_err(|_| "first concurrent transfer request panicked")??;
        let right = right.map_err(|_| "second concurrent transfer request panicked")??;
        ok(&left)?;
        ok(&right)?;
        let id = text(&left["data"], "id")?;
        expect_field(&right["data"], "id", &left["data"]["id"])?;
        verify_list(&owner_list(session, admin)?, &left["data"])?;
        let items = get_data(
            session,
            admin,
            &format!("/account/background-jobs/{id}/items?status=unprocessed&page=1&page_size=20"),
        )?;
        expect_field(&items, "total", &json!(1))?;
        let [item] = array(&items, "items")? else {
            return Err("expected one persisted transfer row".into());
        };
        return expect_field(item, "object_id", &json!(id));
    }

    if case.id == "TC_2579" {
        let role = create_role(session, admin, ROLE_NAME, CUSTOMER_PERMISSIONS, &[])?;
        let owner_a = "erp-it-transfer-owner-a";
        let owner_b = "erp-it-transfer-owner-b";
        let id_a = create_account(session, admin, owner_a, TEST_PASSWORD, &role)?;
        let id_b = create_account(session, admin, owner_b, TEST_PASSWORD, &role)?;
        let token_a = session.login(owner_a, TEST_PASSWORD)?;
        let token_b = session.login(owner_b, TEST_PASSWORD)?;
        let original = create_transfer(session, &token_a, REQUEST_ID, "customers", json!({}))?;
        let new = exercise(case, session, Some(&token_b), &[("transfer_request_id", REQUEST_ID)])?;
        ok(&new)?;
        ensure(
            text(&new["data"], "id")? != text(&original, "id")?,
            "different accounts received the same transfer",
        )?;
        expect_field(&original, "requested_by", &json!(id_a))?;
        expect_field(&new["data"], "requested_by", &json!(id_b))?;
        verify_list(&owner_list(session, &token_a)?, &original)?;
        return verify_list(&owner_list(session, &token_b)?, &new["data"]);
    }

    let original = create_transfer(session, admin, REQUEST_ID, "customers", json!({}))?;
    if case.id == "TC_751" {
        provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, CUSTOMER_PERMISSIONS, &[])?;
        let other = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
        create_transfer(session, &other, REQUEST_ID, "customers", json!({}))?;
        let ordinary = session.request("POST", "/admin/background-jobs", Some(admin), Some(&json!({
            "job_no":"ERP-IT-OTHER-JOB", "job_type":"batch", "request_id":"erp-it-transfer-other-job",
            "total_count":1, "items":[{"object_type":"sales_order","object_id":"erp-it-transfer-other-target"}],
        })), 200)?;
        ok(&ordinary)?;
        let body = private_body(&exercise_http(case, session, admin, &[])?)?;
        verify_list(&body["data"], &original)?;
        expect_field(&body["data"], "page", &json!(1))?;
        return expect_field(&body["data"], "page_size", &json!(20));
    }
    let response = exercise(case, session, Some(admin), &[("transfer_request_id", REQUEST_ID)])?;
    if case.id == "TC_754" {
        ok(&response)?;
        expect_field(&response["data"], "id", &original["id"])?;
    } else {
        failed(&response, "CONFLICT")?;
        let persisted = get_data(session, admin, &format!("{TRANSFERS}/{}", text(&original, "id")?))?;
        ensure(persisted == original, "rejected replacement changed the original transfer")?;
    }
    verify_list(&owner_list(session, admin)?, &original)
}

fn read_transfer(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let (kind, input, permissions) = if case.id == "TC_2585" {
        (
            "product_pool_excel",
            json!({"mode":"internal","query":{"q":"erp-it-private-query"}}),
            &["sellable_sku:list"][..],
        )
    } else {
        ("customers", json!({}), CUSTOMER_PERMISSIONS)
    };
    let job = create_transfer(session, admin, REQUEST_ID, kind, input)?;
    let id = text(&job, "id")?;
    let vars = [("transfer_id", id)];
    let viewer = if matches!(case.id.as_str(), "TC_2584" | "TC_2585") {
        provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, permissions, &[])?;
        session.login(TEST_ACCOUNT, TEST_PASSWORD)?
    } else {
        admin.to_owned()
    };
    let response = exercise_http(case, session, &viewer, &vars)?;
    match case.id.as_str() {
        "TC_759" => {
            let body = private_body(&response)?;
            for field in ["id", "status", "total_count", "processed_count"] {
                expect_field(&body["data"], field, &job[field])?;
            }
            Ok(())
        },
        "TC_760" | "TC_2585" => {
            let body = private_body(&response)?;
            let context = &body["data"];
            expect_field(context, "kind", &json!(kind))?;
            ensure(context["can_cancel"].is_boolean(), "missing can_cancel")?;
            expect_field(context, "can_recover", &json!(false))?;
            text(context, "resume_state")?;
            if case.id == "TC_2585" {
                expect_field(context, "context", &json!({"mode":"internal"}))
            } else {
                ensure(context["context"].is_object(), "expected a transfer context object")
            }
        },
        "TC_762" | "TC_764" | "TC_2584" => {
            let body = response.json()?;
            let code = match case.id.as_str() {
                "TC_762" => "INVALID_REQUEST",
                "TC_764" => "BUSINESS_RULE_BLOCKED",
                _ => "PERMISSION_DENIED",
            };
            failed(&body, code)?;
            expect_field(&body, "data", &Value::Null)?;
            let persisted = get_data(session, admin, &format!("{TRANSFERS}/{id}"))?;
            ensure(persisted == job, "rejected transfer operation changed the current job")
        },
        _ => unreachable!(),
    }
}

fn worker_result(case: &Case, session: &TestSession, root: &str, admin: &str) -> Result<()> {
    if case.id == "TC_2577" {
        let mut response = exercise(case, session, Some(admin), &[("transfer_request_id", REQUEST_ID)])?;
        ok(&response)?;
        let id = text(&response["data"], "id")?;
        ensure(session.tick_data_transfer()? == 1, "worker did not select the registered export")?;
        response = get_data(session, admin, &format!("{TRANSFERS}/{id}"))?;
        expect_field(&response, "status", &json!("failed"))?;
        let error = text(&response, "error_summary")?;
        return ensure(
            error.contains("结束日期不得早于开始日期"),
            &format!("expected an invalid date range failure, got {error}"),
        );
    }

    customer(session, root, admin)?;
    let (token, role) = if case.id == "TC_2597" {
        let (_, role) = provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, CUSTOMER_PERMISSIONS, &[])?;
        (session.login(TEST_ACCOUNT, TEST_PASSWORD)?, Some(role))
    } else {
        (admin.to_owned(), None)
    };
    let customers = get_data(session, &token, "/admin/customers?page=1&page_size=20")?;
    let expected_rows = array(&customers, "items")?;
    if case.id == "TC_763" {
        find(expected_rows, "legal_name", CUSTOMER_NAME)?;
    }
    let job = create_transfer(session, &token, REQUEST_ID, "customers", json!({}))?;
    let id = text(&job, "id")?;
    ensure(session.tick_data_transfer()? == 1, "worker did not select exactly one due file task")?;
    let completed = get_data(session, &token, &format!("{TRANSFERS}/{id}"))?;
    expect_field(&completed, "status", &json!("succeeded"))?;
    if let Some(role) = role {
        ok(&session.request(
            "PUT",
            &format!("/admin/roles/{role}"),
            Some(admin),
            Some(&json!({"permissions":[]})),
            200,
        )?)?;
        get_data(session, &token, "/account/profile")?;
        let body = exercise(case, session, Some(&token), &[("transfer_id", id)])?;
        failed(&body, "PERMISSION_DENIED")?;
        return expect_field(&body, "data", &Value::Null);
    }
    let body = private_body(&exercise_http(case, session, &token, &[("transfer_id", id)])?)?;
    let result = &body["data"];
    expect_field(result, "file_name", &json!("客户目录.csv"))?;
    ensure(text(result, "content_type")?.starts_with("text/csv"), "customer export must be CSV")?;
    expect_field(&result["metadata"], "kind", &json!("customers"))?;
    expect_field(&result["metadata"], "row_count", &json!(expected_rows.len()))?;
    expect_field(&result["metadata"], "completed_at", &completed["finished_at"])?;
    expect_field(&result["metadata"], "expires_at", &completed["result_expires_at"])?;
    let bytes = BASE64_STANDARD.decode(text(result, "content_base64")?)?;
    let mut csv = csv::Reader::from_reader(bytes.as_slice());
    ensure(
        csv.headers()?.iter().eq(["客户编号", "客户名称", "状态", "负责销售"]),
        "customer export columns differ",
    )?;
    let rows = csv.records().collect::<std::result::Result<Vec<_>, _>>()?;
    ensure(rows.len() == expected_rows.len(), "customer export row count differs from visible directory")?;
    for expected in expected_rows {
        let number = text(expected, "customer_no")?;
        let name = text(expected, "legal_name")?;
        ensure(
            rows.iter().any(|row| row.get(0) == Some(number) && row.get(1) == Some(name)),
            "customer export omitted a visible customer",
        )?;
    }
    Ok(())
}

fn rejection(case: &Case, session: &TestSession, root: &str, admin: &str) -> Result<()> {
    if case.id == "TC_2581" {
        let authorization = format!("Bearer {admin}");
        let mut oversized = br#"{"kind":"customers","request_id":"erp-it-oversize","input":{"q":""#.to_vec();
        oversized.resize(76 * 1024 * 1024 + 1, b'a');
        oversized.extend_from_slice(b"\"}}");
        let response = session.send_stream(
            "POST",
            TRANSFERS,
            &[("Authorization", &authorization), ("Content-Type", "application/json")],
            &mut oversized.as_slice(),
        )?;
        response.expect_status("POST", TRANSFERS, case.expected_status)?;
        return failed(&response.json()?, "REQUEST_BODY_UNAVAILABLE");
    }

    let state = if matches!(case.id.as_str(), "TC_2569" | "TC_2570") {
        Some(customer(session, root, admin)?)
    } else {
        None
    };
    let id = if let Some(customer) = &state { text(customer, "customer_id")? } else { "" };
    let token = if case.id == "TC_2575" {
        provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, &["admin:list"], &[])?;
        session.login(TEST_ACCOUNT, TEST_PASSWORD)?
    } else {
        admin.to_owned()
    };
    let body = exercise(
        case,
        session,
        Some(&token),
        &[("transfer_request_id", REQUEST_ID), ("customer_id", id), ("inquiry_xlsx_base64", "UEsDBA==")],
    )?;
    let (code, hint) = match case.id.as_str() {
        "TC_2559" => ("INVALID_REQUEST", Some("待我处理")),
        "TC_2560" => ("INVALID_REQUEST", Some("没有可导出的")),
        "TC_2569" => ("INVALID_REQUEST", Some("5 MiB")),
        "TC_2570" => ("INVALID_REQUEST", Some("重新选择")),
        "TC_2574" => ("PERMISSION_DENIED", Some("供应商门户")),
        "TC_2575" => ("PERMISSION_DENIED", None),
        _ => unreachable!(),
    };
    failed(&body, code)?;
    if let Some(hint) = hint {
        ensure(text(&body, "errorMessage")?.contains(hint), "unexpected file-transfer rejection message")?;
    }
    expect_field(&owner_list(session, &token)?, "total", &json!(0))
}
