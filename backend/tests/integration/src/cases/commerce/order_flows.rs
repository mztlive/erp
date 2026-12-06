use serde_json::{Value, json};

use crate::cases::fulfillment::WarehouseShipment;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{bind_template, expect_field};

use super::contracts::{archive_for_customer, revise_archived};
use super::fixtures::{CommerceFixture, PRODUCT_NAME, SALES_PATH, SalesFixture, UNIT_CODE};
use super::selection_flow::{Book, field_error, rejection, single};
use super::{array, data_request, documented_request, request, text, version};

pub(super) fn read(case: &Case, session: &TestSession) -> Result<()> {
    if case.id == "TC_1139" {
        let base = CommerceFixture::new(session)?;
        let sku = base.product()?;
        let book = Book::with_sku(base, text(&sku, "id")?)?;
        let link = book.publish()?;
        let receipt = book.submit_saved(&link)?;
        let book_detail = book.detail()?;
        let proposal = text(&book_detail, "proposal_id")?;
        let response =
            documented_request(session, case, &book.base.token, &[("selection_proposal_id", proposal)])?;
        let basis = &response["data"];
        expect_field(basis, "customer_id", &json!(book.base.customer_id))?;
        expect_field(&basis["source"], "proposal_id", &json!(proposal))?;
        expect_field(&basis["source"], "proposal_no", &receipt["receipt"]["proposal_no"])?;
        let row = single(basis, "lines")?;
        expect_field(row, "sku_id", &sku["id"])?;
        expect_field(row, "sku_revision_id", &sku["current_revision_id"])?;
        expect_field(row, "quantity", &json!(2))?;
        return expect_field(row, "unit_price", &json!("20.00"));
    }
    let sales = SalesFixture::new(session)?;
    if case.id == "TC_2930" {
        for index in 0..11 {
            sales.create_draft(&format!("IT-SALES-PAGE-{index:02}"), 1)?;
        }
        let page = sales.base.request("GET", &format!("{SALES_PATH}?page=1&page_size=10"), None)?;
        let first = array(&page, "items")?;
        expect_field(&page, "total", &json!(11))?;
        if first.len() != 10 {
            return Err(format!("expected a full first sales list page, got {page}").into());
        }
        let scope = text(&page, "scope_version")?;
        let response =
            documented_request(session, case, &sales.base.token, &[("sales_scope_version", scope)])?;
        let second = &response["data"];
        expect_field(second, "total", &page["total"])?;
        expect_field(second, "scope_version", &json!(scope))?;
        expect_field(second, "page", &json!(2))?;
        let row = single(second, "items")?;
        text(row, "id")?;
        if first.iter().any(|item| item["id"] == row["id"]) {
            return Err("sales pagination repeated an order across pages".into());
        }
        return Ok(());
    }
    let source = sales.create_effective("IT-SALES-TIMELINE-SOURCE", 1)?;
    let id = text(&source, "id")?;
    let root = format!("{SALES_PATH}/{id}/timeline");
    let mut vars = vec![("sales_order_id", id)];
    let first = if case.id == "TC_2946" {
        Some(sales.base.request("GET", &format!("{root}?page_size=1"), None)?)
    } else {
        None
    };
    if let Some(first) = &first {
        vars.push(("sales_timeline_next_cursor", text(first, "next_cursor")?));
    }
    let response = documented_request(session, case, &sales.base.token, &vars)?;
    if case.id == "TC_1138" {
        return rejection(&response, "QUERY_INVALID", "查询条件");
    }
    let data = &response["data"];
    if let Some(first) = first {
        let previous = single(&first, "items")?;
        let next = single(data, "items")?;
        if previous["id"] == next["id"] || event_time(previous)? < event_time(next)? {
            return Err("sales timeline cursor repeated or reversed a historical event".into());
        }
    } else {
        let rows = array(data, "items")?;
        if rows.len() < 2 {
            return Err(
                format!("effective sales timeline did not include at least two events: {data}").into()
            );
        }
        for pair in rows.windows(2) {
            if event_time(&pair[0])? < event_time(&pair[1])? {
                return Err("sales timeline is not descending by event time".into());
            }
        }
        if !data.as_object().is_some_and(|fields| fields.contains_key("next_cursor")) {
            return Err("sales timeline omitted the cursor field".into());
        }
    }
    Ok(())
}

fn event_time(row: &Value) -> Result<u64> {
    text(row, "id")?;
    row["occurred_at"].as_u64().ok_or_else(|| format!("invalid sales timeline event {row}").into())
}

pub(super) fn contract(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let archived = archive_for_customer(&sales.base)?;
    let contract_id = text(&archived, "id")?;
    let initial_revision = text(&archived, "current_revision_id")?;
    let terms = single(&archived, "revisions")?;
    if case.id == "TC_2935" {
        sales.configure_approval()?;
        let response = documented_request(
            session,
            case,
            &sales.base.token,
            &[
                ("contract_id", contract_id),
                ("contract_revision_id", initial_revision),
                ("customer_id", &sales.base.customer_id),
                ("order_no", "IT-SALES-WITH-CONTRACT"),
                ("actor_user_id", &sales.base.account),
                ("idempotency_key", "it-sales-with-contract-key"),
                ("sku_id", text(&sales.sku, "id")?),
                ("sku_revision_id", text(&sales.sku, "current_revision_id")?),
                ("sku_name", PRODUCT_NAME),
                ("unit_code", UNIT_CODE),
            ],
        )?;
        let draft = &response["data"];
        expect_field(draft, "commercial_status", &json!("DRAFT"))?;
        expect_field(draft, "contract_id", &json!(contract_id))?;
        let frozen = &draft["working_copy"];
        expect_field(frozen, "contract_revision_id", &json!(initial_revision))?;
        for field in ["payment_term_code", "payment_term_name", "invoice_type", "tax_point"] {
            expect_field(frozen, field, &terms[field])?;
        }
        let after = sales.order(text(draft, "id")?)?;
        expect_field(&after["working_copy"], "contract_revision_id", &json!(initial_revision))?;
        return expect_field(&after, "contract_id", &json!(contract_id));
    }
    let mut draft = sales.editable_draft(1);
    for field in ["payment_term_code", "payment_term_name", "invoice_type", "tax_point"] {
        draft["no_contract_terms"][field] = terms[field].clone();
    }
    let source = sales.create_effective_with_draft("IT-SALES-LATER-CONTRACT", &draft)?;
    let id = text(&source, "id")?;
    let record_version = version(&source)?;
    let version_text = record_version.to_string();
    if case.id == "TC_2945" {
        let revised = revise_archived(&sales.base, &archived)?;
        let rows = array(&revised, "revisions")?;
        if rows.len() != 2 || rows[1]["id"] != initial_revision {
            return Err("contract history does not contain the replaced original revision".into());
        }
    }
    let vars = [
        ("sales_order_id", id),
        ("record_version", version_text.as_str()),
        ("contract_id", contract_id),
        ("contract_revision_id", initial_revision),
        ("stale_contract_revision_id", initial_revision),
    ];
    let result = versioned(case, &sales, &vars, record_version)?;
    let after = sales.order(id)?;
    match case.id.as_str() {
        "TC_1159" => {
            let check = &result["data"];
            text(check, "basis")?;
            expect_field(check, "matches", &json!(true))?;
            let rows = array(check, "items")?;
            if rows.len() != 3 {
                return Err(format!("expected 3 comparable contract terms, got {check}").into());
            }
            for item in rows {
                expect_field(item, "matches", &json!(true))?;
            }
        },
        "TC_1160" | "TC_2944" => rejection(&result, "QUERY_INVALID", "查询条件")?,
        "TC_1162" => {
            expect_field(&result["data"], "contract_id", &json!(contract_id))?;
            expect_field(&after, "contract_id", &json!(contract_id))?;
            if version(&after)? <= record_version {
                return Err("binding did not advance sales version".into());
            }
            return expect_field(&after, "current_revision_id", &source["current_revision_id"]);
        },
        "TC_1163" => field_error(&result, "version")?,
        "TC_2945" => expect_field(&result, "code", &json!("CONFLICT"))?,
        _ => return Err(format!("unhandled sales contract case {}", case.id).into()),
    }
    expect_field(&after, "contract_id", &Value::Null)?;
    expect_field(&after, "version", &source["version"])?;
    expect_field(&after, "current_revision_id", &source["current_revision_id"])
}

pub(super) fn handover(case: &Case, session: &TestSession) -> Result<()> {
    let stock = WarehouseShipment::new(session, "1")?;
    let sale = &stock.sales;
    let id = &stock.sale_id;
    let recipient = enroll(sale, "it-sales-handover-target")?;
    let other = enroll(sale, "it-sales-handover-other")?;
    if case.id == "TC_1158" {
        sale.base.request(
            "PUT",
            &format!("/admin/admins/{}", other.0),
            Some(&json!({"status":"suspended"})),
        )?;
        let result = documented_request(session, case, &sale.base.token, &[("sales_order_id", id)])?;
        let candidates = result["data"].as_array().ok_or("handover candidate list is not an array")?;
        if !candidates.iter().any(|row| row["user_id"] == recipient.0)
            || candidates.iter().any(|row| row["user_id"] == other.0)
        {
            return Err(format!("handover eligibility returned incorrect staff: {candidates:?}").into());
        }
        return Ok(());
    }
    stock.allocate("1")?;
    let deliveries = stock.deliveries()?;
    let shipment = text(single(&deliveries, "items")?, "id")?;
    stock.prepare_packing_quantity(shipment, "1")?;
    stock.post(shipment)?;
    sale.base.drain_resource_grants()?;
    let before = sale.order(id)?;
    let acceptance = acceptance_tasks(sale, id, &sale.base.token)?;
    let tasks = array(&acceptance, "items")?;
    let [task] = tasks else {
        return Err(format!("posted sale did not produce an open acceptance task: {acceptance}").into());
    };
    let task_id = text(task, "id")?;
    let original = version(&before)?;
    let old = original.to_string();
    let org = &sale.base.org_id;
    if case.id == "TC_2942" {
        let handover = sale.base.request("POST", &format!("{SALES_PATH}/{id}/handover"), Some(&json!({
            "expected_version":original, "target_owner_user_id":recipient.0, "target_business_org_unit_id":org,
            "reason":"转交给当前销售负责人", "idempotency_key":"it-handover-advances-before-stale",
        })))?;
        expect_field(&handover, "transferred_acceptance_task_ids", &json!([task_id]))?;
    }
    let owner = if case.id == "TC_2942" { &other.0 } else { &recipient.0 };
    let variables = [
        ("sales_order_id", id.as_str()),
        ("target_owner_user_id", owner.as_str()),
        ("target_business_org_unit_id", org.as_str()),
        ("expected_version", old.as_str()),
        ("stale_version", old.as_str()),
        ("idempotency_key", "it-sales-handover-target"),
    ];
    let current = sale.order(id)?;
    let response = versioned(case, sale, &variables, original)?;
    let stored = sale.order(id)?;
    if case.id == "TC_1156" {
        expect_field(&response["data"], "sales_owner_user_id", &json!(recipient.0))?;
        expect_field(&response["data"], "transferred_acceptance_task_ids", &json!([task_id]))?;
        expect_field(&stored, "owner_user_id", &json!(recipient.0))?;
    } else {
        if case.id == "TC_1157" {
            field_error(&response, "expected_version")?;
        } else {
            expect_field(&response, "code", &json!("CONFLICT"))?;
        }
        expect_field(&stored, "owner_user_id", &current["owner_user_id"])?;
        expect_field(&stored, "version", &current["version"])?;
    }
    if case.id != "TC_1157" {
        sale.base.drain_resource_grants()?;
        let waiting = acceptance_tasks(sale, id, &recipient.1)?;
        expect_field(single(&waiting, "items")?, "id", &json!(task_id))?;
    }
    Ok(())
}

fn acceptance_tasks(sale: &SalesFixture<'_>, id: &str, token: &str) -> Result<Value> {
    data_request(
        sale.base.session,
        "GET",
        &format!(
            "/admin/work-items?scope=mine&work_item_type=CUSTOMER_ACCEPTANCE_REGISTRATION&sales_order_ids={id}"
        ),
        token,
        None,
    )
}

fn enroll(sales: &SalesFixture<'_>, login: &str) -> Result<(String, String)> {
    let (user, token) = sales.base.provision(
        login,
        &[
            "sales_order:detail",
            "customer_acceptance:list",
            "customer_acceptance:detail",
            "customer_acceptance:create",
            "customer_acceptance:post",
            "work_item:list",
        ],
    )?;
    let scope = sales.base.request("GET", "/admin/org-units", None)?;
    sales.base.request("POST", "/admin/org-units/change", Some(&json!({
        "expected_version":scope["version"], "idempotency_key":format!("it-enroll-{login}"),
        "reason":"销售交接资格测试", "change":{"operation":"transfer_member","user_id":user,"org_unit_id":sales.base.org_id},
    })))?;
    Ok((user, token))
}

fn versioned(case: &Case, sales: &SalesFixture<'_>, vars: &[(&str, &str)], version: u64) -> Result<Value> {
    if case.payload.is_empty() {
        return documented_request(sales.base.session, case, &sales.base.token, vars);
    }
    let path = bind_template(&case.url, vars)?;
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, vars)?)?;
    for field in ["version", "expected_version"] {
        if payload.get(field).is_some() {
            payload[field] = json!(version);
        }
    }
    request(sales.base.session, &case.method, &path, &sales.base.token, Some(&payload), case.expected_status)
}
