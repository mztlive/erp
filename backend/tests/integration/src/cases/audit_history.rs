use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::baseline::AdminClient;

pub(super) fn cases() -> Vec<RegisteredCase> {
    [
        (
            "audit_logs",
            "TC_1780",
            "success=true，隔离环境预置 25 条未删除审计和 1 条已软删除审计，data.items 长度为20、data.total=25",
        ),
        (
            "audit_logs",
            "TC_1782",
            "success=true，预置同单号的 unknown 和 succeeded 事件及无结构化事件的历史记录，结果只含匹配的 unknown 事件，structured_event.resource_number_snapshot 和 result 正确",
        ),
        (
            "audit_logs",
            "TC_1783",
            "success=true，预置匹配的历史日志，其 actor_account、resource_type、success、created_at 来自原记录，响应无 structured_event 字段",
        ),
        (
            "audit_logs",
            "TC_1784",
            "success=true，预置成功与驳回结构化日志及非结构化失败日志，返回的每条均命中 success=false、structured_event.result=rejected 和资源类型",
        ),
        (
            "access_control",
            "TC_1598",
            "success=true，预置含不同 trace_id 与结果的事件，按追踪号或请求号命中且 result=success",
        ),
    ]
    .into_iter()
    .map(|(module, id, expected_contract)| RegisteredCase {
        module,
        id,
        expected_contract,
        handler: CaseHandler::Scenario(audit_history),
    })
    .collect()
}

fn audit_history(case: &Case, session: &TestSession) -> Result<()> {
    let admin = AdminClient::login(session)?;
    let scenario = match case.id.as_str() {
        "TC_1780" => "pagination",
        "TC_1598" => "trace_filter",
        "TC_1782" | "TC_1783" | "TC_1784" => "event_filters",
        _ => return Err(format!("unknown audit history case {}", case.id).into()),
    };
    let fixture = session
        .seed_audit_history(scenario)
        .map_err(|error| format!("CSV_BLOCKED {scenario} audit history fixture: {error}"))?;
    match case.id.as_str() {
        "TC_1780" => page(case, &admin, &fixture),
        "TC_1598" => trace(case, &admin, &fixture),
        _ => event(case, &admin, &fixture),
    }
}

fn page(case: &Case, admin: &AdminClient<'_>, fixture: &Value) -> Result<()> {
    let response = admin.exercise(case, &[])?;
    let first = &response["data"];
    expect_field(first, "total", &json!(25))?;
    let first_rows = array(first, "items")?;
    if first_rows.len() != 20 {
        return Err(format!("default audit page has {} rows, expected 20", first_rows.len()).into());
    }
    let second = admin.get("/admin/audit-logs?page=2")?;
    expect_field(&second, "total", &json!(25))?;
    let second_rows = array(&second, "items")?;
    if second_rows.len() != 5 {
        return Err(format!("second audit page has {} rows, expected 5", second_rows.len()).into());
    }
    let actual =
        first_rows.iter().chain(second_rows).map(|row| text(row, "id")).collect::<Result<BTreeSet<_>>>()?;
    let expected = array(fixture, "active_ids")?
        .iter()
        .map(|id| id.as_str().ok_or_else(|| "historical fixture audit ID is missing".into()))
        .collect::<Result<BTreeSet<_>>>()?;
    if actual.contains(text(fixture, "deleted_id")?) || actual.len() != 25 || actual != expected {
        return Err(format!("audit pages do not contain the 25 distinct active records: {actual:?}").into());
    }
    Ok(())
}

fn event(case: &Case, admin: &AdminClient<'_>, fixture: &Value) -> Result<()> {
    let legacy_account = text(fixture, "legacy_account")?;
    let number = text(fixture, "business_number")?;
    let encoded_number = number.replace('+', "%2B");
    let response = admin.exercise(
        case,
        &[("legacy_audit_account", legacy_account), ("audited_resource_number", &encoded_number)],
    )?;
    let data = &response["data"];
    expect_field(data, "total", &json!(1))?;
    let [item] = array(data, "items")? else {
        return Err(format!("expected one matching audit log, received {data}").into());
    };
    match case.id.as_str() {
        "TC_1782" => {
            expect_field(item, "id", &fixture["unknown_id"])?;
            expect_field(&item["structured_event"], "resource_number_snapshot", &json!(number))?;
            expect_field(&item["structured_event"], "result", &json!("unknown"))
        },
        "TC_1783" => {
            expect_field(item, "id", &fixture["legacy_id"])?;
            expect_field(item, "actor_account", &fixture["legacy_account"])?;
            expect_field(item, "resource_type", &json!("admin"))?;
            expect_field(item, "success", &fixture["legacy_success"])?;
            expect_field(item, "created_at", &fixture["legacy_created_at"])?;
            if item.get("structured_event").is_some() {
                return Err(format!("legacy audit unexpectedly included structured_event: {item}").into());
            }
            Ok(())
        },
        "TC_1784" => {
            expect_field(item, "id", &fixture["rejected_id"])?;
            expect_field(item, "success", &json!(false))?;
            expect_field(item, "resource_type", &json!("admin"))?;
            expect_field(&item["structured_event"], "result", &json!("rejected"))
        },
        _ => Err("unknown audit log filter case".into()),
    }
}

fn trace(case: &Case, admin: &AdminClient<'_>, fixture: &Value) -> Result<()> {
    let trace_id = text(fixture, "trace_id")?;
    let documented = admin.exercise(case, &[("trace_id", trace_id)]);
    let positive =
        admin.get(&format!("/admin/audit-events?trace_id={trace_id}&result=SUCCESS&page=1&page_size=10"))?;
    assert_matches(&positive, fixture)?;
    assert_matches(&documented?["data"], fixture)
}

fn assert_matches(data: &Value, fixture: &Value) -> Result<()> {
    expect_field(data, "total", &json!(2))?;
    expect_field(data, "page", &json!(1))?;
    expect_field(data, "page_size", &json!(10))?;
    let [first, second] = array(data, "items")? else {
        return Err(format!("expected two matches for the exact trace or request ID, got {data}").into());
    };
    for row in [first, second] {
        expect_field(row, "result", &json!("SUCCESS"))?;
    }
    let trace_match = text(fixture, "trace_match_id")?;
    let request_match = text(fixture, "request_match_id")?;
    let expected = BTreeSet::from([trace_match, request_match]);
    let actual = BTreeSet::from([text(first, "id")?, text(second, "id")?]);
    if actual != expected {
        return Err(
            format!("expected the exact trace and request matches {expected:?}, got {actual:?}").into()
        );
    }
    let request_item = if first["id"] == request_match { first } else { second };
    expect_field(request_item, "request_id", &fixture["trace_id"])
}

fn array<'a>(row: &'a Value, field: &str) -> Result<&'a [Value]> {
    row[field]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("audit result is missing array {field}: {row}").into())
}

fn text<'a>(row: &'a Value, field: &str) -> Result<&'a str> {
    row[field]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("audit result is missing {field}: {row}").into())
}
