use serde_json::{Value, json};

use super::{Admin, customer, empty, error, message_contains, number, text};
use crate::cases::commerce::fixtures::SalesFixture;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

const PERIOD: &str = "from=2026-01-01&to=2026-12-31";
const CURRENT: &str = "/admin/customer-quality/current";
const HISTORY: &str = "/admin/customer-quality/history";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    if matches!(
        case.id.as_str(),
        "TC_439" | "TC_441" | "TC_446" | "TC_450" | "TC_452" | "TC_2129" | "TC_2134"
    ) {
        return verify_business_history(case, session);
    }
    if matches!(case.id.as_str(), "TC_2130" | "TC_2135") {
        return verify_revoked_scope(case, session);
    }
    let admin = Admin::login(session)?;
    let vars = [
        ("quality_scope_version", "unused-version"),
        ("history_owner_user_id", ABSENT_FIXTURE_ID),
        ("owner_user_id", ABSENT_FIXTURE_ID),
    ];
    match case.id.as_str() {
        "TC_440" | "TC_444" | "TC_445" | "TC_449" => {
            error(&admin.case(case, &vars, &[])?, "QUERY_INVALID", None)
        },
        "TC_442" | "TC_443" | "TC_447" | "TC_448" | "TC_2131" | "TC_2132" | "TC_2136" | "TC_2137" => {
            let response = admin.case(case, &vars, &[])?;
            let fragment = match case.id.as_str() {
                "TC_442" | "TC_447" => "第一页",
                "TC_443" | "TC_448" => "20",
                "TC_2132" | "TC_2137" => "排序",
                _ => "日期",
            };
            error(&response, "INVALID_REQUEST", None)?;
            message_contains(&response, fragment)
        },
        "TC_451" | "TC_453" | "TC_454" => {
            let field = if case.id == "TC_453" { None } else { Some("from") };
            error(&admin.case(case, &vars, &[])?, "REQUEST_FIELD_INVALID", field)
        },
        "TC_2133" | "TC_2138" | "TC_2139" | "TC_2140" => verify_empty_business_history(case, &admin),
        _ => Err(format!("unmapped customer quality scenario {}", case.id).into()),
    }
}

fn verify_revoked_scope(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    sales.create_effective("IT-QUALITY-SCOPE-SALES", 2)?;
    let admin = Admin { session, token: sales.base.token.clone() };
    let (user, token) =
        sales.base.provision("it-quality-scoped-reader", &["customer:list", "sales_order:list"])?;
    let reader = Admin { session, token };
    let grant = json!([{"actions": ["list"], "terms": [{
        "scope_type": "organization", "target_dimension": "internal_org",
        "target_mode": "explicit", "scope_targets": [sales.base.org_id], "include_descendants": false
    }]}]);
    let scope = format!("/admin/person-data-scopes/{user}");
    set_person_scope(&admin, &scope, "customer", grant.clone())?;
    set_person_scope(&admin, &scope, "sales_order", grant)?;
    let historical = case.id == "TC_2135";
    let route = if historical { HISTORY } else { CURRENT };
    let first_path = format!("{route}?{PERIOD}&page=1&page_size=20");
    let first = reader.get(&first_path)?;
    report_row(&first, &sales, historical)?;
    let old = text(&first, "scopeVersion")?;
    set_person_scope(&admin, &scope, "sales_order", json!([]))?;
    let refreshed = reader.get(&first_path)?;
    expect_field(&refreshed["totals"], "orderCount", &json!(0))?;
    if text(&refreshed, "scopeVersion")? == old {
        return Err("revoking the sales scope did not change the report scope version".into());
    }
    let response = reader.case(case, &[("old_quality_scope_version", old)], &[])?;
    error(&response, "DATA_SCOPE_CHANGED", None)?;
    message_contains(&response, "第一页")?;
    expect_field(&response, "data", &Value::Null)
}

fn set_person_scope(admin: &Admin<'_>, path: &str, resource: &str, grants: Value) -> Result<()> {
    let previous = admin.get(path)?;
    admin.send(
        "PUT",
        path,
        &json!({
            "resource": resource, "actions": ["list"], "grants": grants,
            "expected_policy_version": previous["policy_version"], "replace_legacy": true
        }),
    )?;
    Ok(())
}

fn verify_business_history(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    sales.create_effective("IT-QUALITY-SALES", 2)?;
    let admin = Admin { session, token: sales.base.token.clone() };
    let historical = matches!(case.id.as_str(), "TC_439" | "TC_446" | "TC_452" | "TC_2134");
    let path = if historical { HISTORY } else { CURRENT };
    let first = admin.get(&format!("{path}?{PERIOD}&page=1&page_size=20"))?;
    let row = report_row(&first, &sales, historical)?;
    let scope_version = text(&first, "scopeVersion")?;
    match case.id.as_str() {
        "TC_439" => {
            let response = admin.case(case, &[], &[])?;
            let data = &response["data"];
            text(data, "scopeVersion")?;
            expect_field(data, "emptyReason", &Value::Null)?;
            directory_option(data, "attributionUserOptions", &sales.base.account)?;
            directory_option(data, "attributionOrgOptions", &sales.base.org_id)
        },
        "TC_441" => {
            let response = admin.case(case, &[], &[])?;
            let data = &response["data"];
            report_row(data, &sales, false)?;
            expect_field(data, "scopeVersion", &first["scopeVersion"])
        },
        "TC_446" => {
            let next_owner = change_customer_owner(&admin, &sales)?;
            let current = admin.get(&format!("/admin/customers/{}", sales.base.customer_id))?;
            let Some([owner]) = current["owners"].as_array().map(Vec::as_slice) else {
                return Err(format!("expected only the replacement customer owner: {current}").into());
            };
            expect_field(owner, "user_id", &json!(next_owner))?;
            let response = admin.case(case, &[], &[])?;
            let data = &response["data"];
            report_row(data, &sales, true)?;
            expect_field(data, "rows", &first["rows"])?;
            expect_field(data, "totals", &first["totals"])
        },
        "TC_450" | "TC_452" => {
            let response = admin.case(case, &[("quality_scope_version", scope_version)], &[])?;
            verify_quality_csv(&response["data"], row, &first["totals"], scope_version, historical)
        },
        "TC_2129" | "TC_2134" => {
            let response = admin.case(case, &[("quality_scope_version", scope_version)], &[])?;
            let data = &response["data"];
            expect_field(data, "scopeVersion", &first["scopeVersion"])?;
            expect_field(data, "totals", &first["totals"])?;
            expect_field(&data["rows"], "total", &first["rows"]["total"])?;
            expect_field(&data["rows"], "items", &json!([]))
        },
        _ => unreachable!(),
    }
}

pub(super) fn single_row(data: &Value) -> Result<&Value> {
    expect_field(&data["rows"], "total", &json!(1))?;
    let Some([row]) = data["rows"]["items"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected one report row for the fixture: {data}").into());
    };
    Ok(row)
}

fn report_row<'a>(data: &'a Value, sales: &SalesFixture<'_>, historical: bool) -> Result<&'a Value> {
    let row = single_row(data)?;
    if historical {
        expect_field(row, "kind", &json!("attribution_user"))?;
        expect_field(row, "attributionUserId", &json!(sales.base.account))?;
    } else {
        expect_field(row, "kind", &json!("customer"))?;
        expect_field(row, "customerId", &json!(sales.base.customer_id))?;
        expect_field(row, "ownerUserId", &json!(sales.base.account))?;
        expect_field(row, "ownerOrgUnitId", &json!(sales.base.org_id))?;
    }
    for record in [row, &data["totals"]] {
        expect_field(record, "orderCount", &json!(1))?;
        expect_field(record, "grossTotal", &json!("40.00"))?;
    }
    Ok(row)
}

fn directory_option(data: &Value, field: &str, id: &str) -> Result<()> {
    let choices = data[field].as_array().ok_or_else(|| format!("missing {field} options"))?;
    let option = choices
        .iter()
        .find(|option| option["value"] == id)
        .ok_or_else(|| format!("expected frozen identity {id} in {field}: {choices:?}"))?;
    text(option, "label")?;
    Ok(())
}

fn change_customer_owner(admin: &Admin<'_>, sales: &SalesFixture<'_>) -> Result<String> {
    let (next, _) = sales.base.provision("it-quality-next-owner", &["customer:detail"])?;
    let org = admin.get("/admin/org-units")?;
    admin.send(
        "POST",
        "/admin/org-units/change",
        &json!({
            "expected_version": org["version"], "idempotency_key": "it-quality-next-owner-org",
            "reason": "下一任负责人归属",
            "change": {"operation": "transfer_member", "user_id": next, "org_unit_id": sales.base.org_id}
        }),
    )?;
    let path = format!("/admin/customers/{}/assignments", sales.base.customer_id);
    let original = admin.get(&path)?;
    let assignment = super::one(&original, 20)?;
    admin.send(
        "POST",
        &path,
        &json!({
            "action": "assign", "user_id": next, "assignment_role": "OWNER",
            "valid_from": "2026-01-01", "change_reason": "新增接任负责人"
        }),
    )?;
    admin.send(
        "POST",
        &path,
        &json!({
            "action": "end", "assignment_id": assignment["id"], "version": assignment["version"],
            "valid_to": "2026-06-01", "change_reason": "结束旧负责人归属"
        }),
    )?;
    Ok(next)
}

pub(super) fn verify_quality_csv(
    data: &Value,
    row: &Value,
    totals: &Value,
    scope_version: &str,
    historical: bool,
) -> Result<()> {
    let csv = text(data, "csvContent")?;
    let mut reader = csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(csv.as_bytes());
    let records = reader.records().collect::<std::result::Result<Vec<_>, _>>()?;
    let header = if historical { "历史分组" } else { "客户" };
    let position = records
        .iter()
        .position(|record| record.get(0) == Some(header))
        .ok_or_else(|| format!("report CSV is missing its {header} header"))?;
    let rows = &records[position + 1..];
    expect_field(data, "rowCount", &json!(rows.len()))?;
    let [exported] = rows else {
        return Err(format!("expected one complete exported detail row: {rows:?}").into());
    };
    let heading = if historical { "首次生效归属销售" } else { "现任负责人" };
    let owner_column = records[position]
        .iter()
        .position(|value| value == heading)
        .ok_or_else(|| format!("report CSV is missing its {heading} column"))?;
    let owner = if historical { "attributionUserName" } else { "ownerUserName" };
    let identifier = if historical { "attributionUserId" } else { "ownerUserId" };
    let expected_owner = row[owner].as_str().unwrap_or(text(row, identifier)?);
    if exported.get(owner_column) != Some(expected_owner) {
        return Err(format!("expected exported owner {expected_owner:?}, got {exported:?}").into());
    }
    let count = number(totals, "orderCount")?.to_string();
    for (heading, expected) in [("含税总额", text(totals, "grossTotal")?), ("订单数", &count)] {
        let column = records[position]
            .iter()
            .position(|value| value == heading)
            .ok_or_else(|| format!("report CSV is missing its {heading} column"))?;
        if exported.get(column) != Some(expected) {
            return Err(format!("expected {heading}={expected}, got {exported:?}").into());
        }
    }
    if !records[..position]
        .iter()
        .any(|record| record.get(0) == Some("范围版本") && record.get(1) == Some(scope_version))
    {
        return Err("report CSV did not include its validated scope version".into());
    }
    Ok(())
}

fn verify_empty_business_history(case: &Case, admin: &Admin<'_>) -> Result<()> {
    customer::enroll_admin(admin)?;
    let customer = customer::create_profile(admin, false)?;
    let customer_id = text(&customer, "customer_id")?;
    let vars = [
        ("active_customer_without_sales_id", customer_id),
        ("unmatched_customer_keyword", "IT-CUSTOMER-WITHOUT-A-MATCH"),
    ];
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_2139" => verify_zero_orders(data, customer_id),
        "TC_2133" | "TC_2138" => {
            empty(&data["rows"])?;
            text(data, "emptyReason")?;
            number(&data["totals"], "orderCount")?;
            text(&data["totals"], "grossTotal")?;
            Ok(())
        },
        "TC_2140" => {
            expect_field(data, "attributionUserOptions", &json!([]))?;
            expect_field(data, "attributionOrgOptions", &json!([]))?;
            expect_field(data, "emptyReason", &json!("no_data"))
        },
        _ => unreachable!(),
    }
}

fn verify_zero_orders(data: &Value, customer_id: &str) -> Result<()> {
    text(data, "scopeVersion")?;
    expect_field(&data["rows"], "total", &json!(1))?;
    let Some([item]) = data["rows"]["items"].as_array().map(Vec::as_slice) else {
        return Err("expected one active customer without orders in quality report".into());
    };
    expect_field(item, "customerId", &json!(customer_id))?;
    for row in [item, &data["totals"]] {
        expect_field(row, "orderCount", &json!(0))?;
        expect_field(row, "grossTotal", &json!("0.00"))?;
    }
    Ok(())
}
