use std::thread;

use base64::prelude::{BASE64_STANDARD, Engine as _};

use super::transfers::{DATA_TRANSFER_TRIALS, REQUEST_ID, TRANSFERS, create_transfer};
use super::*;
use crate::cases::commerce::fixtures::CommerceFixture;
use crate::cases::supplier::purchase_offering;
use crate::spec::CaseHandler;

const ROW: &str = "it-unknown-supply-row";
const COMMAND: &str = "it-unknown-supply-command";

pub(super) fn cases() -> Vec<RegisteredCase> {
    [
        ("TC_761", "预置本人未过期批量办理任务且有待确认行，用外部服务替身返回原操作回执。解码 data.content_base64 可见该行已确认，业务提交次数不增加"),
        ("TC_2582", "在隔离进程用对象存储替身阻塞两次已准入的文件任务提交，随后发送第三次。code=RATE_LIMITED，Retry-After=1。"),
        ("TC_2593", "预置已结束的供给批量任务和原结果中状态为 UNKNOWN 的行。data.can_recover=true。"),
        ("TC_2595", "预置 OUTCOME_UNKNOWN 行，回执查询替身返回仍未确认。返回原结果内容及原未知状态，业务提交次数不增加。"),
        ("TC_2598", "由对象存储替身在文件读取和交付复验之间推进任务版本。success=false，code=CONFLICT，data=null。"),
    ]
    .into_iter()
    .map(|(id, expected_contract)| RegisteredCase {
        module: "personal_data_transfers",
        id,
        expected_contract,
        handler: CaseHandler::Scenario(run),
    })
    .collect()
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let _serial = DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|error| error.into_inner());
    match case.id.as_str() {
        "TC_2582" => third_transfer_rejected(case, session),
        "TC_2598" => result_version_changed(case, session),
        _ => unknown_receipt(case, session),
    }
}

fn third_transfer_rejected(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    expect_field(&get_data(session, &base.token, TRANSFERS)?, "total", &json!(0))?;
    session.change_transfer_storage_fixture(json!({"command":"arm_source_puts"}))?;
    let rejected_key = "it-guarded-transfer-rejected";
    let auth = format!("Bearer {}", base.token);
    let payload = bind_template(&case.payload, &[("transfer_request_id", rejected_key)])?;
    let admitted_keys = ["it-guarded-transfer-first", "it-guarded-transfer-second"];
    let submit = |key| -> Result<crate::client::HttpResponse> {
        let payload = bind_template(&case.payload, &[("transfer_request_id", key)])?;
        session.send(
            &case.method,
            &case.url,
            &[("authorization", &auth), ("content-type", "application/json")],
            Some(payload.as_bytes()),
        )
    };
    let admitted = thread::scope(|threads| -> Result<_> {
        let first = threads.spawn(|| submit(admitted_keys[0]));
        let second = threads.spawn(|| submit(admitted_keys[1]));
        let blocked = (|| {
            session.change_transfer_storage_fixture(json!({"command":"wait"}))?;
            expect_field(&get_data(session, &base.token, TRANSFERS)?, "total", &json!(0))?;
            let denied = session.send(
                &case.method,
                &case.url,
                &[("authorization", &auth), ("content-type", "application/json")],
                Some(payload.as_bytes()),
            )?;
            denied.expect_status(&case.method, &case.url, case.expected_status)?;
            ensure(
                denied.headers.get("retry-after").is_some_and(|header| header == "1"),
                "wrong Retry-After for transfer concurrency",
            )?;
            let body = denied.json()?;
            failed(&body, "RATE_LIMITED")?;
            expect_field(&body, "data", &Value::Null)
        })();
        let released = session.change_transfer_storage_fixture(json!({"command":"release"}));
        let first = first.join().map_err(|_| "first transfer request panicked")?;
        let second = second.join().map_err(|_| "second transfer request panicked")?;
        blocked?;
        released?;
        Ok([first?, second?])
    })?;
    let after = get_data(session, &base.token, TRANSFERS)?;
    let items = array(&after, "items")?;
    let mut committed = 0;
    for (key, transfer) in admitted_keys.into_iter().zip(admitted) {
        let body = transfer.json()?;
        match transfer.status {
            200 => {
                ok(&body)?;
                let job = find(items, "id", text(&body["data"], "id")?)?;
                expect_field(job, "request_id", &body["data"]["request_id"])?;
                committed += 1;
            },
            // Both reached the storage gate. Concurrent registration can still conflict after release.
            409 => {
                failed(&body, "CONFLICT")?;
            },
            status => return Err(format!("admitted transfer {key} ended with HTTP {status}: {body}").into()),
        }
    }
    ensure(committed > 0, "neither admitted transfer committed after release")?;
    expect_field(&after, "total", &json!(committed))
}

fn result_version_changed(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let job = create_transfer(session, &base.token, REQUEST_ID, "customers", json!({}))?;
    let first = super::exports::result(session, &base.token, &job)?;
    let id = text(&job, "id")?;
    let path = format!("{TRANSFERS}/{id}");
    let completed = get_data(session, &base.token, &path)?;
    session.change_transfer_storage_fixture(
        json!({"command":"arm_result_get","owner_id":base.account,"job_id":id}),
    )?;
    let result = thread::scope(|threads| -> Result<Value> {
        let request = threads.spawn(|| exercise(case, session, Some(&base.token), &[("transfer_id", id)]));
        let moved = (|| -> Result<()> {
            session.change_transfer_storage_fixture(json!({"command":"wait"}))?;
            session.change_data_transfer_fixture(&base.account, id, "bump_result_version")?;
            Ok(())
        })();
        let released = session.change_transfer_storage_fixture(json!({"command":"release"}));
        let response = request.join().map_err(|_| "transfer result request panicked")?;
        moved?;
        released?;
        response
    })?;
    failed(&result, "CONFLICT")?;
    expect_field(&result, "data", &Value::Null)?;
    let current = get_data(session, &base.token, &path)?;
    let version = completed["version"].as_u64().ok_or("missing produced result revision")?;
    expect_field(&current, "version", &json!(version + 1))?;
    expect_field(&current, "result_file_asset_id", &completed["result_file_asset_id"])?;
    expect_field(
        &get_data(session, &base.token, &format!("{path}/result"))?,
        "content_base64",
        &first["content_base64"],
    )
}

fn unknown_receipt(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let sku = base.product()?;
    let offering =
        purchase_offering(session, &base.token, &base.account, text(&sku, "id")?, "20.00", "0.13")?;
    let id = text(&offering["offering"], "offering_id")?;
    let offering_path = format!("/admin/supplier-offerings/{id}");
    let previous = get_data(session, &base.token, &offering_path)?;
    let mut input = json!({
        "mode":"availability", "validate_only":false, "rows":[{"row_id":ROW,"input":{
            "offering_id":id,"command":{"expected_version":previous["availability_version"],
                "availability_status":"AVAILABLE","available_quantity":"8",
                "change_reason":"文件任务回执集成测试","idempotency_key":COMMAND}
        }}]
    });
    let job = create_transfer(session, &base.token, REQUEST_ID, "supply_batch", input.clone())?;
    let job_id = text(&job, "id")?;
    if case.id == "TC_761" {
        input.as_object_mut().ok_or("batch command input is missing")?.remove("mode");
        let reply = base.request("POST", "/admin/supplier-offerings/batch/availability", Some(&input))?;
        expect_field(&reply["rows"][0], "status", &json!("SUCCEEDED"))?;
    }
    session.change_data_transfer_fixture(&base.account, job_id, "materialize_unknown_supply")?;
    let job_path = format!("{TRANSFERS}/{job_id}");
    let prior_job = get_data(session, &base.token, &job_path)?;
    ensure(prior_job["finished_at"].is_u64(), "unknown row task was not finalized")?;
    expect_field(&prior_job, "failed_count", &json!(1))?;
    let file_path = format!("{job_path}/result");
    let original = get_data(session, &base.token, &file_path)?;
    expect_field(&result_row(&original)?, "status", &json!("UNKNOWN"))?;
    let business_before = get_data(session, &base.token, &offering_path)?;
    let vars = [("transfer_id", job_id)];
    let response = exercise(case, session, Some(&base.token), &vars)?;
    ok(&response)?;
    match case.id.as_str() {
        "TC_761" => {
            let row = result_row(&response["data"])?;
            expect_field(&row, "status", &json!("SUCCEEDED"))?;
            expect_field(&business_before, "available_quantity", &json!("8"))?;
            let saved = get_data(session, &base.token, &file_path)?;
            expect_field(&saved, "content_base64", &response["data"]["content_base64"])?;
            let job = get_data(session, &base.token, &job_path)?;
            expect_field(&job, "success_count", &json!(1))?;
            expect_field(&job, "failed_count", &json!(0))?;
            let context = get_data(session, &base.token, &format!("{job_path}/context"))?;
            expect_field(&context, "can_recover", &json!(false))?;
        },
        "TC_2593" => expect_field(&response["data"], "can_recover", &json!(true))?,
        "TC_2595" => {
            expect_field(&response["data"], "content_base64", &original["content_base64"])?;
            expect_field(&result_row(&response["data"])?, "status", &json!("UNKNOWN"))?;
            expect_field(&get_data(session, &base.token, &job_path)?, "version", &prior_job["version"])?;
            expect_field(
                &get_data(session, &base.token, &file_path)?,
                "content_base64",
                &original["content_base64"],
            )?;
        },
        id => return Err(format!("unrecognized unknown receipt case {id}").into()),
    }
    let business_after = get_data(session, &base.token, &offering_path)?;
    for field in ["availability_status", "availability_version", "available_quantity"] {
        expect_field(&business_after, field, &business_before[field])?;
    }
    Ok(())
}

fn result_row(file: &Value) -> Result<Value> {
    let result: Value = serde_json::from_slice(&BASE64_STANDARD.decode(text(file, "content_base64")?)?)?;
    let [row] = array(&result, "rows")? else {
        return Err(format!("expected one original receipt row: {result}").into());
    };
    expect_field(row, "row_id", &json!(ROW))?;
    Ok(row.clone())
}
