use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{bind_template, expect_field};

use super::fixtures::{
    PAYMENT_TERM_CODE, PAYMENT_TERM_NAME, PDF, PRODUCT_NAME, SALES_PATH, SalesFixture, UNIT_CODE,
};
use super::{array, data_request, documented_request, request, text, version};

const ORDER: &str = "IT-SALES-ORDER";
const CHANGED_ORDER: &str = "IT-SALES-CHANGED-ORDER";
const KEY: &str = "it-sales-command";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SalesFixture::new(session)?;
    let vars = [
        ("order_no", ORDER),
        ("other_unique_sales_order_no", CHANGED_ORDER),
        ("idempotency_key", KEY),
        ("actor_user_id", fixture.base.account.as_str()),
        ("customer_id", fixture.base.customer_id.as_str()),
        ("payment_term_code", PAYMENT_TERM_CODE),
        ("payment_term_name", PAYMENT_TERM_NAME),
        ("settlement_party_id", fixture.company_id.as_str()),
        ("sku_name", PRODUCT_NAME),
        ("sku_id", text(&fixture.sku, "id")?),
        ("sku_revision_id", text(&fixture.sku, "current_revision_id")?),
        ("unit_code", UNIT_CODE),
        ("sales_evidence_asset_id", fixture.evidence_id.as_str()),
    ];
    if matches!(case.id.as_str(), "TC_1143" | "TC_1144" | "TC_1145" | "TC_2933" | "TC_2934") {
        return creation_case(case, &fixture, &vars);
    }
    let effective = matches!(case.id.as_str(), "TC_1134" | "TC_1135" | "TC_1136" | "TC_2928" | "TC_2929");
    let order =
        if effective { fixture.create_effective(ORDER, 2)? } else { fixture.create_draft(ORDER, 2)? };
    let id = text(&order, "id")?;
    let version_at_creation = version(&order)?;
    let mut vars = vars.to_vec();
    vars.push(("sales_order_id", id));
    match case.id.as_str() {
        "TC_1134" | "TC_1135" | "TC_1136" | "TC_2928" | "TC_2929" => {
            return delivery_case(case, &fixture, &order, &vars);
        },
        "TC_1146" => {
            let response = documented_request(session, case, &fixture.base.token, &vars)?;
            expect_field(&response["data"], "id", &json!(id))?;
            return expect_field(&response["data"], "version", &json!(version_at_creation));
        },
        "TC_1161" | "TC_2943" => {
            if case.id == "TC_2943" {
                let evidence = fixture.base.upload_pdf("other-order-evidence.pdf")?;
                fixture.base.request("POST", SALES_PATH, Some(&json!({
                    "order_no": CHANGED_ORDER, "business_type": "GOODS_SERVICE", "customer_id": fixture.base.customer_id,
                    "idempotency_key": "it-sales-other-evidence-order", "intent": "SAVE_DRAFT",
                    "evidence_file_asset_ids": [evidence], "draft": fixture.editable_draft(2),
                })))?;
                vars.insert(0, ("sales_evidence_asset_id", &evidence));
                let response = documented_request(session, case, &fixture.base.token, &vars)?;
                expect_field(&response, "code", &json!("NOT_FOUND"))?;
                return expect_field(&response, "data", &Value::Null);
            }
            let path = bind_template(&case.url, &vars)?;
            let token = format!("Bearer {}", fixture.base.token);
            let response = session.send(&case.method, &path, &[("authorization", &token)], None)?;
            response.expect_status(&case.method, &path, case.expected_status)?;
            if response.body != PDF
                || response.headers.get("content-type").and_then(|value| value.to_str().ok())
                    != Some("application/pdf")
            {
                return Err("sales evidence download differed from the uploaded PDF bytes or type".into());
            }
            return Ok(());
        },
        "TC_2932" => {
            let (_, outsider) = fixture.base.provision("it-other-sales-user", &["sales_order:detail"])?;
            let response = documented_request(session, case, &outsider, &vars)?;
            expect_field(&response, "code", &json!("NOT_FOUND"))?;
            return expect_field(&response, "data", &Value::Null);
        },
        _ => {},
    }
    if case.id == "TC_2938" {
        let path = "/admin/approval-processes/sales_order/versions";
        let versions = fixture.base.request("GET", path, None)?;
        let definition = versions
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["status"] == "PUBLISHED"))
            .ok_or("sales approval fixture has no published version to retire")?;
        fixture.base.request(
            "POST",
            &format!("/admin/approval-process-definitions/{}/retire", text(definition, "definition_id")?),
            Some(&json!({
                "expected_definition_lock_version": definition["definition_lock_version"].to_string(),
                "idempotency_key": "it-retire-sales-approval-before-submit",
            })),
        )?;
        let versions = fixture.base.request("GET", path, None)?;
        if versions.as_array().is_none_or(|rows| rows.iter().any(|row| row["status"] == "PUBLISHED")) {
            return Err("CSV_BLOCKED could not verify that no sales approval definition is published".into());
        }
    }
    if matches!(case.id.as_str(), "TC_2936" | "TC_2937") {
        fixture.base.request("PUT", &format!("{SALES_PATH}/{id}/working-copy"), Some(&json!({
            "version": version_at_creation, "customer_id": fixture.base.customer_id, "draft": fixture.editable_draft(3),
        })))?;
    }
    if matches!(case.id.as_str(), "TC_1152" | "TC_2940" | "TC_2941") {
        fixture.base.request(
            "POST",
            &format!("{SALES_PATH}/{id}/submit"),
            Some(&json!({
                "version": version_at_creation, "idempotency_key": "it-sales-submit-precondition",
                "customer_id": fixture.base.customer_id, "draft": fixture.editable_draft(2),
            })),
        )?;
    }
    if case.id == "TC_2941" {
        let pending = fixture.order(id)?;
        let draft = fixture.base.request(
            "POST",
            &format!("{SALES_PATH}/{id}/cancel-approval"),
            Some(&json!({
                "expected_version": version(&pending)?, "reason": "作废前保存新版草稿",
                "idempotency_key": "it-sales-withdraw-before-stale-void",
            })),
        )?;
        expect_field(&draft, "commercial_status", &json!("DRAFT"))?;
        if version(&draft)? <= version_at_creation {
            return Err("stale sales void fixture did not advance the order version".into());
        }
    }
    let withdrawal_task = if case.id == "TC_1152" {
        fixture.base.drain_resource_grants()?;
        let approver = fixture.configure_approval()?;
        let queue = data_request(
            session,
            "GET",
            &format!("/admin/work-items?scope=mine&work_item_type=DOCUMENT_APPROVAL&sales_order_ids={id}"),
            approver,
            None,
        )?;
        let [task] = array(&queue, "items")? else {
            return Err(format!("expected the approval work item before withdrawal, got {queue}").into());
        };
        Some((approver, text(task, "id")?.to_owned()))
    } else {
        None
    };
    let before = fixture.order(id)?;
    let current_version = version(&before)?;
    let record_version =
        if case.id == "TC_1147" { version(&before["working_copy"])? } else { current_version };
    let path = bind_template(&case.url, &vars)?;
    let payload = versioned_payload(
        case,
        &vars,
        &[
            ("record_version", record_version),
            ("expected_version", current_version),
            ("stale_version", version_at_creation),
        ],
    )?;
    if case.id == "TC_1150" {
        let submitted = request(session, &case.method, &path, &fixture.base.token, Some(&payload), 200)?;
        let result =
            request(session, &case.method, &path, &fixture.base.token, Some(&payload), case.expected_status)?;
        expect_field(&result, "data", &submitted["data"])?;
        return pending(&fixture.order(id)?, &fixture.evidence_id);
    }
    let response =
        request(session, &case.method, &path, &fixture.base.token, Some(&payload), case.expected_status)?;
    let after = fixture.order(id)?;
    match case.id.as_str() {
        "TC_1147" => {
            let data = &response["data"];
            let [line] = array(data, "lines")? else {
                return Err("expected one saved working-copy line".into());
            };
            let [persisted] = array(&after["working_copy"], "lines")? else {
                return Err("expected one persisted working-copy line".into());
            };
            for field in [
                "id",
                "sales_order_line_id",
                "sku_id",
                "sku_revision_id",
                "quantity",
                "unit_price_gross",
                "gross_amount",
                "sales_tax_rate",
                "base_unit_code",
            ] {
                expect_field(persisted, field, &line[field])?;
            }
            expect_field(line, "quantity", &json!("1"))?;
            expect_field(line, "sku_id", &fixture.sku["id"])?;
            expect_field(&after["working_copy"], "version", &data["version"])?;
            if version(data)? <= record_version {
                return Err("sales working-copy version did not advance".into());
            }
            Ok(())
        },
        "TC_1149" => {
            pending(&after, &fixture.evidence_id)?;
            expect_field(&after["submissions"][0], "id", &response["data"]["id"])
        },
        "TC_1152" => {
            expect_field(&response["data"], "id", &json!(id))?;
            expect_field(&response["data"], "commercial_status", &json!("DRAFT"))?;
            expect_field(&after["approval"]["instance"], "status", &json!("CANCELLED"))?;
            let (approver, task_id) = withdrawal_task.ok_or("missing approval work item")?;
            let task = data_request(session, "GET", &format!("/admin/work-items/{task_id}"), approver, None)?;
            expect_field(&task, "status", &json!("CLOSED"))?;
            expect_field(&task, "close_reason", &payload["reason"])
        },
        "TC_1154" => {
            expect_field(&response["data"], "commercial_status", &json!("VOIDED"))?;
            expect_field(&after, "commercial_status", &json!("VOIDED"))
        },
        "TC_1148" | "TC_1151" | "TC_1153" | "TC_1155" => {
            let field = if case.id == "TC_1153" { "expected_version" } else { "version" };
            expect_field(&response, "code", &json!("REQUEST_FIELD_INVALID"))?;
            text(&response["fieldErrors"], field)?;
            check_unchanged(&before, &after)
        },
        "TC_2936" | "TC_2937" | "TC_2938" | "TC_2939" | "TC_2940" | "TC_2941" => {
            expect_field(&response, "code", &json!("CONFLICT"))?;
            check_unchanged(&before, &after)
        },
        _ => Err(format!("unhandled sales-order case {}", case.id).into()),
    }
}

fn creation_case(case: &Case, fixture: &SalesFixture<'_>, vars: &[(&str, &str)]) -> Result<()> {
    let baseline = super::documented_case("sales_order", "TC_1143")?;
    if matches!(case.id.as_str(), "TC_2933" | "TC_2934") {
        fixture.configure_approval()?;
    }
    let original = if matches!(case.id.as_str(), "TC_2933" | "TC_2934") {
        Some(documented_request(fixture.base.session, &baseline, &fixture.base.token, vars)?["data"].clone())
    } else {
        None
    };
    let approver = if case.id == "TC_1144" { Some(fixture.configure_approval()?) } else { None };
    let response = documented_request(fixture.base.session, case, &fixture.base.token, vars)?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_1143" | "TC_2933" => {
            assert_new_draft(data, fixture)?;
            if let Some(original) = original.as_ref() {
                check_unchanged(original, data)?;
            }
        },
        "TC_1144" => {
            pending(data, &fixture.evidence_id)?;
            let instance = text(&data["approval"]["instance"], "id")?;
            let materials = super::data_request(
                fixture.base.session,
                "GET",
                &format!("/admin/approval-instances/{instance}/materials"),
                approver.ok_or("missing test approver")?,
                None,
            )?;
            let contains_evidence =
                materials.as_object().is_some() && materials.to_string().contains(&fixture.evidence_id);
            if !contains_evidence {
                return Err("frozen approval materials do not contain the sale evidence asset".into());
            }
        },
        "TC_1145" => {
            expect_field(&response, "code", &json!("REQUEST_FIELD_INVALID"))?;
            text(&response["fieldErrors"], "order_no")?;
        },
        "TC_2934" => {
            expect_field(&response, "code", &json!("CONFLICT"))?;
            let before = original.as_ref().ok_or("missing original sale")?;
            let after = fixture.order(text(before, "id")?)?;
            check_unchanged(before, &after)?;
        },
        _ => return Err("unknown sale creation case".into()),
    }
    let list = fixture.base.request("GET", &format!("{SALES_PATH}?page=1&page_size=10"), None)?;
    expect_field(&list, "total", &json!(u8::from(case.id != "TC_1145")))
}

fn assert_new_draft(order: &Value, fixture: &SalesFixture<'_>) -> Result<()> {
    expect_field(order, "commercial_status", &json!("DRAFT"))?;
    expect_field(order, "settlement_party_id", &json!(fixture.company_id))?;
    expect_field(order, "evidence_file_asset_ids", &json!([fixture.evidence_id]))?;
    expect_field(order, "submissions", &json!([]))?;
    let [line] = array(order, "lines")? else {
        return Err("expected one stable sales line".into());
    };
    text(line, "id")?;
    let [draft] = array(&order["working_copy"], "lines")? else {
        return Err("missing first working-copy line".into());
    };
    expect_field(draft, "sku_id", &fixture.sku["id"])?;
    expect_field(draft, "quantity", &json!("1"))
}

fn pending(order: &Value, evidence: &str) -> Result<()> {
    expect_field(order, "commercial_status", &json!("PENDING_REVIEW"))?;
    expect_field(order, "evidence_file_asset_ids", &json!([evidence]))?;
    let [_] = array(order, "submissions")? else {
        return Err("expected exactly one frozen sales submission".into());
    };
    text(&order["approval"]["instance"], "id")?;
    Ok(())
}

fn check_unchanged(before: &Value, after: &Value) -> Result<()> {
    for field in [
        "id",
        "version",
        "commercial_status",
        "working_copy",
        "lines",
        "evidence_file_asset_ids",
        "submissions",
        "approval",
    ] {
        expect_field(after, field, &before[field])?;
    }
    Ok(())
}

fn versioned_payload(case: &Case, variables: &[(&str, &str)], numbers: &[(&str, u64)]) -> Result<Value> {
    let mut source = case.payload.clone();
    for (key, value) in numbers {
        source = source.replace(&format!(r#""${{{key}}}""#), &value.to_string());
    }
    Ok(serde_json::from_str(&bind_template(&source, variables)?)?)
}

fn delivery_case(
    case: &Case,
    fixture: &SalesFixture<'_>,
    order: &Value,
    variables: &[(&str, &str)],
) -> Result<()> {
    let id = text(order, "id")?;
    let path = format!("{SALES_PATH}/{id}/delivery-arrangements");
    let initial = fixture.base.request("GET", &path, None)?;
    let [line] = array(&initial, "lines")? else {
        return Err("expected one adjustable sales line".into());
    };
    let line_id = text(line, "line_id")?;
    let initial_revision = text(&initial, "version")?;
    if case.id == "TC_1134" {
        let response = documented_request(fixture.base.session, case, &fixture.base.token, variables)?;
        expect_field(&response["data"], "version", &json!(initial_revision))?;
        let [current] = array(&response["data"], "lines")? else {
            return Err("expected one sales delivery arrangement line".into());
        };
        expect_field(current, "line_id", &json!(line_id))?;
        if current["quantity"].as_str().is_none_or(|value| value == "0") {
            return Err(
                format!("expected a positive adjustable quantity for sales delivery line {current}").into()
            );
        }
        return Ok(());
    }
    let mut vars = variables.to_vec();
    vars.extend([
        ("sales_order_line_id", line_id),
        ("arrangement_version", initial_revision),
        ("stale_arrangement_version", initial_revision),
    ]);
    let baseline = super::documented_case("sales_order", "TC_1135")?;
    if case.id == "TC_2928" {
        documented_request(fixture.base.session, &baseline, &fixture.base.token, &vars)?;
    }
    let before = fixture.base.request("GET", &path, None)?;
    let response = documented_request(fixture.base.session, case, &fixture.base.token, &vars)?;
    let after = fixture.base.request("GET", &path, None)?;
    match case.id.as_str() {
        "TC_1135" => {
            expect_field(&response, "data", &Value::Null)?;
            if text(&after, "version")? == initial_revision {
                return Err("arrangement version did not advance".into());
            }
            let requested: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
            let persisted = &after["lines"][0]["allocations"][0];
            for field in ["recipient", "phone", "region_code", "address", "quantity"] {
                expect_field(persisted, field, &requested["lines"][0]["allocations"][0][field])?;
            }
            expect_field(&fixture.order(id)?, "current_revision_id", &order["current_revision_id"])
        },
        "TC_1136" | "TC_2929" => {
            expect_field(&response, "code", &json!("REQUEST_FIELD_INVALID"))?;
            let field =
                if case.id == "TC_1136" { "expected_version" } else { "lines[0].allocations[0].quantity" };
            text(&response["fieldErrors"], field)?;
            if after != before {
                return Err("invalid delivery arrangement payload changed persisted data".into());
            }
            Ok(())
        },
        "TC_2928" => {
            expect_field(&response, "code", &json!("CONFLICT"))?;
            if after != before {
                return Err("stale delivery arrangement request changed persisted data".into());
            }
            Ok(())
        },
        _ => Err("unknown sales delivery arrangement case".into()),
    }
}
