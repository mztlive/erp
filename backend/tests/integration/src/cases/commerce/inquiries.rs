use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, bind_template, expect_field};

use super::fixtures::{CUSTOMER_NAME, CommerceFixture, PRODUCT_NAME, SKU_CODE, UNIT_CODE};
use super::{array, assert_empty_page, documented_request, request, text, version};

const CREATE_KEY: &str = "it-create-inquiry";
const LINE_ID: &str = "it-inquiry-line";
const NEW_DEADLINE: u64 = 1_797_200_000;

pub(super) fn missing_receipt(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let response =
        documented_request(session, case, &admin, &[("missing_command_key", "it-no-such-command")])?;
    expect_field(&response, "data", &Value::Null)?;
    let page =
        super::data_request(session, "GET", "/admin/sales-inquiries?page=1&page_size=10", &admin, None)?;
    assert_empty_page(&page, 10)
}

pub(super) fn template_products(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = CommerceFixture::new(session)?;
    let product = fixture.product()?;
    let sku_id = text(&product, "id")?;
    let response = documented_request(session, case, &fixture.token, &[("sku_id", sku_id)])?;
    let [result] = array(&response, "data")? else {
        return Err("expected one checked SKU".into());
    };
    expect_field(result, "sku_id", &json!(sku_id))?;
    expect_field(result, "sku_code", &json!(SKU_CODE))?;
    expect_field(result, "unit", &json!(UNIT_CODE))?;
    let mixed = json!({"sku_ids": [sku_id, ABSENT_FIXTURE_ID]});
    let response =
        request(session, &case.method, &case.url, &fixture.token, Some(&mixed), case.expected_status)?;
    let results = array(&response, "data")?;
    if results.len() != 2
        || results[0]["sku_id"] != sku_id
        || results[1]["sku_id"] != ABSENT_FIXTURE_ID
        || results[0] == results[1]
    {
        return Err(format!(
            "expected separate eligibility results preserving both requested SKU identities, got {results:?}"
        )
        .into());
    }
    Ok(())
}

pub(super) fn draft(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = CommerceFixture::new(session)?;
    let sku = fixture.product()?;
    let sku_id = text(&sku, "id")?;
    let revision = text(&sku, "current_revision_id")?;
    let vars = [
        ("customer_id", fixture.customer_id.as_str()),
        ("customer_name", CUSTOMER_NAME),
        ("sales_owner_user_id", fixture.account.as_str()),
        ("business_org_unit_id", fixture.org_id.as_str()),
        ("line_id", LINE_ID),
        ("sku_id", sku_id),
        ("sku_revision_id", revision),
        ("sku_no", SKU_CODE),
        ("product_name", PRODUCT_NAME),
        ("unit_code", UNIT_CODE),
        ("command_key", CREATE_KEY),
    ];
    let source = std::fs::read_to_string(
        crate::host::repo_root()?.join("docs/api-integration-cases/sales_inquiry.csv"),
    )?;
    let baseline = crate::catalog::parse("sales_inquiry", &source)?
        .into_iter()
        .find(|row| row.id == "TC_1076")
        .ok_or("missing TC_1076 creation fixture")?;
    let created = documented_request(session, &baseline, &fixture.token, &vars)?;
    let receipt = &created["data"];
    let id = text(receipt, "inquiry_id")?;
    let old_version = version(receipt)?;
    if matches!(case.id.as_str(), "TC_1080" | "TC_1105" | "TC_1109" | "TC_1113") {
        return procurement_round(case, &fixture, id, old_version);
    }
    let inquiry_path = format!("/admin/sales-inquiries/{id}");
    let detail = fixture.request("GET", &inquiry_path, None)?;
    let old_draft = &detail["draft"];
    let expect_draft = |value: &Value| -> Result<()> {
        let [line] = array(value, "lines")? else {
            return Err("expected one stable inquiry line".into());
        };
        for (field, expected) in [
            ("line_id", LINE_ID),
            ("sku_id", sku_id),
            ("sku_revision_id", revision),
            ("sku_code", SKU_CODE),
            ("quantity", "1"),
            ("unit_code", UNIT_CODE),
        ] {
            expect_field(line, field, &json!(expected))?;
        }
        let [allocation] = array(line, "allocations")? else {
            return Err("expected one allocation".into());
        };
        expect_field(allocation, "allocation_id", &json!("it-allocation-1"))?;
        expect_field(allocation, "quantity", &json!("1"))
    };
    match case.id.as_str() {
        "TC_1076" => {
            expect_field(receipt, "status", &json!("draft"))?;
            expect_field(receipt, "version", &json!(1))?;
            expect_field(receipt, "requirement_version", &json!(0))?;
            expect_field(receipt, "feedback_round", &json!(0))?;
            expect_field(receipt, "task_ids", &json!([]))?;
            expect_field(&detail, "customer_id", &json!(fixture.customer_id))?;
            expect_draft(old_draft)
        },
        "TC_1071" | "TC_2870" => {
            let response = documented_request(
                session,
                case,
                &fixture.token,
                &[
                    ("customer_id", &fixture.customer_id),
                    ("unmatched_inquiry_keyword", "it-no-matching-inquiry"),
                ],
            )?;
            let data = &response["data"];
            if case.id == "TC_2870" {
                return assert_empty_page(data, 10);
            }
            expect_field(data, "page", &json!(1))?;
            expect_field(data, "page_size", &json!(10))?;
            expect_field(data, "total", &json!(1))?;
            let [row] = array(data, "items")? else {
                return Err("expected one inquiry for this customer".into());
            };
            expect_field(row, "id", &json!(id))?;
            expect_field(row, "customer_id", &json!(fixture.customer_id))
        },
        "TC_1073" => {
            let response = documented_request(session, case, &fixture.token, &[("inquiry_id", id)])?;
            expect_field(&response["data"], "status", &json!("draft"))?;
            expect_draft(&response["data"]["draft"])
        },
        "TC_1103" => {
            let response = documented_request(session, case, &fixture.token, &[("command_key", CREATE_KEY)])?;
            expect_field(&response, "data", receipt)
        },
        "TC_2875" | "TC_2876" => {
            let response = documented_request(session, case, &fixture.token, &vars)?;
            if case.id == "TC_2875" {
                expect_field(&response, "data", receipt)?;
            } else {
                expect_field(&response, "code", &json!("CONFLICT"))?;
                if !text(&response, "errorMessage")?.contains("不同询价内容") {
                    return Err(
                        format!("expected original command key reuse diagnosis, got {response}").into()
                    );
                }
            }
            let list = fixture.request(
                "GET",
                &format!("/admin/sales-inquiries?page=1&page_size=10&customer_id={}", fixture.customer_id),
                None,
            )?;
            expect_field(&list, "total", &json!(1))?;
            let [row] = array(&list, "items")? else {
                return Err("expected only the original inquiry".into());
            };
            expect_field(row, "id", &json!(id))?;
            expect_field(row, "version", &json!(old_version))?;
            expect_field(row, "draft", old_draft)
        },
        "TC_1078" | "TC_1086" | "TC_2877" | "TC_2878" | "TC_2879" => {
            let version_string = old_version.to_string();
            let new_deadline = NEW_DEADLINE.to_string();
            let command_vars = [
                ("inquiry_id", id),
                ("expected_version", version_string.as_str()),
                ("stale_version", version_string.as_str()),
                ("new_inquiry_deadline_unix", new_deadline.as_str()),
                ("command_key", "it-mutate-inquiry"),
            ];
            let all_vars: Vec<_> = command_vars.into_iter().chain(vars).collect();
            let path = bind_template(&case.url, &all_vars)?;
            let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &all_vars)?)?;
            payload["expected_version"] = json!(old_version);
            if case.id == "TC_2877" {
                payload["deadline_at"] = json!(NEW_DEADLINE);
            }
            let before = if case.id == "TC_2879" {
                fixture.request(
                    "PUT",
                    &path,
                    Some(&json!({
                        "command_key": "it-save-inquiry-newer", "expected_version": old_version,
                        "data": old_draft, "deadline_at": NEW_DEADLINE,
                    })),
                )?;
                fixture.request("GET", &inquiry_path, None)?
            } else {
                detail
            };
            let result =
                request(session, &case.method, &path, &fixture.token, Some(&payload), case.expected_status)?;
            let after = fixture.request("GET", &inquiry_path, None)?;
            if case.expected_status >= 400 {
                let code = if case.id == "TC_2879" { "CONFLICT" } else { "REQUEST_FIELD_INVALID" };
                expect_field(&result, "code", &json!(code))?;
                if case.id == "TC_2878" {
                    text(&result["fieldErrors"], "deadline_at")?;
                }
                for field in ["version", "draft", "deadline_at", "status"] {
                    expect_field(&after, field, &before[field])?;
                }
                return Ok(());
            }
            let receipt = &result["data"];
            if version(receipt)? <= old_version {
                return Err("inquiry version did not advance".into());
            }
            expect_field(&after, "version", &receipt["version"])?;
            if case.id == "TC_1086" {
                expect_field(receipt, "status", &json!("closed"))?;
                expect_field(&after, "status", &json!("closed"))?;
                let event = array(&after, "events")?.last().ok_or("missing closure event")?;
                expect_field(event, "kind", &json!("closed"))?;
                expect_field(event, "reason", &payload["reason"])?;
            } else {
                expect_draft(&after["draft"])?;
            }
            if case.id == "TC_2877" {
                expect_field(&after, "deadline_at", &json!(NEW_DEADLINE))?;
            }
            Ok(())
        },
        _ => Err(format!("unknown inquiry scenario {}", case.id).into()),
    }
}

fn procurement_round(
    case: &Case,
    fixture: &CommerceFixture<'_>,
    inquiry_id: &str,
    draft_version: u64,
) -> Result<()> {
    const SUBMIT_KEY: &str = "it-submit-inquiry";
    fixture.request(
        "POST",
        "/admin/procurement-responsibility-rules",
        Some(&json!({
            "rule_type": "INQUIRY", "owner_user_ids": [fixture.account],
            "strategy": "ROUND_ROBIN", "status": "active",
        })),
    )?;
    let inquiry_path = format!("/admin/sales-inquiries/{inquiry_id}");
    let (method, path, payload) = if case.id == "TC_1080" {
        let path = bind_template(&case.url, &[("inquiry_id", inquiry_id)])?;
        let draft_version_text = draft_version.to_string();
        let mut payload: Value = serde_json::from_str(&bind_template(
            &case.payload,
            &[("command_key", SUBMIT_KEY), ("expected_version", &draft_version_text)],
        )?)?;
        payload["expected_version"] = json!(draft_version);
        (case.method.as_str(), path, payload)
    } else {
        (
            "POST",
            format!("{inquiry_path}/submit"),
            json!({"command_key": SUBMIT_KEY, "expected_version": draft_version, "reason": "提交完整询价"}),
        )
    };
    let submitted = fixture.request(method, &path, Some(&payload))?;
    expect_field(&submitted, "inquiry_id", &json!(inquiry_id))?;
    expect_field(&submitted, "status", &json!("procurement_processing"))?;
    expect_field(&submitted, "requirement_version", &json!(1))?;
    let submitted_version = version(&submitted)?;
    if submitted_version <= draft_version {
        return Err("submission did not advance inquiry version".into());
    }
    let [task] = array(&submitted, "task_ids")? else {
        return Err("expected exactly one procurement task for the configured buyer".into());
    };
    let task_id = task.as_str().ok_or("non-string procurement task ID")?;
    if case.id == "TC_1105" {
        let response = documented_request(
            fixture.session,
            case,
            &fixture.token,
            &[("inquiry_id", inquiry_id), ("command_key", SUBMIT_KEY)],
        )?;
        return expect_field(&response, "data", &submitted);
    }
    let procurement_path = format!("/admin/procurement-inquiries/{inquiry_id}?task_id={task_id}");
    let detail = if case.id == "TC_1109" {
        let response = documented_request(
            fixture.session,
            case,
            &fixture.token,
            &[("inquiry_id", inquiry_id), ("task_id", task_id)],
        )?;
        response["data"].clone()
    } else {
        fixture.request("GET", &procurement_path, None)?
    };
    expect_field(&detail, "id", &json!(inquiry_id))?;
    let [task] = array(&detail, "work_items")? else {
        return Err("expected one active task in the procurement detail".into());
    };
    expect_field(task, "id", &json!(task_id))?;
    expect_field(task, "owner_user_id", &json!(fixture.account))?;
    expect_field(task, "line_ids", &json!([LINE_ID]))?;
    if case.id == "TC_1113" {
        let task_version = version(task)?;
        let path = bind_template(&case.url, &[("inquiry_id", inquiry_id)])?;
        let submitted_version_text = submitted_version.to_string();
        let task_version_text = task_version.to_string();
        let mut payload: Value = serde_json::from_str(&bind_template(
            &case.payload,
            &[
                ("command_key", "it-request-inquiry-supplement"),
                ("expected_version", &submitted_version_text),
                ("task_id", task_id),
                ("work_item_version", &task_version_text),
            ],
        )?)?;
        payload["expected_version"] = json!(submitted_version);
        payload["task_version"] = json!(task_version);
        let response = fixture.request(&case.method, &path, Some(&payload))?;
        expect_field(&response, "status", &json!("awaiting_sales_supplement"))?;
        expect_field(&response, "task_ids", &json!([]))?;
        let current = fixture.request("GET", &inquiry_path, None)?;
        expect_field(&current, "version", &response["version"])?;
        expect_field(&current, "status", &response["status"])?;
        let event = array(&current, "events")?.last().ok_or("missing supplement event")?;
        expect_field(event, "reason", &payload["reason"])?;
    }
    Ok(())
}
