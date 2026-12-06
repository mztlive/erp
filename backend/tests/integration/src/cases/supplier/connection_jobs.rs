//! Live supplier connection task registration, replay and activation checks.

use super::*;

const HEALTH_KEY: &str = "it-supplier-connection-command";
const CONNECTIONS: &str = "/admin/supplier-api-connections";

pub(super) fn health(case: &Case, session: &TestSession) -> Result<()> {
    let (setup, _, id) = super::callback_catalog::configured_source(session, "catalog")?;
    let connection = format!("{CONNECTIONS}/{id}");
    let command = format!("{connection}/commands");
    let original = json!({"idempotency_key":HEALTH_KEY,"action":"RUN_HEALTH_CHECK",
        "expected_version":1,"check_type":"CONNECTIVITY"});
    let prior = if matches!(case.id.as_str(), "TC_1346" | "TC_3160" | "TC_3161") {
        Some(setup.send(session, "POST", &command, Some(&original), 200)?)
    } else {
        None
    };
    let prior_id =
        prior.as_ref().map(|receipt| string(&receipt["data"], "job_id")).transpose()?.unwrap_or_default();
    let vars = [("connection_id", id.as_str()), ("operation_key", HEALTH_KEY), ("supplier_job_id", prior_id)];
    let result = response(case, session, Some(&setup.admin), &vars)?;
    let data = &result["data"];
    if case.id == "TC_3161" {
        error(&result, "CONFLICT", None)?;
        let replayed = setup.send(session, "POST", &command, Some(&original), 200)?;
        check(
            replayed["data"] == prior.as_ref().unwrap()["data"],
            "collision replaced the first health receipt",
        )?;
        return Ok(());
    }
    let job_id = string(data, "job_id")?;
    let job = if case.id == "TC_1346" {
        data.clone()
    } else {
        setup.send(session, "GET", &format!("{connection}/jobs/{job_id}"), None, 200)?["data"].clone()
    };
    expect_field(&job, "job_id", &json!(job_id))?;
    expect_field(&job, "status", &json!("pending"))?;
    expect_field(&job, "processed", &json!(0))?;
    string(&job, "job_no")?;
    if case.id == "TC_3160" {
        let prior = &prior.as_ref().unwrap()["data"];
        expect_field(data, "job_id", &prior["job_id"])?;
        expect_field(data, "operation_id", &prior["operation_id"])?;
    }
    Ok(())
}

pub(super) fn lifecycle(case: &Case, session: &TestSession) -> Result<()> {
    let mode = match case.id.as_str() {
        "TC_3156" => "healthy",
        "TC_3157" => "callbacks",
        _ => "catalog",
    };
    let (setup, _, id) = super::callback_catalog::configured_source(session, mode)?;
    let connection = format!("{CONNECTIONS}/{id}");
    if case.id == "TC_3159" {
        let earlier = setup.send(session, "GET", "/admin/background-jobs?page=1&page_size=10", None, 200)?;
        let observation = array(&earlier["data"], "items")?
            .iter()
            .find(|job| job["job_no"] == "IT-SUPPLIER-CATALOG-ORIGINAL" && job["domain_job_id"] == id)
            .ok_or("original completed catalog observation fixture job is missing")?;
        let job_id = string(observation, "id")?;
        let cancelled = setup.send(
            session,
            "POST",
            &format!("/admin/background-jobs/{job_id}/cancel"),
            Some(&json!({"version":observation["version"]})),
            200,
        )?;
        expect_field(&cancelled["data"], "status", &json!("cancelled"))?;
    }
    let before = setup.send(session, "GET", &connection, None, 200)?;
    let result = response(
        case,
        session,
        Some(&setup.admin),
        &[("connection_id", id.as_str()), ("operation_key", HEALTH_KEY)],
    )?;
    let after = setup.send(session, "GET", &connection, None, 200)?;
    match case.id.as_str() {
        "TC_3156" => {
            expect_field(&before["data"], "status", &json!("disabled"))?;
            expect_field(&after["data"], "status", &json!("active"))?;
            expect_field(&after["data"], "version", &result["data"]["connection_version"])?;
            let calls = session.supplier_fixture_status()?;
            expect_field(&calls, "callback_reads", &json!(1))?;
            expect_field(&calls, "place_calls", &json!(0))?;
        },
        "TC_3157" => {
            expect_field(&before["data"], "status", &json!("disabled"))?;
            error(&result, "BUSINESS_RULE_BLOCKED", None)?;
            expect_field(&after["data"], "status", &json!("disabled"))?;
            expect_field(&after["data"], "version", &before["data"]["version"])?;
            let calls = session.supplier_fixture_status()?;
            expect_field(&calls, "place_calls", &json!(0))?;
        },
        "TC_3158" => {
            expect_field(&before["data"], "status", &json!("active"))?;
            expect_field(&after["data"], "status", &json!("disabled"))?;
            expect_field(&after["data"], "version", &result["data"]["connection_version"])?;
            string(&result["data"], "audit_event_id")?;
        },
        "TC_3159" => {
            let id = string(&result["data"], "job_id")?;
            let job = setup.send(session, "GET", &format!("{connection}/jobs/{id}"), None, 200)?;
            expect_field(&job["data"], "job_id", &json!(id))?;
            check(
                matches!(job["data"]["status"].as_str(), Some("pending" | "running")),
                "new catalog sync should be active",
            )?;
        },
        _ => return Err(format!("unimplemented connection lifecycle case {}", case.id).into()),
    }
    Ok(())
}

pub(super) fn read_upstream_catalog(case: &Case, session: &TestSession) -> Result<()> {
    let (setup, _, id) = super::callback_catalog::configured_source(session, "catalog_variants")?;
    let response = response(case, session, Some(&setup.admin), &[("dangaoshushu_connection_id", &id)])?;
    expect_field(&response["data"], "page", &json!("1"))?;
    expect_field(&response["data"], "size", &json!("10"))?;
    let [item] = array(&response["data"], "items")? else {
        return Err("original upstream page expected one row".into());
    };
    expect_field(item, "id", &json!("product-1"))?;
    expect_field(&session.supplier_fixture_status()?, "callback_reads", &json!(1))
}
