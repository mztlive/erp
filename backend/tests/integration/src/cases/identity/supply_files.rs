use base64::prelude::{BASE64_STANDARD, Engine as _};

use super::exports;
use super::transfers::{DATA_TRANSFER_TRIALS, REQUEST_ID, TRANSFERS, create_transfer};
use super::*;
use crate::cases::commerce::fixtures::CommerceFixture;
use crate::cases::supplier::purchase_offering;

pub(super) fn definite(case: &Case, session: &TestSession) -> Result<()> {
    let _serial = DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|error| error.into_inner());
    let base = CommerceFixture::new(session)?;
    let sku = base.product()?;
    let offering =
        purchase_offering(session, &base.token, &base.account, text(&sku, "id")?, "20.00", "0.13")?;
    let id = text(&offering["offering"], "offering_id")?;
    let path = format!("/admin/supplier-offerings/{id}");
    let previous = get_data(session, &base.token, &path)?;
    let version = previous["availability_version"]
        .as_u64()
        .ok_or("offering omitted its actual availability version")?;
    let key = "it-personal-supply-availability-row";
    let job = if case.id == "TC_2572" {
        let vars = [("transfer_request_id", REQUEST_ID), ("offering_id", id), ("row_command_key", key)];
        let version_text = version.to_string();
        let mut all = vars.to_vec();
        all.push(("actual_availability_version", &version_text));
        let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &all)?)?;
        payload["input"]["rows"][0]["input"]["command"]["expected_version"] = json!(version);
        let response = session.request(
            &case.method,
            &case.url,
            Some(&base.token),
            Some(&payload),
            case.expected_status,
        )?;
        ok(&response)?;
        response["data"].clone()
    } else {
        create_transfer(
            session,
            &base.token,
            REQUEST_ID,
            "supply_batch",
            json!({
                "mode":"availability", "validate_only":false, "rows":[{"row_id":"row-1","input":{
                    "offering_id":id, "command":{"expected_version":version,"availability_status":"AVAILABLE",
                        "available_quantity":"8","change_reason":"集成测试可供更新","idempotency_key":key}
                }}]
            }),
        )?
    };
    let file = exports::result(session, &base.token, &job)?;
    let response: Value = serde_json::from_slice(&BASE64_STANDARD.decode(text(&file, "content_base64")?)?)?;
    let [row] = array(&response, "rows")? else {
        return Err("expected exactly one definitive supply transfer row".into());
    };
    expect_field(row, "row_id", &json!("row-1"))?;
    expect_field(row, "status", &json!("SUCCEEDED"))?;
    let controlled = get_data(session, &base.token, &path)?;
    expect_field(&controlled, "available_quantity", &json!("8"))?;
    expect_field(&controlled, "availability_version", &json!(version + 1))?;
    if case.id == "TC_2572" {
        return Ok(());
    }
    let job_id = text(&job, "id")?;
    let detail_path = format!("{TRANSFERS}/{job_id}");
    let before = get_data(session, &base.token, &detail_path)?;
    let rejected = exercise(case, session, Some(&base.token), &[("transfer_id", job_id)])?;
    failed(&rejected, "CONFLICT")?;
    ensure(
        text(&rejected, "errorMessage")?.contains("核对"),
        "completed batch conflict lacks a receipt-check instruction",
    )?;
    ensure(get_data(session, &base.token, &detail_path)? == before, "recovery rejection changed job state")?;
    ensure(
        get_data(session, &base.token, &path)? == controlled,
        "recovery rejection executed a second supply update",
    )
}
