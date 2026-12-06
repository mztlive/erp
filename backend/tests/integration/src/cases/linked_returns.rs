use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::commerce::fixtures::{CommerceFixture, SalesFixture};
use super::file_asset::seed_upload;
use super::finance::purchase_fixtures::{
    PendingPurchase, decision_body, open_approval_task, purchase_approver,
};
use super::fulfillment::receipts::ReceiptPurchase;
use super::fulfillment::supplier_direct::DirectShipment;
use super::fulfillment::{WarehouseShipment, post_delivery, prepare_delivery_packing};
use super::operations_input::{check_message, exercise, failure, render};
use super::supplier::purchase_offering;
use super::warehouse::WarehouseApi;

const RETURNS: &str = "/admin/sales-return-cases";
const PURCHASE_RETURNS: &str = "/admin/purchase-return-orders";
const DOCUMENT: &str = "sales_return_case";

pub fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, expected_contract)| RegisteredCase {
            module: "returns",
            id,
            expected_contract,
            handler: CaseHandler::Scenario(run),
        })
        .collect()
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    if case.id == "TC_969" {
        return complete_processed_return(case, session);
    }
    if case.id == "TC_2795" {
        return reject_custom_split_number(case, session);
    }
    let direct = matches!(case.id.as_str(), "TC_973" | "TC_979" | "TC_2783");
    let fixture = LinkedReturn::new(session, direct).map_err(|error| {
        format!("CSV_BLOCKED accepted shipment with persisted physical purchase origin: {error}")
    })?;
    if matches!(case.id.as_str(), "TC_954" | "TC_2779" | "TC_2780") {
        return batch(case, &fixture);
    }
    let base = &fixture.base;
    let route = if direct {
        "direct_to_supplier"
    } else if case.id == "TC_971" {
        "no_physical_return"
    } else {
        "company_warehouse"
    };
    let record=base.request("POST",RETURNS,Some(&json!({
        "sales_order_id":fixture.sale_id,"case_type":"return","reason":"采购链接退货测试",
        "discovered_at":1795132800_u64,"return_route":route,
        "acceptance_id":fixture.acceptance,"lines":[fixture.line_input()],"idempotency_key":"it-linked-return-create",
    }))).map_err(|error|format!("CSV_BLOCKED linked sales return draft prerequisite: {error}"))?;
    let id = text(&record, "id")?;
    expect_field(&record, "source_purchase_order_id", &json!(fixture.purchase_id))?;
    fixture.approve(id, &record["version"])?;
    let approved = fixture.detail(id)?;
    let line = text(single(&approved, "lines")?, "id")?;
    let mut fields = fixture.fields().to_vec();
    fields.extend([
        ("sales_return_case_id", id),
        ("sales_return_line_id", line),
        ("warehouse_id", &fixture.warehouse),
    ]);
    if direct {
        expect_field(&approved, "return_route", &json!("direct_to_supplier"))?;
        let task = fixture.task("PURCHASE_DIRECT_RETURN")?;
        fields.push(("direct_return_task_id", text(&task, "id")?));
        fields.push(("task_version", text(&task, "task_version")?));
        let original = fixture.purchase_return_listing()?;
        expect_field(&original, "total", &json!(0))?;
        let finance = fixture.funds_snapshot()?;
        let stock = fixture.stock_snapshot()?;
        let inbox = base.request("GET", "/account/notifications", None)?;
        if case.id == "TC_973" {
            expect_field(&fixture.accepted_fact()?, "returnable_quantity", &json!("0"))?;
        }
        let result = command(case, &fixture, &fields, &approved["version"])?;
        if case.id == "TC_2783" {
            failure(&result, "INVALID_REQUEST")?;
            check_message(&result, "退公司仓")?;
            same(
                &fixture.detail(id)?,
                &approved,
                "disallowed warehouse inspection changed the direct return",
            )?;
            return same(&fixture.stock_snapshot()?, &stock, "disallowed warehouse inspection changed stock");
        }
        expect_field(&result, "success", &json!(true))?;
        let task_after = base.request("GET", &format!("/admin/work-items/{}", text(&task, "id")?), None)?;
        if task_after["status"] == "OPEN" {
            return Err("supplier-side return command left its task open".into());
        }
        if case.id == "TC_973" {
            expect_field(&result["data"], "id", &json!(id))?;
            let persisted = fixture.detail(id)?;
            expect_field(&persisted, "status", &json!("rejected"))?;
            expect_field(
                &persisted,
                "procurement_return_reason",
                &json!("供应商未签收，需销售核实退回地址"),
            )?;
            let stored = fixture.purchase_return_listing()?;
            expect_field(&stored, "total", &json!(0))?;
            expect_field(&stored, "items", &original["items"])?;
            same(
                &stock,
                &fixture.stock_snapshot()?,
                "supplier-side return-to-sales created warehouse movements",
            )?;
            same(
                &finance,
                &fixture.funds_snapshot()?,
                "supplier-side return-to-sales changed receivable or payable amounts",
            )?;
            let after = base.request("GET", "/account/notifications", None)?;
            if after["unread_count"].as_u64().unwrap_or_default()
                <= inbox["unread_count"].as_u64().unwrap_or_default()
            {
                return Err("original sales operator did not receive the return notification".into());
            }
            let notified = after["items"].as_array().is_some_and(|items| {
                items.iter().any(|item| {
                    item["title"] == "采购异常退回售后处理单"
                        && item["href"] == format!("/sales/orders/{}?section=returns", fixture.sale_id)
                })
            });
            if !notified {
                return Err("the new notification did not reference the returned sales order".into());
            }
            expect_field(&fixture.accepted_fact()?, "returnable_quantity", &json!("1"))?;
            let path = format!("{RETURNS}/{id}");
            let updated = base.request(
                "PUT",
                &path,
                Some(&json!({
                    "expected_version":persisted["version"],"reason":"补充核对后的售后原因",
                })),
            )?;
            expect_field(&updated, "reason", &json!("补充核对后的售后原因"))?;
            let voided = base.request(
                "POST",
                &format!("{path}/void"),
                Some(&json!({
                    "expected_version":updated["version"],"reason":"销售确认关闭此售后草稿",
                    "idempotency_key":"it-void-returned-case",
                })),
            )?;
            expect_field(&voided, "status", &json!("voided"))?;
            return Ok(());
        }
        let page = fixture.purchase_return_listing()?;
        expect_field(&page, "total", &json!(1))?;
        let created = single(&page, "items")?;
        expect_field(created, "id", &result["data"])?;
        expect_field(created, "sales_return_case_id", &json!(id))?;
        expect_field(created, "purchase_order_id", &json!(fixture.purchase_id))?;
        open_approval_task(base.session, &fixture.reviewer, "purchase_return_order", text(created, "id")?)?;
        return Ok(());
    }

    if case.id == "TC_971" {
        expect_field(&approved, "status", &json!("pending_procurement"))?;
        expect_field(&fixture.purchase_return_listing()?, "total", &json!(0))?;
    } else {
        fixture.inspect(id, line, &approved["version"])?;
    }
    let current = fixture.detail(id)?;
    let result = command(case, &fixture, &fields, &current["version"])?;
    expect_field(&result, "success", &json!(true))?;
    let after = fixture.detail(id)?;
    match case.id.as_str() {
        "TC_965" => {
            expect_field(&result["data"], "id", &json!(id))?;
            expect_field(&fixture.purchase_return_listing()?, "total", &json!(0))?;
            expect_field(&after["lines"][0], "warehouse_id", &json!(fixture.warehouse))?;
        },
        "TC_971" => {
            expect_field(&result["data"], "id", &json!(id))?;
            expect_field(&after, "supplier_recovery_waived_note", &json!("双方确认豁免追偿"))?;
            if after["supplier_recovery_waived_at"].is_null() {
                return Err("waiving supplier recovery did not persist the waiver time".into());
            }
        },
        "TC_977" => {
            expect_field(&result, "data", &Value::Null)?;
            expect_field(&after, "source_purchase_order_id", &json!(fixture.purchase_id))?;
            let funds = fixture.funds_snapshot()?;
            expect_field(&funds["payable"][0], "source_document_id", &json!(fixture.purchase_id))?;
        },
        _ => return Err("unhandled linked sales return contract".into()),
    }
    Ok(())
}

fn complete_processed_return(case: &Case, session: &TestSession) -> Result<()> {
    let (stock, id, before) = processed_reshipment(session).map_err(|error| {
        format!("CSV_BLOCKED inspected return and customer-accepted replacements required for manual completion: {error}")
    })?;
    let base = &stock.sales.base;
    let fields = [
        ("sales_return_case_id", id.as_str()),
        ("idempotency_key", "it-complete-partially-received-reshipment"),
    ];
    let path = render(&case.url, &fields)?;
    let mut payload: Value = serde_json::from_str(&render(&case.payload, &fields)?)?;
    payload["expected_version"] = before["version"].clone();
    let result =
        session.request(&case.method, &path, Some(&base.token), Some(&payload), case.expected_status)?;
    expect_field(&result, "success", &json!(true))?;
    for view in [result["data"].clone(), stock.get(&format!("{RETURNS}/{id}"))?] {
        expect_field(&view, "id", &json!(id))?;
        expect_field(&view, "status", &json!("completed"))?;
        expect_field(&view, "completion_note", &payload["note"])?;
    }
    Ok(())
}

fn processed_reshipment(session: &TestSession) -> Result<(WarehouseShipment<'_>, String, Value)> {
    let stock = WarehouseShipment::with_price_and_stock(session, "2", "100.00", "4")?;
    let base = &stock.sales.base;
    stock.allocate("2")?;
    let deliveries = stock.deliveries()?;
    let delivery = text(single(&deliveries, "items")?, "id")?;
    stock.prepare_packing_quantity(delivery, "2")?;
    stock.post(delivery)?;
    let eligibility_path = format!("/admin/customer-acceptances/eligible?sales_order_id={}", stock.sale_id);
    let eligibility = stock.get(&eligibility_path)?;
    let original = single(single(&eligibility, "sales_lines")?, "fulfillment_facts")?;
    let original_fact = text(original, "fulfillment_line_id")?;
    accept_return_shipment(&stock, original_fact, "it-accept-original-for-manual-closure")?;
    let (reviewer_id, reviewer) = base.provision(
        "it-manual-return-reviewer",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:list",
            "work_item:detail",
            "sales_order:detail",
            "sales_return_case:detail",
        ],
    )?;
    base.publish_approval(DOCUMENT, &reviewer_id)?;
    let draft = base.request("POST", RETURNS, Some(&json!({
        "sales_order_id":stock.sale_id,"case_type":"return","resolution_mode":"reship",
        "reason":"客户退回一件并换发两件","discovered_at":1795132800_u64,"return_route":"company_warehouse",
        "lines":[{"sales_order_line_id":stock.line_id,"source_fulfillment_fact_type":"DELIVERY",
            "source_fulfillment_line_id":original_fact,"source_delivery_id":delivery,"requested_quantity":"2"}],
        "idempotency_key":"it-draft-manual-reship-closure",
    })))?;
    let id = text(&draft, "id")?.to_owned();
    approve_return(base, &reviewer, &id, &draft["version"])?;
    let path = format!("{RETURNS}/{id}");
    let approved = stock.get(&path)?;
    let line = text(single(&approved, "lines")?, "id")?;
    let inspected = base.request(
        "POST",
        &format!("{path}/warehouse-inspect"),
        Some(&json!({
            "expected_version":approved["version"],"warehouse_id":stock.warehouse,"expect_more_parcels":false,
            "idempotency_key":"it-final-short-inspection-for-closure","lines":[{"sales_return_line_id":line,
                "received_quantity":"1","restockable_quantity":"1","quality_result":"qualified"}],
        })),
    )?;
    let replacement = base.request("POST", &format!("{path}/reship"), Some(&json!({
        "expected_version":inspected["version"],"warehouse_id":stock.warehouse,"carrier":"测试承运商",
        "tracking_no":"IT-TRACK-MANUAL-RETURN-RESHIP","lines":[{"sales_return_line_id":line,"quantity":"2"}],
        "idempotency_key":"it-replace-full-return-quantity-for-closure",
    })))?;
    let replaced_line = single(&replacement, "lines")?;
    expect_field(replaced_line, "received_quantity", &json!("1"))?;
    expect_field(replaced_line, "reshipped_quantity", &json!("2"))?;
    let eligibility = stock.get(&eligibility_path)?;
    let replacement_facts = single(&eligibility, "sales_lines")?["fulfillment_facts"]
        .as_array()
        .ok_or("missing replacement eligibility")?;
    let replacement_fact = replacement_facts
        .iter()
        .find(|fact| fact["reship_return_case_id"] == id)
        .ok_or_else(|| format!("missing actual replacement shipment for the return: {eligibility}"))?;
    expect_field(replacement_fact, "eligible_quantity", &json!("2"))?;
    accept_return_shipment(
        &stock,
        text(replacement_fact, "fulfillment_line_id")?,
        "it-accept-reshipment-for-manual-closure",
    )?;
    let before = stock.get(&path)?;
    expect_field(&before, "status", &json!("processing"))?;
    Ok((stock, id, before))
}

fn accept_return_shipment(stock: &WarehouseShipment<'_>, fact: &str, key: &str) -> Result<()> {
    let base = &stock.sales.base;
    let evidence = seed_upload(base.session, &base.token, &format!("{key}.pdf"), "application/pdf", true)?;
    let current = stock.sales.order(&stock.sale_id)?;
    let accepted = base.request("POST", "/admin/customer-acceptances/commit", Some(&json!({
        "sales_order_id":stock.sale_id,"expected_sales_order_version":current["version"],"accepted_at":1796000100_u64,
        "evidence_attachment_id":evidence["id"],"idempotency_key":key,
        "lines":[{"sales_order_line_id":stock.line_id,"accepted_quantity":"2",
            "allocations":[{"fulfillment_line_id":fact,"fulfillment_fact_type":"DELIVERY","allocated_quantity":"2"}]}],
    })))?;
    expect_field(&accepted["acceptance"], "status", &json!("POSTED"))
}

fn reject_custom_split_number(case: &Case, session: &TestSession) -> Result<()> {
    let (sales, sale, delivery, lines) = split_return_sources(session).map_err(|error| {
        format!("CSV_BLOCKED two received purchases on one accepted outbound delivery: {error}")
    })?;
    let base = &sales.base;
    let sale_id = text(&sale, "id")?;
    let [(first_line, first_fact), (second_line, second_fact)] = &lines;
    let first_purchase = text(first_fact, "source_purchase_order_id")?;
    let second_purchase = text(second_fact, "source_purchase_order_id")?;
    if first_purchase == second_purchase {
        return Err("CSV_BLOCKED both fulfilled lines resolve to the same source purchase".into());
    }
    let path = format!("{RETURNS}?sales_order_id={sale_id}");
    let eligibility_path = format!("/admin/customer-acceptances/eligible?sales_order_id={sale_id}");
    let before = base.request("GET", &path, None)?;
    expect_field(&before, "total", &json!(0))?;
    let facts_before = base.request("GET", &eligibility_path, None)?;
    let fields = [
        ("sales_order_id", sale_id),
        ("sales_order_line_id", first_line),
        ("second_sales_order_line_id", second_line),
        ("fulfillment_fact_type", "DELIVERY"),
        ("fulfillment_line_id", text(first_fact, "fulfillment_line_id")?),
        ("second_fulfillment_line_id", text(second_fact, "fulfillment_line_id")?),
        ("delivery_id", delivery.as_str()),
        ("purchase_order_id", first_purchase),
        ("second_purchase_order_id", second_purchase),
        ("manual_sales_return_no", "IT-SPLIT-MANUAL-001"),
        ("idempotency_key", "it-split-return-with-manual-number"),
    ];
    let rejected = exercise(case, session, &base.token, &fields)?;
    failure(&rejected, "INVALID_REQUEST")?;
    check_message(&rejected, "多组拆单由系统生成售后单号")?;
    same(&base.request("GET", &path, None)?, &before, "rejected batch created a return case")?;
    same(
        &base.request("GET", &eligibility_path, None)?,
        &facts_before,
        "rejected batch changed the return eligibility of either shipment line",
    )?;
    let mut corrected: Value = serde_json::from_str(&render(&case.payload, &fields)?)?;
    corrected["groups"][0].as_object_mut().ok_or("missing first return group")?.remove("return_no");
    corrected["idempotency_key"] = json!("it-split-return-automatic-numbers");
    let created = base.request("POST", &case.url, Some(&corrected))?;
    let affected = created["cases"].as_array().ok_or("corrected batch omitted cases")?;
    if affected.len() != 2 {
        return Err(format!("expected both valid return groups to succeed: {created}").into());
    }
    for purchase in [first_purchase, second_purchase] {
        let row = affected
            .iter()
            .find(|row| row["source_purchase_order_id"] == purchase)
            .ok_or_else(|| format!("corrected batch omitted source {purchase}: {created}"))?;
        expect_field(row, "status", &json!("in_approval"))?;
    }
    Ok(())
}

type SplitReturnSources<'a> = (SalesFixture<'a>, Value, String, [(String, Value); 2]);

fn split_return_sources(session: &TestSession) -> Result<SplitReturnSources<'_>> {
    let sales = SalesFixture::new(session)?;
    let base = &sales.base;
    let mut draft = sales.editable_draft(1);
    let mut second = draft["lines"][0].clone();
    second["line_no"] = json!(2);
    draft["lines"].as_array_mut().ok_or("missing sales draft lines")?.push(second);
    let sale = sales.create_effective_with_draft("IT-TWO-PURCHASE-RETURN", &draft)?;
    let sale_id = text(&sale, "id")?;
    let [first, second] =
        sale["lines"].as_array().map(Vec::as_slice).ok_or("missing persisted sales lines")?
    else {
        return Err(format!("expected two persisted sales order lines: {sale}").into());
    };
    let sku = text(&sales.sku, "id")?;
    let offering = purchase_offering(session, &base.token, &base.account, sku, "106.00", "0.06")?;
    let supplier_id = text(&offering, "supplier_id")?;
    let warehouse =
        WarehouseApi { session, token: &base.token }.create_warehouse("IT-SPLIT-RETURN-WH", &base.account)?;
    let warehouse_id = text(&warehouse, "id")?;
    let purchase_reviewer = purchase_approver(session, &base.token)?;
    for line in [first, second] {
        receive_purchase_for_line(base, sale_id, line, supplier_id, warehouse_id, &purchase_reviewer)?;
    }
    let shipments =
        base.request("GET", &format!("/admin/deliveries?sales_order_id={sale_id}&page_size=10"), None)?;
    let delivery_id = text(single(&shipments, "items")?, "id")?.to_owned();
    pack_two_return_lines(base, &delivery_id)?;
    let shipped = post_delivery(base, &delivery_id)?;
    expect_field(&shipped, "status", &json!("SHIPPED"))?;
    let path = format!("/admin/customer-acceptances/eligible?sales_order_id={sale_id}");
    let eligibility = base.request("GET", &path, None)?;
    let groups = eligibility["sales_lines"].as_array().ok_or("missing acceptance lines")?;
    let allocations = [first, second].into_iter().map(|line| {
        let line_id = text(line, "id")?;
        let group = groups.iter().find(|group| group["sales_order_line_id"] == line_id)
            .ok_or("missing eligibility for a shipped sales line")?;
        let fact = single(group, "fulfillment_facts")?;
        expect_field(fact, "delivery_id", &json!(delivery_id))?;
        let fact_id = text(fact, "fulfillment_line_id")?;
        Ok(json!({"sales_order_line_id":line_id, "accepted_quantity":"1",
            "allocations":[{"fulfillment_line_id":fact_id,"fulfillment_fact_type":"DELIVERY","allocated_quantity":"1"}]}))
    }).collect::<Result<Vec<_>>>()?;
    let evidence = seed_upload(session, &base.token, "split-return-acceptance.pdf", "application/pdf", true)?;
    let current = sales.order(sale_id)?;
    let accepted = base.request("POST", "/admin/customer-acceptances/commit", Some(&json!({
        "sales_order_id":sale_id,"expected_sales_order_version":current["version"],"accepted_at":1796000100_u64,
        "evidence_attachment_id":evidence["id"],"idempotency_key":"it-accept-split-return-sources","lines":allocations
    })))?;
    expect_field(&accepted["acceptance"], "status", &json!("POSTED"))?;
    let after = base.request("GET", &path, None)?;
    let [first, second] =
        after["sales_lines"].as_array().map(Vec::as_slice).ok_or("missing accepted lines")?
    else {
        return Err(format!("expected two accepted groups: {after}").into());
    };
    let facts = [first, second]
        .into_iter()
        .map(|group| {
            let fact = single(group, "fulfillment_facts")?;
            expect_field(fact, "returnable_quantity", &json!("1"))?;
            text(fact, "source_purchase_order_id")?;
            Ok((text(group, "sales_order_line_id")?.to_owned(), fact.clone()))
        })
        .collect::<Result<Vec<_>>>()?
        .try_into()
        .map_err(|_| "expected two returnable lines")?;
    let (reviewer_id, _) = base.provision(
        "it-split-return-reviewer",
        &["approval_instance:read", "approval_instance:decide", "sales_return_case:detail"],
    )?;
    base.publish_approval(DOCUMENT, &reviewer_id)?;
    Ok((sales, sale, delivery_id, facts))
}

fn receive_purchase_for_line(
    base: &CommerceFixture<'_>,
    sale: &str,
    line: &Value,
    supplier: &str,
    warehouse: &str,
    reviewer: &str,
) -> Result<()> {
    base.drain_resource_grants()?;
    let tasks = base.request("GET", &format!(
        "/admin/work-items?scope=mine&status=OPEN&work_item_type=PROCUREMENT_ORDER_CREATION&sales_order_ids={sale}&page_size=20"
    ), None)?;
    let task = text(single(&tasks, "items")?, "id")?;
    let bases = base.request(
        "GET",
        &format!("/admin/purchase-creation-bases?sales_order_id={sale}&work_item_id={task}"),
        None,
    )?;
    let line_id = text(line, "id")?;
    let (basis, option) = bases
        .as_array()
        .ok_or("missing purchase bases")?
        .iter()
        .find_map(|basis| {
            if basis["supplier_id"] != supplier
                || basis["fulfillment_responsibility"] != "WAREHOUSE"
                || basis["price_basis"] != "BULK"
            {
                return None;
            }
            basis["lines"]
                .as_array()?
                .iter()
                .find(|option| option["sales_order_line_id"] == line_id)
                .map(|option| (basis, option))
        })
        .ok_or_else(|| format!("missing warehouse bulk basis for {line_id}: {bases}"))?;
    let response = base.request("POST", "/admin/purchase-orders/from-sourcing", Some(&json!({
        "work_item_id":task,"sales_order_id":sale,"idempotency_key":format!("it-source-split-{line_id}"),
        "lines":[{"sales_order_line_id":line_id,"source_type":"PURCHASE","target_warehouse_id":warehouse,
            "basis_id":basis["basis_id"],"quantity":"1","expected_delivery_date":option["expected_delivery_date"]}]
    })))?;
    let purchase_id = text(single(&response, "orders")?, "purchase_order_id")?;
    let pending = PendingPurchase::from_order(
        base.session,
        &base.token,
        reviewer.to_owned(),
        purchase_id.to_owned(),
        supplier.to_owned(),
    )?;
    let approved = pending.approve(&pending.decision(&format!("it-approve-split-{line_id}"))?)?;
    expect_field(&approved, "instance_status", &json!("APPROVED"))?;
    let receipts = base.request(
        "GET",
        &format!("/admin/purchase-receipts?purchase_order_id={purchase_id}&status=DRAFT"),
        None,
    )?;
    let receipt = single(&receipts, "items")?;
    expect_field(receipt, "warehouse_id", &json!(warehouse))?;
    let receipt_path = format!("/admin/purchase-receipts/{}/post", text(receipt, "id")?);
    base.request("POST", &receipt_path, Some(&json!({"version":receipt["version"]})))?;
    Ok(())
}

fn pack_two_return_lines(base: &CommerceFixture<'_>, delivery: &str) -> Result<()> {
    let path = format!("/admin/deliveries/{delivery}");
    let arrangements = format!("{path}/delivery-arrangements");
    let current = base.request("GET", &arrangements, None)?;
    let lines = current["lines"].as_array().ok_or("missing delivery address lines")?;
    if lines.len() != 2 {
        return Err(format!("both receipts must contribute to the same delivery: {current}").into());
    }
    let allocations: Vec<_> = lines
        .iter()
        .map(|line| {
            json!({
                "line_id":line["line_id"],"allocations":[{"recipient":"测试收货人","phone":"13800000000",
                    "region_code":"440305","address":"测试路1号","quantity":"1"}]
            })
        })
        .collect();
    base.request("PUT", &arrangements, Some(&json!({
        "expected_version":current["version"],"reason":"准备双采购来源共用收货地址","reset_packages":false,"lines":allocations,
    })))?;
    let ready = base.request("GET", &path, None)?;
    let address = &ready["address_snapshot"];
    let key = text(single(address, "destinations")?, "key")?;
    let lines = ready["lines"].as_array().ok_or("missing delivery packing lines")?;
    let items: Vec<_> =
        lines.iter().map(|line| json!({"delivery_line_id":line["id"],"quantity":"1"})).collect();
    base.request("PUT", &path, Some(&json!({
        "version":ready["delivery"]["version"],"packing":{"source_version":address["source_version"],
            "dispatch":[{"destination_key":key,"items":items}],"packages":[{"id":"split-return-box",
                "destination_key":key,"carrier":"测试承运商","tracking_no":"IT-TRACK-SPLIT-RETURN","items":items}]}
    })))?;
    Ok(())
}

fn batch(case: &Case, fixture: &LinkedReturn<'_>) -> Result<()> {
    let base = &fixture.base;
    let fields = fixture.fields();
    let created_before = fixture.cases()?;
    expect_field(&created_before, "total", &json!(0))?;
    let approvals = "/admin/approval-instances?view=started&document_type=sales_return_case&limit=20";
    let approval_before = base.request("GET", approvals, None)?;
    expect_field(&approval_before, "total", &json!(0))?;
    let first = exercise(case, base.session, &base.token, &fields)?;
    if case.id == "TC_2779" {
        failure(&first, "INVALID_REQUEST")?;
        expect_field(&fixture.cases()?, "total", &json!(0))?;
        expect_field(&base.request("GET", approvals, None)?, "total", &json!(0))?;
        let after=base.request("POST",RETURNS,Some(&json!({
            "sales_order_id":fixture.sale_id,"case_type":"return","reason":"拒绝重复后的额度回查","discovered_at":1795132800_u64,
            "return_route":"company_warehouse","acceptance_id":fixture.acceptance,"lines":[fixture.line_input()],
        })))?;
        expect_field(&after, "status", &json!("draft"))?;
        return Ok(());
    }
    expect_field(&first, "success", &json!(true))?;
    let row = single(&first["data"], "cases")?;
    let id = text(row, "id")?;
    let group = &first["data"]["application_batch_id"];
    let pending = open_approval_task(base.session, &fixture.reviewer, DOCUMENT, id)?;
    if case.id == "TC_2780" {
        let repeated = exercise(case, base.session, &base.token, &fields)?;
        expect_field(&repeated, "success", &json!(true))?;
        expect_field(&repeated["data"], "application_batch_id", group)?;
        expect_field(single(&repeated["data"], "cases")?, "id", &json!(id))?;
    }
    expect_field(&fixture.cases()?, "total", &json!(1))?;
    expect_field(&base.request("GET", approvals, None)?, "total", &json!(1))?;
    let saved = fixture.detail(id)?;
    expect_field(&saved, "source_purchase_order_id", &json!(fixture.purchase_id))?;
    if !group.is_null() {
        expect_field(&saved, "application_batch_id", group)?;
    }
    expect_field(&saved, "status", &json!("in_approval"))?;
    expect_field(single(&saved, "lines")?, "source_fulfillment_line_id", &json!(fixture.fact))?;
    let task = open_approval_task(base.session, &fixture.reviewer, DOCUMENT, id)?;
    expect_field(&task, "id", &pending["id"])
}

fn command(
    case: &Case,
    fixture: &LinkedReturn<'_>,
    fields: &[(&str, &str)],
    version: &Value,
) -> Result<Value> {
    let base = &fixture.base;
    if case.payload.is_empty() {
        return exercise(case, base.session, &base.token, fields);
    }
    let path = render(&case.url, fields)?;
    let mut payload: Value = serde_json::from_str(&render(&case.payload, fields)?)?;
    if let Some(occurrence) = payload.get_mut("expected_version") {
        *occurrence = version.clone();
    }
    if case.id == "TC_979" {
        payload["idempotency_key"] = json!("d04ac53a-98b9-4a4e-8357-9066cb3f7901");
    }
    base.session.request(&case.method, &path, Some(&base.token), Some(&payload), case.expected_status)
}

struct LinkedReturn<'a> {
    base: CommerceFixture<'a>,
    purchase_id: String,
    warehouse: String,
    sku: String,
    sale_id: String,
    line: String,
    delivery: String,
    fact: String,
    acceptance: String,
    reviewer: String,
}

impl<'a> LinkedReturn<'a> {
    fn new(session: &'a TestSession, direct: bool) -> Result<Self> {
        let (base, purchase_id, sale_id, delivery, warehouse, sku) = if direct {
            let shipment = DirectShipment::new(session, false)?;
            shipment.ship()?;
            let base = shipment.sales.base;
            let api = WarehouseApi { session, token: &base.token };
            let warehouse = api.create_warehouse("IT-DIRECT-RETURN-INSPECT", &base.account)?;
            let sku = text(&shipment.sales.sku, "id")?.to_owned();
            (
                base,
                shipment.purchase,
                shipment.sale_id,
                shipment.delivery,
                text(&warehouse, "id")?.to_owned(),
                sku,
            )
        } else {
            let purchase = ReceiptPurchase::new(session, 1)?;
            purchase.post(&purchase.draft()?)?;
            let order = purchase.get(&format!("/admin/purchase-orders/{}", purchase.id))?;
            let sale_id = text(&order, "sales_order_id")?.to_owned();
            let shipments =
                purchase.get(&format!("/admin/deliveries?sales_order_id={sale_id}&page_size=10"))?;
            let delivery = text(single(&shipments, "items")?, "id")?.to_owned();
            prepare_delivery_packing(&purchase.base, &delivery, "1")?;
            post_delivery(&purchase.base, &delivery)?;
            (purchase.base, purchase.id, sale_id, delivery, purchase.warehouse, purchase.sku)
        };
        let eligibility = base.request(
            "GET",
            &format!("/admin/customer-acceptances/eligible?sales_order_id={sale_id}"),
            None,
        )?;
        let eligible = single(&eligibility, "sales_lines")?;
        let line = text(eligible, "sales_order_line_id")?.to_owned();
        let fact = text(single(eligible, "fulfillment_facts")?, "fulfillment_line_id")?.to_owned();
        let proof =
            seed_upload(session, &base.token, "it-linked-return-acceptance.pdf", "application/pdf", true)?;
        let sale = base.request("GET", &format!("/admin/sales-orders/{sale_id}"), None)?;
        let accepted=base.request("POST","/admin/customer-acceptances/commit",Some(&json!({
            "sales_order_id":sale_id,"expected_sales_order_version":sale["version"],"accepted_at":1796000100_u64,
            "evidence_attachment_id":proof["id"],"idempotency_key":"it-accept-linked-purchase-delivery",
            "lines":[{"sales_order_line_id":line,"accepted_quantity":"1","allocations":[{"fulfillment_line_id":fact,"fulfillment_fact_type":"DELIVERY","allocated_quantity":"1"}]}],
        })))?;
        let acceptance = text(&accepted["acceptance"], "id")?.to_owned();
        let (reviewer_id, reviewer) = base.provision(
            "it-linked-return-review",
            &[
                "approval_instance:read",
                "approval_instance:decide",
                "work_item:list",
                "work_item:detail",
                "sales_return_case:detail",
                "sales_order:detail",
                "purchase_order:detail",
                "purchase_return_order:detail",
            ],
        )?;
        base.publish_approval(DOCUMENT, &reviewer_id)?;
        if direct {
            base.publish_approval("purchase_return_order", &reviewer_id)?;
        }
        Ok(Self { base, purchase_id, warehouse, sku, sale_id, line, delivery, fact, acceptance, reviewer })
    }

    fn fields(&self) -> [(&str, &str); 7] {
        [
            ("sales_order_id", &self.sale_id),
            ("sales_order_line_id", &self.line),
            ("delivery_id", &self.delivery),
            ("fulfillment_line_id", &self.fact),
            ("purchase_order_id", &self.purchase_id),
            ("fulfillment_fact_type", "DELIVERY"),
            ("idempotency_key", "it-run-linked-return-contract"),
        ]
    }

    fn line_input(&self) -> Value {
        json!({"sales_order_line_id":self.line,"source_fulfillment_fact_type":"DELIVERY","source_fulfillment_line_id":self.fact,
            "source_delivery_id":self.delivery,"requested_quantity":"1"})
    }

    fn get(&self, path: &str) -> Result<Value> {
        self.base.request("GET", path, None)
    }

    fn accepted_fact(&self) -> Result<Value> {
        let page =
            self.get(&format!("/admin/customer-acceptances/eligible?sales_order_id={}", self.sale_id))?;
        let line = single(&page, "sales_lines")?;
        let fact = single(line, "fulfillment_facts")?;
        expect_field(fact, "fulfillment_line_id", &json!(self.fact))?;
        Ok(fact.clone())
    }

    fn stock_snapshot(&self) -> Result<Value> {
        let mut snapshot = serde_json::Map::new();
        for (kind, endpoint) in
            [("balances", "/admin/stock-balances"), ("movements", "/admin/stock-movements")]
        {
            let stored =
                self.get(&format!("{endpoint}?warehouse_id={}&sku_id={}", self.warehouse, self.sku))?;
            snapshot.insert(kind.to_owned(), json!({"total":stored["total"],"items":stored["items"]}));
        }
        Ok(Value::Object(snapshot))
    }

    fn detail(&self, id: &str) -> Result<Value> {
        self.get(&format!("{RETURNS}/{id}"))
    }
    fn cases(&self) -> Result<Value> {
        self.get(&format!("{RETURNS}?sales_order_id={}", self.sale_id))
    }
    fn purchase_return_listing(&self) -> Result<Value> {
        self.get(&format!("{PURCHASE_RETURNS}?purchase_order_id={}", self.purchase_id))
    }

    fn approve(&self, id: &str, version: &Value) -> Result<()> {
        approve_return(&self.base, &self.reviewer, id, version)
    }

    fn inspect(&self, id: &str, line: &str, version: &Value) -> Result<()> {
        self.base.request("POST",&format!("{RETURNS}/{id}/warehouse-inspect"),Some(&json!({
            "expected_version":version,"warehouse_id":self.warehouse,"expect_more_parcels":false,
            "idempotency_key":"it-inspect-linked-return","lines":[{"sales_return_line_id":line,"received_quantity":"1","restockable_quantity":"1","quality_result":"qualified"}],
        }))).map_err(|error|format!("CSV_BLOCKED linked warehouse inspection prerequisite: {error}"))?;
        Ok(())
    }

    fn task(&self, kind: &str) -> Result<Value> {
        self.base.drain_resource_grants()?;
        let list = self
            .get(&format!("/admin/work-items?scope=mine&status=OPEN&work_item_type={kind}&page_size=20"))?;
        Ok(single(&list, "items")?.clone())
    }

    fn funds_snapshot(&self) -> Result<Value> {
        let ar = self.get(&format!("/admin/receivable-accounts?sales_order_id={}", self.sale_id))?;
        let ap = self.get(&format!("/admin/payable-accounts?source_document_id={}", self.purchase_id))?;
        Ok(json!({"receivable":ar["items"],"payable":ap["items"]}))
    }
}

fn approve_return(base: &CommerceFixture<'_>, reviewer: &str, id: &str, version: &Value) -> Result<()> {
    let submitted = base.request(
        "POST",
        &format!("{RETURNS}/{id}/submit"),
        Some(&json!({"expected_version":version,"idempotency_key":"it-submit-linked-return"})),
    )?;
    expect_field(&submitted, "status", &json!("in_approval"))?;
    let task = open_approval_task(base.session, reviewer, DOCUMENT, id)?;
    let body = decision_body(&task, "it-approve-linked-return")?;
    let response =
        base.session.request("POST", "/admin/approval-decisions", Some(reviewer), Some(&body), 200)?;
    expect_field(&response["data"], "instance_status", &json!("APPROVED"))
}

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str> {
    value[field]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("missing field {field} in {value}").into())
}

fn single<'a>(value: &'a Value, field: &str) -> Result<&'a Value> {
    match value[field].as_array().map(Vec::as_slice) {
        Some([row]) => Ok(row),
        _ => Err(format!("expected one {field} row in {value}").into()),
    }
}

fn same(before: &Value, after: &Value, message: &str) -> Result<()> {
    if before == after { Ok(()) } else { Err(message.to_owned().into()) }
}

const CONTRACTS: &[(&str, &str)] = &[
    (
        "TC_2795",
        "以真实可退售后来源准备两组合法明细，仅第一组提交自定义单号。success=false，code=INVALID_REQUEST，提示多组拆单号由系统生成，无任何一组售后单写入",
    ),
    ("TC_954", "success=true，以已履约且可退的完整采购来源分组执行，所有分组的结果同时可查"),
    ("TC_965", "success=true，以已验收且可留仓的售后单执行，回查留仓后对应采购退货办理结果"),
    (
        "TC_969",
        "success=true，以满足完成条件的售后单执行，data.status=completed。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_971",
        "success=true，以待处理供应商追偿事项执行，data 返回同一售后单，回查豁免原因可追溯。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_973",
        "原销售提交人有修改及作废资格。售后终审通过，待直退的 1 件尚未执行，当前无关联采购退货单、收货、出库或红字。由该采购待办经办人以当前数值版本提交。success=true，data.id 为原售后单，data.status=rejected，data.procurement_return_reason 与请求一致。回查采购待办关闭、原批次释放待处理数量 1，原提交人收到退回提醒并可修改或作废；关联采购退货单、出库流水、应收及应付红字均无新增。",
    ),
    ("TC_977", "success=true，以有权办理的采购单执行，data=null，回查应付与退货财务安排一致"),
    ("TC_979", "success=true，以开放直退待办及供应商收货凭据执行，data 为关联采购退货办理的标识"),
    (
        "TC_2779",
        "同一销售单可访问，重复两组都指向相同采购来源。success=false，code=INVALID_REQUEST，没有新增售后单、审批或退货额度占用",
    ),
    (
        "TC_2780",
        "用样本的真实采购来源和对应履约明细成功提交批次后原样重试。按同一业务账号、原顺序和幂等键执行。返回原批次售后 ID，售后及审批任务均无重复",
    ),
    (
        "TC_2783",
        "在满足审批、当前版本及操作资格的售后样本执行。样本退货路线为直退供应商。success=false，code=INVALID_REQUEST，提示只有退公司仓需要仓储验收",
    ),
];
