use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{bind_template, expect_field};

use super::fixtures::{Multipart, PDF, SalesFixture};
use super::selection_flow::{rejection, single};
use super::{array, documented_case, documented_request, text};

const COSTS: &str = "/admin/cost-entries";
const SOURCE: &str = "IT-SALES-COST-SOURCE";
const FILE: &str = "pending-file:evidence";
const CREATE: &str = "it-sales-extra-cost";
const DAY: &str = "2026-11-20";

pub(super) fn manual(case: &Case, session: &TestSession) -> Result<()> {
    if matches!(case.id.as_str(), "TC_385" | "TC_389") {
        let admin = session.login_admin()?;
        let response = documented_request(session, case, &admin, &[])?;
        expect_field(&response, "code", &json!("REQUEST_FIELD_INVALID"))?;
        expect_field(&response, "data", &Value::Null)?;
        let costs = super::data_request(session, "GET", COSTS, &admin, None)?;
        return expect_field(&costs, "total", &json!(0));
    }
    let sales = SalesFixture::new(session)?;
    let sale = sales.create_effective("IT-MANUAL-COST-SALE", 1)?;
    let sale_id = text(&sale, "id")?;
    let second = if matches!(case.id.as_str(), "TC_2063" | "TC_2064") {
        Some(sales.create_effective("IT-MANUAL-COST-SECOND", 1)?)
    } else {
        None
    };
    let second_id = second.as_ref().map(|sale| text(sale, "id")).transpose()?.unwrap_or("unused");
    let evidence = sales.base.upload_pdf("manual-cost-evidence.pdf")?;
    let vars = [
        ("sales_order_id", sale_id),
        ("second_sales_order_id", second_id),
        ("cost_source_document_id", SOURCE),
        ("evidence_asset_id", evidence.as_str()),
    ];
    let base = &sales.base;
    let original_case = documented_case("cost", "TC_388")?;
    let creation = matches!(case.id.as_str(), "TC_388" | "TC_402" | "TC_2063" | "TC_2064");
    let original = if creation {
        None
    } else {
        Some(documented_request(session, &original_case, &base.token, &vars)?["data"].clone())
    };
    let original_id = original.as_ref().map(|cost| text(cost, "id")).transpose()?.unwrap_or("unused");
    let mut vars = vars.to_vec();
    vars.push(("cost_entry_id", original_id));
    let token = if case.id == "TC_2072" {
        base.provision("it-cost-sales-reader", &["sales_order:detail"])?.1
    } else {
        base.token.clone()
    };
    let response = documented_request(session, case, &token, &vars)?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_388" => {
            check_entry(data, sale_id)?;
            expect_field(single(&by_source(&sales)?, "items")?, "id", &data["id"])
        },
        "TC_386" => check_entry(single(data, "items")?, sale_id),
        "TC_390" => {
            expect_field(data, "id", &json!(original_id))?;
            check_entry(data, sale_id)
        },
        "TC_391" => {
            let row = single(data, "items")?;
            expect_field(row, "cost_entry_id", &json!(original_id))?;
            expect_field(row, "sales_order_id", &json!(sale_id))?;
            expect_field(row, "allocated_net_amount", &json!("20.00"))
        },
        "TC_387" | "TC_392" => rejection(&response, "QUERY_INVALID", "查询条件"),
        "TC_401" => {
            expect_field(&response, "code", &json!("CONFLICT"))?;
            let list = by_source(&sales)?;
            let first = single(&list, "items")?;
            expect_field(first, "id", &json!(original_id))?;
            check_entry(first, sale_id)
        },
        "TC_402" => {
            rejection(&response, "BUSINESS_RULE_BLOCKED", "商城消费成本范围已停用")?;
            expect_field(&by_source(&sales)?, "total", &json!(0))
        },
        "TC_2063" => {
            let rows = array(data, "allocations")?;
            if rows.len() != 2 {
                return Err(format!("expected two allocated sales, got {rows:?}").into());
            }
            for (id, net, residual) in [(sale_id, "10.01", true), (second_id, "9.99", false)] {
                let row =
                    rows.iter().find(|row| row["sales_order_id"] == id).ok_or("sales allocation absent")?;
                expect_field(row, "allocated_net_amount", &json!(net))?;
                expect_field(row, "rounding_residual_flag", &json!(residual))?;
            }
            expect_field(data, "net_amount", &json!("20.00"))?;
            expect_field(single(&by_source(&sales)?, "items")?, "id", &data["id"])
        },
        "TC_2064" => {
            rejection(&response, "BUSINESS_RULE_BLOCKED", "分配合计必须等于")?;
            expect_field(&by_source(&sales)?, "total", &json!(0))?;
            let allocations = base.request("GET", "/admin/cost-allocations?page=1&page_size=10", None)?;
            expect_field(&allocations, "total", &json!(0))
        },
        "TC_2072" => {
            expect_field(&response, "code", &json!("PERMISSION_DENIED"))?;
            expect_field(&response, "data", &Value::Null)
        },
        _ => Err(format!("unexpected manual cost case {}", case.id).into()),
    }
}

fn check_entry(row: &Value, sale: &str) -> Result<()> {
    text(row, "id")?;
    expect_field(row, "source_document_id", &json!(SOURCE))?;
    expect_field(row, "cost_stage", &json!("actual"))?;
    expect_field(row, "net_amount", &json!("20.00"))?;
    let allocation = single(row, "allocations")?;
    expect_field(allocation, "sales_order_id", &json!(sale))?;
    expect_field(allocation, "allocated_net_amount", &json!("20.00"))
}

fn by_source(sales: &SalesFixture<'_>) -> Result<Value> {
    sales.base.request(
        "GET",
        &format!("{COSTS}?source_document_id={SOURCE}&cost_stage=actual&page=1&page_size=10"),
        None,
    )
}

pub(super) fn extra(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let sale = sales.create_effective("IT-EXTRA-COST-SALE", 1)?;
    let sale_id = text(&sale, "id")?;
    let extra = format!("/admin/sales-orders/{sale_id}/extra-costs");
    let original = if matches!(
        case.id.as_str(),
        "TC_393" | "TC_396" | "TC_397" | "TC_404" | "TC_2065" | "TC_2066" | "TC_2068" | "TC_2069"
    ) {
        let (gross, tax) = if case.id == "TC_2069" { ("100.04", "0.13") } else { ("106.00", "0.06") };
        Some(send_fixture(&sales, &extra, register(gross, tax), 200)?)
    } else {
        None
    };
    let entry = original.as_ref().map(|data| text(data, "cost_entry_id")).transpose()?.unwrap_or("unused");
    let reductions = format!("{extra}/{entry}/reductions");
    let prior = match case.id.as_str() {
        "TC_2068" => {
            Some(send_fixture(&sales, &reductions, reduce("105.00", "it-extra-reduce-before-overflow"), 200)?)
        },
        "TC_2069" => Some(send_fixture(
            &sales,
            &reductions,
            reduce("100.03", "it-extra-first-rounding-reduction"),
            200,
        )?),
        "TC_393" => {
            Some(send_fixture(&sales, &reductions, reduce("1.00", "it-extra-reduce-before-list"), 200)?)
        },
        _ => None,
    };
    let before = sales.base.request("GET", &extra, None)?;
    let key = if matches!(case.id.as_str(), "TC_2065" | "TC_2066") {
        CREATE
    } else if case.id == "TC_2069" {
        "it-extra-second-rounding-reduction"
    } else {
        CREATE
    };
    let vars = [("sales_order_id", sale_id), ("cost_entry_id", entry), ("idempotency_key", key)];
    let result = if case.method == "GET" {
        documented_request(session, case, &sales.base.token, &vars)?
    } else {
        multipart_case(case, &sales, &vars)?
    };
    let after = sales.base.request("GET", &extra, None)?;
    if case.expected_status >= 400 {
        let (code, fragment) = match case.id.as_str() {
            "TC_395" | "TC_397" => ("INVALID_REQUEST", "操作信息"),
            "TC_403" | "TC_404" => ("INVALID_REQUEST", "费用凭证文件"),
            "TC_2066" => ("CONFLICT", ""),
            "TC_2067" => ("BUSINESS_RULE_BLOCKED", "不能晚于今天"),
            "TC_2068" => {
                expect_field(single(&before, "items")?, "remaining_gross_amount", &json!("1.00"))?;
                ("BUSINESS_RULE_BLOCKED", "剩余金额 1.00")
            },
            _ => return Err(format!("unexpected rejected extra expense case {}", case.id).into()),
        };
        rejection(&result, code, fragment)?;
        if before != after {
            return Err(
                format!("rejected extra cost command changed persisted state: {before} to {after}").into()
            );
        }
        return Ok(());
    }

    let data = &result["data"];
    let expense = single(&after, "items")?;
    expect_field(expense, "status", &json!("occurred"))?;
    text(expense, "evidence_attachment_id")?;
    match case.id.as_str() {
        "TC_393" => {
            expect_field(&result, "data", &after)?;
            expect_field(&after, "occurred_gross_total", &json!("105.00"))?;
            expect_field(
                single(expense, "reductions")?,
                "cost_entry_id",
                &prior.ok_or("missing initial reduction")?["cost_entry_id"],
            )
        },
        "TC_394" => {
            let id = text(data, "cost_entry_id")?;
            expect_field(data, "replayed", &json!(false))?;
            expect_field(expense, "id", &json!(id))?;
            expect_field(expense, "gross_amount", &json!("106.00"))
        },
        "TC_396" => {
            let id = text(data, "cost_entry_id")?;
            expect_field(expense, "id", &json!(entry))?;
            expect_field(single(expense, "reductions")?, "cost_entry_id", &json!(id))?;
            expect_field(expense, "remaining_gross_amount", &json!("105.00"))
        },
        "TC_2065" => {
            expect_field(data, "replayed", &json!(true))?;
            expect_field(data, "cost_entry_id", &json!(entry))?;
            expect_field(
                expense,
                "evidence_attachment_id",
                &single(&before, "items")?["evidence_attachment_id"],
            )?;
            expect_field(expense, "id", &json!(entry))
        },
        "TC_2069" => {
            expect_field(expense, "remaining_gross_amount", &json!("0.00"))?;
            expect_field(&after, "occurred_gross_total", &json!("0.00"))?;
            expect_field(expense, "reduced_gross_amount", &json!("100.04"))?;
            let ids = [
                prior
                    .as_ref()
                    .and_then(|row| row["cost_entry_id"].as_str())
                    .ok_or("first reducing cost fact absent")?,
                text(data, "cost_entry_id")?,
            ];
            let original = sales.base.request("GET", &format!("{COSTS}/{entry}"), None)?;
            let first = sales.base.request("GET", &format!("{COSTS}/{}", ids[0]), None)?;
            let second = sales.base.request("GET", &format!("{COSTS}/{}", ids[1]), None)?;
            for field in ["gross_amount", "net_amount", "tax_amount"] {
                let original = amount_cents(text(&original, field)?)?;
                let reduced = amount_cents(text(&first, field)?)? + amount_cents(text(&second, field)?)?;
                if reduced.abs() != original {
                    return Err(format!("the two reductions did not exactly offset {field}").into());
                }
            }
            Ok(())
        },
        _ => Err(format!("unexpected extra cost case {}", case.id).into()),
    }
}

fn register(gross: &str, tax: &str) -> Value {
    json!({"category":"logistics", "description":"第三方物流", "gross_amount":gross, "input_tax_rate":tax,
        "occurred_on":DAY, "evidence_attachment_id":FILE, "idempotency_key":CREATE})
}

fn reduce(gross: &str, key: &str) -> Value {
    json!({"description":"退回部分费用", "gross_amount":gross,
        "occurred_on":DAY, "evidence_attachment_id":FILE, "idempotency_key":key})
}

fn send_fixture(sales: &SalesFixture<'_>, path: &str, command: Value, status: u16) -> Result<Value> {
    let mut form = Multipart::default();
    form.text("command", &command.to_string());
    form.file(FILE, "test-evidence.pdf", "application/pdf", PDF);
    let result = send_form(sales, path, form, status)?;
    Ok(result["data"].clone())
}

fn multipart_case(case: &Case, sales: &SalesFixture<'_>, variables: &[(&str, &str)]) -> Result<Value> {
    let path = bind_template(&case.url, variables)?;
    let mut substitutions = variables.to_vec();
    substitutions.push(("pdf_fixture_path", "test-evidence.pdf"));
    let parts: Value = serde_json::from_str(&bind_template(&case.payload, &substitutions)?)?;
    let mut form = Multipart::default();
    for part in array(&parts, "multipart")? {
        let name = text(part, "name")?;
        if let Some(value) = part["value"].as_str() {
            form.text(name, value);
        } else {
            form.file(name, text(part, "filename")?, text(part, "content_type")?, PDF);
        }
    }
    send_form(sales, &path, form, case.expected_status)
}

fn send_form(sales: &SalesFixture<'_>, path: &str, form: Multipart, status: u16) -> Result<Value> {
    let result = form.send(sales.base.session, "POST", path, &sales.base.token)?;
    result.expect_status("POST", path, status)?;
    let result = result.json()?;
    expect_field(&result, "success", &json!(status < 400))?;
    Ok(result)
}

fn amount_cents(amount: &str) -> Result<i64> {
    let unsigned = amount.strip_prefix('-').unwrap_or(amount);
    let (units, cents) = unsigned.split_once('.').ok_or("money amount must use two decimal places")?;
    let value = units.parse::<i64>()? * 100 + cents.parse::<i64>()?;
    Ok(if amount.starts_with('-') { -value } else { value })
}

pub(super) fn report_adjustments(sales: &SalesFixture<'_>, sale: &str, with_reduction: bool) -> Result<()> {
    let path = format!("/admin/sales-orders/{sale}/extra-costs");
    let original = send_fixture(sales, &path, register("10.00", "0"), 200)?;
    if with_reduction {
        let id = text(&original, "cost_entry_id")?;
        send_fixture(
            sales,
            &format!("{path}/{id}/reductions"),
            reduce("2.00", "it-reporting-cost-reduction"),
            200,
        )?;
    }
    Ok(())
}
