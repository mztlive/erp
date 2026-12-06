use base64::prelude::{BASE64_STANDARD, Engine as _};

use super::exports::export;
use super::transfers::DATA_TRANSFER_TRIALS;
use super::*;
use crate::cases::commerce::fixtures::SalesFixture;
use crate::cases::commerce::profits::{backdate, qualify_covered};
use crate::cases::fulfillment::WarehouseShipment;

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let _serial = DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|error| error.into_inner());
    if case.id == "TC_2549" {
        return profit(case, session);
    }
    quality(case, session)
}

fn profit(case: &Case, session: &TestSession) -> Result<()> {
    let stock = WarehouseShipment::with_price_stock_and_tax(session, "1", "100.00", "1", "0")?;
    qualify_covered(&stock)?;
    backdate(&stock.sales, &stock.sale_id)?;
    let root = &stock.sales.base.token;
    let live = get_data(
        session,
        root,
        "/admin/actual-profit-loss?from=2026-11-01&to=2026-11-30&period_basis=sales_order_effective_date&page=1&page_size=20",
    )?;
    let row = report_row(&live)?;
    expect_field(row, "objectId", &json!(stock.sale_id))?;
    expect_field(row, "coverageState", &json!("COVERED"))?;
    for (field, expected) in [
        ("netSalesRevenue", "100.00"),
        ("actualProcurementCostNet", "70.00"),
        ("actualProfitLossNet", "30.00"),
    ] {
        expect_field(row, field, &json!(expected))?;
        expect_field(&live["totals"], field, &json!(expected))?;
    }
    let file = export(case, session, root, &[])?;
    let (header, detail) = report_csv(&file, "对象", ("数据范围", text(&live["scope"], "label")?))?;
    ensure(header.len() > 8 && detail.len() == header.len(), "profit export dropped report detail columns")?;
    for (index, field) in [
        (0, "identityLabel"),
        (4, "netSalesRevenue"),
        (5, "actualProcurementCostNet"),
        (8, "actualProfitLossNet"),
    ] {
        let expected = text(row, field)?;
        ensure(
            detail.get(index) == Some(expected),
            &format!("profit export column {index} differs from {field}={expected}: {detail:?}"),
        )?;
    }
    Ok(())
}

fn quality(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    sales.create_effective("IT-QUALITY-FILE-SALE", 2)?;
    let root = &sales.base.token;
    let owner = change_owner(&sales)?;
    let history = case.id == "TC_2551";
    let view = if history { "history" } else { "current" };
    let live = get_data(
        session,
        root,
        &format!("/admin/customer-quality/{view}?from=2026-01-01&to=2026-12-31&page=1&page_size=20"),
    )?;
    let row = report_row(&live)?;
    let (headline, heading, owner_field) = if history {
        expect_field(row, "attributionUserId", &json!(sales.base.account))?;
        ("历史分组", "首次生效归属销售", "attributionUserName")
    } else {
        expect_field(row, "customerId", &json!(sales.base.customer_id))?;
        ("客户", "现任负责人", "ownerUserName")
    };
    expect_field(row, "orderCount", &json!(1))?;
    expect_field(row, "grossTotal", &json!("40.00"))?;
    let file = export(case, session, root, &[])?;
    let (header, detail) = report_csv(&file, headline, ("范围版本", text(&live, "scopeVersion")?))?;
    for (column, value) in
        [(heading, text(row, owner_field)?), ("含税总额", text(row, "grossTotal")?), ("订单数", "1")]
    {
        let index = header
            .iter()
            .position(|h| h == column)
            .ok_or_else(|| format!("quality export lacks {column}"))?;
        ensure(
            detail.get(index) == Some(value),
            &format!("quality export does not match {column}={value}: {detail:?}"),
        )?;
    }
    if history { Ok(()) } else { expect_field(row, "ownerUserId", &json!(owner)) }
}

fn change_owner(sales: &SalesFixture<'_>) -> Result<String> {
    let base = &sales.base;
    let (owner, _) = base.provision("it-quality-export-current-owner", &["customer:detail"])?;
    organization::change(
        base.session,
        &base.token,
        "it-quality-export-assign-department",
        "文件用例现任归属变更",
        json!({
            "operation":"transfer_member", "user_id":owner, "org_unit_id":base.org_id,
        }),
    )?;
    let path = format!("/admin/customers/{}/assignments", base.customer_id);
    let original = base.request("GET", &path, None)?;
    let [old] = array(&original, "items")? else { return Err("expected one original customer owner".into()) };
    base.request("POST", &path, Some(&json!({
        "action":"assign", "user_id":owner, "assignment_role":"OWNER", "valid_from":"2026-01-01", "change_reason":"报表导出现任归属",
    })))?;
    base.request("POST", &path, Some(&json!({
        "action":"end", "assignment_id":old["id"], "version":old["version"], "valid_to":"2026-06-01", "change_reason":"保持销售历史冻结归属",
    })))?;
    let current = base.request("GET", &path, None)?;
    let rows = array(&current, "items")?;
    let next = find(rows, "user_id", &owner)?;
    expect_field(next, "assignment_role", &json!("OWNER"))?;
    expect_field(next, "valid_from", &json!("2026-01-01"))?;
    expect_field(next, "valid_to", &Value::Null)?;
    expect_field(find(rows, "id", text(old, "id")?)?, "valid_to", &json!("2026-06-01"))?;
    Ok(owner)
}

fn report_row(report: &Value) -> Result<&Value> {
    expect_field(&report["rows"], "total", &json!(1))?;
    let [row] = array(&report["rows"], "items")? else {
        return Err("expected one report row in the independent baseline read".into());
    };
    Ok(row)
}

fn report_csv(
    file: &Value,
    heading: &str,
    metadata: (&str, &str),
) -> Result<(csv::StringRecord, csv::StringRecord)> {
    ensure(
        text(file, "content_type")?.starts_with("text/csv"),
        "report output does not have a CSV media type",
    )?;
    ensure(text(file, "file_name")?.ends_with(".csv"), "report output filename is not CSV")?;
    let payload = BASE64_STANDARD.decode(text(file, "content_base64")?)?;
    let mut reader =
        csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(payload.as_slice());
    let records = reader.records().collect::<std::result::Result<Vec<_>, _>>()?;
    let at = records
        .iter()
        .position(|row| row.get(0) == Some(heading))
        .ok_or_else(|| format!("missing report header {heading}"))?;
    let [header, detail] = &records[at..] else {
        return Err("expected one exported business row after the report header".into());
    };
    let before_header = &records[..at];
    ensure(
        before_header.iter().any(|row| row.get(0) == Some(metadata.0) && row.get(1) == Some(metadata.1)),
        "file scope differs from the independent report read",
    )?;
    Ok((header.clone(), detail.clone()))
}
