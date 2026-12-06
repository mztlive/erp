use super::*;

const TASKS: &str = "/account/task-center";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    match case.id.as_str() {
        "TC_767" | "TC_2611" | "TC_2607" => list(case, session, &admin),
        "TC_769" | "TC_772" | "TC_2616" | "TC_2623" => detail(case, session, &admin),
        _ => Err(format!("unknown personal tasks scenario {}", case.id).into()),
    }
}

fn create_job(session: &TestSession, admin: &str, number: usize) -> Result<Value> {
    let body = session.request(
        "POST",
        "/admin/background-jobs",
        Some(admin),
        Some(&json!({
            "job_no":format!("ERP-IT-PERSONAL-TASK-{number}"),
            "job_type":"batch", "request_id":format!("erp-it-personal-task-{number}"), "total_count": 1,
            "items":[{"object_type":"sales_order","object_id":"00000000000040008000000000000021"}],
        })),
        200,
    )?;
    ok(&body)?;
    expect_field(&body["data"], "status", &json!("pending"))?;
    expect_field(&body["data"], "version", &json!(1))?;
    Ok(body["data"].clone())
}

fn task_detail(session: &TestSession, token: &str, id: &str) -> Result<Value> {
    get_data(session, token, &format!("{TASKS}/background_job/{id}"))
}

fn list(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let count = if case.id == "TC_2607" { 101 } else { 2 };
    let mut ids = Vec::with_capacity(count);
    for number in 0..count {
        let job = create_job(session, admin, number)?;
        ids.push(text(&job, "id")?.to_owned());
    }
    if case.id == "TC_767" {
        ok(&session.request(
            "POST",
            &format!("/account/background-jobs/{}/cancel", ids[0]),
            Some(admin),
            Some(&json!({"version":1})),
            200,
        )?)?;
    }
    let body = exercise(case, session, Some(admin), &[])?;
    ok(&body)?;
    let page = &body["data"];
    match case.id.as_str() {
        "TC_767" => {
            expect_field(page, "items", &json!([]))?;
            expect_field(page, "total", &json!(1))?;
            expect_field(page, "active_count", &json!(1))?;
            expect_field(page, "attention_count", &json!(0))
        },
        "TC_2611" => {
            expect_field(page, "items", &json!([]))?;
            expect_field(page, "total", &json!(count))?;
            expect_field(page, "page", &json!(99))
        },
        "TC_2607" => {
            expect_field(page, "page_size", &json!(100))?;
            expect_field(page, "total", &json!(count))?;
            let items = array(page, "items")?;
            ensure(items.len() == 100, "expected 100 tasks on the first page")?;
            let mut seen = std::collections::HashSet::new();
            for item in items {
                let id = text(item, "id")?;
                ensure(
                    ids.iter().any(|candidate| candidate == id) && seen.insert(id),
                    "unexpected or duplicate task",
                )?;
            }
            Ok(())
        },
        _ => unreachable!(),
    }
}

fn detail(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let job = create_job(session, admin, 0)?;
    let id = text(&job, "id")?;
    let vars = [("background_job_id", id), ("another_owner_task_id", id)];
    if matches!(case.id.as_str(), "TC_2616" | "TC_2623") {
        provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
        let another = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
        let before = task_detail(session, admin, id)?;
        let body = exercise(case, session, Some(&another), &vars)?;
        failed(&body, "NOT_FOUND")?;
        expect_field(&body, "data", &Value::Null)?;
        let after = task_detail(session, admin, id)?;
        expect_field(&after, "status", &json!("pending"))?;
        return ensure(before == after, "unauthorized request modified the owner's task");
    }
    let authorization = format!("Bearer {admin}");
    let rendered = bind_template(&case.url, &vars)?;
    let response = session.send(
        &case.method,
        &rendered,
        &[("Authorization", &authorization), ("Content-Type", "application/json")],
        (!case.payload.is_empty()).then_some(case.payload.as_bytes()),
    )?;
    response.expect_status(&case.method, &rendered, case.expected_status)?;
    let cache = response.headers.get("cache-control").and_then(|value| value.to_str().ok());
    let body = response.json()?;
    expect_field(&body, "status", &json!(case.expected_status))?;
    ok(&body)?;
    expect_field(&body["data"], "id", &json!(id))?;
    ensure(cache == Some("private, no-store"), "personal task response is cacheable")?;
    let view = &body["data"];
    if case.id == "TC_769" {
        expect_field(view, "source", &json!("background_job"))?;
        for field in ["status", "processed_count", "total_count", "failed_count", "success_count", "version"]
        {
            expect_field(view, field, &job[field])?;
        }
    } else {
        expect_field(view, "status", &json!("cancelled"))?;
        expect_field(view, "version", &json!(2))?;
        expect_field(&task_detail(session, admin, id)?, "status", &json!("cancelled"))?;
        let audits = audit_items(session, admin, "action=background_job.cancel&success=true")?;
        ensure(
            audits.iter().filter(|event| event["resource_id"] == id).count() == 1,
            "expected exactly one cancellation audit",
        )?;
    }
    Ok(())
}

pub(super) fn source_details(case: &Case, session: &TestSession) -> Result<()> {
    use crate::cases::commerce::contracts::archive_for_customer;
    use crate::cases::commerce::fixtures::CommerceFixture;
    use crate::cases::commerce::selection_flow::Book;

    if case.id == "TC_2612" {
        let base = CommerceFixture::new(session)?;
        base.settlement_company()?;
        let contract = archive_for_customer(&base)?;
        let all = get_data(session, &base.token, TASKS)?;
        let row = find(array(&all, "items")?, "source", "contract_import")?;
        let id = text(row, "id")?;
        let source = get_data(session, &base.token, &format!("/admin/contract-imports/{id}"))?;
        expect_field(&source, "status", &json!("succeeded"))?;
        expect_field(&source["result"], "id", &contract["id"])?;
        let response =
            approvals::private_response(case, session, &base.token, &[("contract_import_id", id)])?;
        let item = &response["data"];
        expect_field(item, "id", &json!(id))?;
        expect_field(item, "source", &json!("contract_import"))?;
        expect_field(item, "status", &source["status"])?;
        expect_field(item, "target_route", &json!(format!("/sales/contracts/{}", text(&contract, "id")?)))?;
        expect_field(item, "success_count", &json!(1))?;
        return expect_field(item, "business_effect_status", &json!("fully_applied"));
    }
    let book = Book::new(session)?;
    let code = format!("/sales/selection/{}", book.id);
    let before = get_data(session, &book.base.token, TASKS)?;
    let original = find(array(&before, "items")?, "target_route", &code)?;
    let id = text(original, "id")?;
    expect_field(original, "status", &json!("pending"))?;
    expect_field(original, "processed_count", &json!(0))?;
    let prepared = book.prepare()?;
    text(&prepared, "batch_id")?;
    let response =
        approvals::private_response(case, session, &book.base.token, &[("sales_selection_prepare_id", id)])?;
    let item = &response["data"];
    expect_field(item, "id", &json!(id))?;
    expect_field(item, "source", &json!("sales_selection_prepare"))?;
    expect_field(item, "status", &json!("succeeded"))?;
    expect_field(item, "target_route", &json!(code))?;
    expect_field(item, "processed_count", &item["total_count"])?;
    expect_field(item, "success_count", &item["total_count"])?;
    expect_field(item, "failed_count", &json!(0))
}

pub(super) fn mixed_sources(case: &Case, session: &TestSession) -> Result<()> {
    use crate::cases::commerce::selection_flow::Book;

    let book = Book::new(session)?;
    let root = &book.base.token;
    let code = format!("/sales/selection/{}", book.id);
    let seeded = get_data(session, root, TASKS)?;
    let prepare = find(array(&seeded, "items")?, "target_route", &code)?;
    let prepare_id = text(prepare, "id")?;
    let contract = pending_contract(&book.base)?;
    let first = create_job(session, root, 1)?;
    let mut expected =
        vec![prepare_id.to_owned(), text(&contract, "id")?.to_owned(), text(&first, "id")?.to_owned()];
    if case.id == "TC_2606" {
        let mut same_second = false;
        let mut previous = first;
        for number in 2..=5 {
            let job = create_job(session, root, number)?;
            expected.push(text(&job, "id")?.to_owned());
            if previous["created_at"] == job["created_at"] {
                same_second = true;
                break;
            }
            previous = job;
        }
        ensure(same_second, "could not establish an equal-second timestamp pair in the merged task list")?;
        std::thread::sleep(std::time::Duration::from_millis(1050));
        let latest = create_job(session, root, 6)?;
        ensure(
            latest["created_at"].as_u64() > previous["created_at"].as_u64(),
            "could not establish tasks at different times",
        )?;
        expected.push(text(&latest, "id")?.to_owned());
    } else {
        provision(
            session,
            root,
            "it-other-personal-task-owner",
            TEST_PASSWORD,
            &["background_job:create"],
            &[],
        )?;
        let outsider = session.login("it-other-personal-task-owner", TEST_PASSWORD)?;
        let foreign = create_job(session, &outsider, 9)?;
        let their = get_data(session, &outsider, TASKS)?;
        find(array(&their, "items")?, "id", text(&foreign, "id")?)?;
    }
    let response = approvals::private_response(case, session, root, &[])?;
    let data = &response["data"];
    expect_field(data, "total", &json!(expected.len()))?;
    expect_field(data, "page", &json!(1))?;
    expect_field(data, "page_size", &json!(20))?;
    let rows = array(data, "items")?;
    ensure(rows.len() == expected.len(), "merged task center lost a genuine owned task")?;
    for id in expected {
        find(rows, "id", &id)?;
    }
    for pair in rows.windows(2) {
        let newer = (pair[0]["created_at"].as_u64().ok_or("missing task timestamp")?, text(&pair[0], "id")?);
        let older = (pair[1]["created_at"].as_u64().ok_or("missing task timestamp")?, text(&pair[1], "id")?);
        ensure(newer > older, "merged task center did not sort timestamp then task ID in descending order")?;
    }
    Ok(())
}

fn pending_contract(base: &crate::cases::commerce::fixtures::CommerceFixture<'_>) -> Result<Value> {
    use crate::cases::commerce::fixtures::{Multipart, PDF};

    let mut upload = Multipart::default();
    upload.file("file", "personal-task-contract.pdf", "application/pdf", PDF);
    upload.text("command", &json!({"request_key":"it-personal-task-contract"}).to_string());
    let response = upload.send(base.session, "POST", "/admin/contracts/upload", &base.token)?;
    response.expect_status("POST", "/admin/contracts/upload", 200)?;
    let body = response.json()?;
    ok(&body)?;
    expect_field(&body["data"], "status", &json!("ready"))?;
    Ok(body["data"].clone())
}

pub(super) fn adoption(case: &Case, session: &TestSession) -> Result<()> {
    use crate::cases::commerce::selection_flow::Book;
    use crate::cases::supplier::adoption_batch_for_personal_tasks;

    let root = session.login_admin()?;
    let (connection, batch) = adoption_batch_for_personal_tasks(session, case.id == "TC_2613")?;
    if case.id == "TC_2613" {
        let source = get_data(
            session,
            &root,
            &format!("/admin/supplier-api-connections/{connection}/adoption-batches/{batch}"),
        )?;
        let rows = array(&source, "rows")?;
        ensure(!rows.is_empty(), "completed adoption fixture has no row results")?;
        let passed = rows.iter().filter(|row| row["status"] == "SUCCEEDED").count();
        ensure(passed == rows.len(), "all seeded adoption rows must finish successfully")?;
        let response =
            approvals::private_response(case, session, &root, &[("catalog_adoption_batch_id", &batch)])?;
        let item = &response["data"];
        expect_field(item, "id", &json!(batch))?;
        expect_field(item, "source", &json!("catalog_adoption_batch"))?;
        expect_field(item, "status", &json!("succeeded"))?;
        expect_field(item, "total_count", &json!(rows.len()))?;
        expect_field(item, "success_count", &json!(passed))?;
        return expect_field(&item["detail_meta"], "connection_id", &json!(connection));
    }
    let book = Book::new(session)?;
    let contract = pending_contract(&book.base)?;
    let job = create_job(session, &root, 1)?;
    let owner_page = get_data(session, &root, TASKS)?;
    let book_task =
        find(array(&owner_page, "items")?, "target_route", &format!("/sales/selection/{}", book.id))?;
    let actual = [
        ("background_job", text(&job, "id")?),
        ("contract_import", text(&contract, "id")?),
        ("catalog_adoption_batch", batch.as_str()),
        ("sales_selection_prepare", text(book_task, "id")?),
    ];
    provision(session, &root, "it-task-center-non-owner", TEST_PASSWORD, &["*:*"], &[])?;
    let non_owner = session.login("it-task-center-non-owner", TEST_PASSWORD)?;
    for (source, id) in actual {
        let original = get_data(session, &root, &format!("{TASKS}/{source}/{id}"))?;
        expect_field(&original, "source", &json!(source))?;
        expect_field(&original, "id", &json!(id))?;
        let denied = exercise(
            case,
            session,
            Some(&non_owner),
            &[("task_source", source), ("another_owner_task_id", id)],
        )?;
        failed(&denied, "NOT_FOUND")?;
        expect_field(&denied, "data", &Value::Null)?;
    }
    Ok(())
}

pub(super) fn checkpoints(case: &Case, session: &TestSession) -> Result<()> {
    use base64::prelude::{BASE64_STANDARD, Engine as _};

    use crate::cases::commerce::fixtures::CommerceFixture;
    use crate::cases::commerce::inquiry_flow::inquiry_workbook;

    let root = session.login_admin()?;
    if matches!(case.id.as_str(), "TC_775" | "TC_2620") {
        return partial_item_results(case, session, &root);
    }
    let (created, operation, expected_status, expected_code) = match case.id.as_str() {
        "TC_773" => (create_job(session, &root, 0)?, "advance_pending_job", "pending", "CONFLICT"),
        "TC_2618" => {
            (create_job(session, &root, 0)?, "complete_generic_success", "succeeded", "BUSINESS_RULE_BLOCKED")
        },
        "TC_2617" => {
            let base = CommerceFixture::new(session)?;
            base.product()?;
            let transfer = transfers::create_transfer(
                session,
                &root,
                "it-personal-running-inquiry-import",
                "inquiry_creation_preview",
                json!({
                    "file_name":"valid-new-inquiry.xlsx", "content_base64":BASE64_STANDARD.encode(inquiry_workbook()?),
                    "customer_id":base.customer_id,
                }),
            )?;
            (transfer, "claim_import", "running", "BUSINESS_RULE_BLOCKED")
        },
        id => return Err(format!("unexpected task checkpoint case {id}").into()),
    };
    let id = text(&created, "id")?;
    session.change_job_fixture(operation, id, text(&created, "requested_by")?)?;
    let before = task_detail(session, &root, id)?;
    expect_field(&before, "status", &json!(expected_status))?;
    expect_field(&before, "version", &json!(2))?;
    if case.id == "TC_2618" {
        expect_field(&before, "success_count", &json!(1))?;
        expect_field(&before, "processed_count", &json!(1))?;
    }
    let version = before["version"].to_string();
    let vars = [("background_job_id", id), ("actual_job_version", version.as_str())];
    let path = bind_template(&case.url, &vars)?;
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    if case.id != "TC_773" {
        payload["version"] = before["version"].clone();
    }
    let body = session.request(&case.method, &path, Some(&root), Some(&payload), case.expected_status)?;
    failed(&body, expected_code)?;
    expect_field(&body, "data", &Value::Null)?;
    if case.id == "TC_2617" {
        ensure(
            text(&body, "errorMessage")?.contains("等待"),
            "running import cancel error lacked a wait instruction",
        )?;
    }
    ensure(task_detail(session, &root, id)? == before, "rejected cancel command changed a genuine task")
}

fn partial_item_results(case: &Case, session: &TestSession, root: &str) -> Result<()> {
    let job = session.request("POST", "/admin/product-brands/import/jobs", Some(root), Some(&json!({
        "request_id":"a965508e-6820-448b-9b88-e74d210bfa0d", "file_name":"identity-brand-results.xlsx", "rows":[
            {"row_number":2,"name":"任务明细首个品牌","brand_code":"IT-PERSONAL-BRAND-2"},
            {"row_number":3,"name":"任务明细冲突品牌","brand_code":"IT-PERSONAL-BRAND-2"},
            {"row_number":4,"name":"任务明细等待品牌","brand_code":"IT-PERSONAL-BRAND-4"},
        ],
    })), 200)?;
    ok(&job)?;
    let id = text(&job["data"], "id")?;
    ensure(session.tick_brand_import_slice(2)? == 1, "brand worker did not claim the fixture")?;
    let task = task_detail(session, root, id)?;
    expect_field(&task, "processed_count", &json!(2))?;
    expect_field(&task, "success_count", &json!(1))?;
    expect_field(&task, "failed_count", &json!(1))?;
    let response = approvals::private_response(case, session, root, &[("background_job_id", id)])?;
    let data = &response["data"];
    expect_field(data, "total", &json!(1))?;
    let [row] = array(data, "items")? else {
        return Err("expected one matching row among failed, succeeded and unprocessed records".into());
    };
    let (row_no, status) = if case.id == "TC_775" { (3, json!("failed")) } else { (4, Value::Null) };
    expect_field(row, "source_row_no", &json!(row_no))?;
    expect_field(row, "status", &status)
}

pub(super) fn export_attention(case: &Case, session: &TestSession) -> Result<()> {
    use crate::cases::commerce::fixtures::CommerceFixture;

    let _guard = transfers::DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|e| e.into_inner());
    let base = CommerceFixture::new(session)?;
    let root = &base.token;
    let succeeded =
        transfers::create_transfer(session, root, "it-personal-export-done", "customers", json!({}))?;
    exports::result(session, root, &succeeded)?;
    let failed_export = transfers::create_transfer(
        session,
        root,
        "it-personal-export-attention",
        "profit_loss",
        json!({
            "from":"2026-11-30", "to":"2026-11-01", "period_basis":"sales_order_effective_date", "page_size":20,
        }),
    )?;
    ensure(session.tick_data_transfer()? == 1, "worker did not claim invalid fixture export")?;
    let failed_id = text(&failed_export, "id")?;
    let rejected = task_detail(session, root, failed_id)?;
    expect_field(&rejected, "status", &json!("failed"))?;
    expect_field(&rejected, "needs_attention", &json!(true))?;
    let running =
        transfers::create_transfer(session, root, "it-personal-export-running", "customers", json!({}))?;
    let running_id = text(&running, "id")?;
    session.change_job_fixture("claim_export", running_id, &base.account)?;
    let running = task_detail(session, root, running_id)?;
    expect_field(&running, "status", &json!("running"))?;
    expect_field(&running, "is_active", &json!(true))?;
    let complete = task_detail(session, root, text(&succeeded, "id")?)?;
    expect_field(&complete, "status", &json!("succeeded"))?;
    expect_field(&complete, "needs_attention", &json!(false))?;
    let all = get_data(session, root, TASKS)?;
    expect_field(&all, "total", &json!(3))?;
    let response = exercise(case, session, Some(root), &[])?;
    ok(&response)?;
    let data = &response["data"];
    expect_field(data, "total", &json!(1))?;
    expect_field(data, "active_count", &json!(1))?;
    expect_field(data, "attention_count", &json!(1))?;
    let [item] = array(data, "items")? else {
        return Err("expected one completed export needing attention".into());
    };
    expect_field(item, "id", &json!(failed_id))?;
    expect_field(item, "task_family", &json!("export"))?;
    expect_field(item, "status", &json!("failed"))?;
    expect_field(item, "is_active", &json!(false))
}
