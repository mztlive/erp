use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::finance::purchase_fixtures::{decision_body, open_approval_task};
use super::fulfillment::receipts::ReceiptPurchase;
use super::operations_input::{exercise, failure, render};

const RETURNS: &str = "/admin/purchase-return-orders";
const DOCUMENT: &str = "purchase_return_order";
const ADJUSTMENTS: &str = "/admin/stock-adjustments";
const ADJUSTMENT_DOCUMENT: &str = "stock_adjustment";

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
    let purchase = ReceiptPurchase::new(session, 1)
        .map_err(|error| format!("CSV_BLOCKED approved physical purchase prerequisite: {error}"))?;
    purchase
        .post(&purchase.draft()?)
        .map_err(|error| format!("CSV_BLOCKED posted physical purchase receipt prerequisite: {error}"))?;
    prepare_returnable_stock(&purchase).map_err(|error| {
        format!("CSV_BLOCKED release the posted receipt's sales reservation before purchase return: {error}")
    })?;
    let (approver, reviewer) = purchase.base.provision(
        "it-purchase-return-reviewer",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:list",
            "work_item:detail",
            "purchase_order:detail",
            "purchase_return_order:detail",
        ],
    )?;
    purchase.base.publish_approval(DOCUMENT, &approver)?;
    let stock = purchase.stock_snapshot()?;
    let fields = [
        ("purchase_order_id", purchase.id.as_str()),
        ("purchase_order_revision_line_id", purchase.line.as_str()),
        ("warehouse_id", purchase.warehouse.as_str()),
        ("idempotency_key", "it-run-purchase-return"),
    ];
    if case.id == "TC_983" {
        let response = exercise(case, session, &purchase.base.token, &fields)?;
        expect_field(&response, "success", &json!(true))?;
        let draft = &response["data"];
        check_return(&purchase, draft, "draft")?;
        check_return(&purchase, &purchase.get(&format!("{RETURNS}/{}", text(draft, "id")?))?, "draft")?;
        return same_stock(&purchase, &stock);
    }

    let draft = purchase.request("POST", RETURNS, &json!({
        "purchase_order_id":purchase.id,"return_mode":"company_warehouse_to_supplier",
        "lines":[{"purchase_order_revision_line_id":purchase.line,"return_quantity":"1","warehouse_id":purchase.warehouse}],
        "idempotency_key":"it-create-fixture-purchase-return",
    })).map_err(|error| format!("CSV_BLOCKED warehouse purchase return draft prerequisite: {error}"))?;
    let id = text(&draft, "id")?;
    let path = format!("{RETURNS}/{id}");
    let mut fields = fields.to_vec();
    fields.push(("purchase_return_order_id", id));
    if matches!(case.id.as_str(), "TC_981" | "TC_985") {
        let response = exercise(case, session, &purchase.base.token, &fields)?;
        expect_field(&response, "success", &json!(true))?;
        let mut row = &response["data"];
        if case.id == "TC_981" {
            expect_field(row, "total", &json!(1))?;
            row = &row["items"][0];
        }
        expect_field(row, "id", &json!(id))?;
        return check_return(&purchase, row, "draft");
    }

    if matches!(case.id.as_str(), "TC_988" | "TC_990" | "TC_992" | "TC_2788" | "TC_2789" | "TC_2790") {
        let submitted = purchase
            .request(
                "POST",
                &format!("{path}/submit"),
                &json!({
                    "expected_version":draft["version"],"idempotency_key":"it-submit-fixture-purchase-return",
                }),
            )
            .map_err(|error| format!("CSV_BLOCKED open return approval prerequisite: {error}"))?;
        check_return(&purchase, &submitted, "in_approval")?;
        if case.id != "TC_988" {
            let task = open_approval_task(session, &reviewer, DOCUMENT, id)?;
            let response = session
                .request(
                    "POST",
                    "/admin/approval-decisions",
                    Some(&reviewer),
                    Some(&decision_body(&task, "it-approve-fixture-purchase-return")?),
                    200,
                )
                .map_err(|error| format!("CSV_BLOCKED approved return prerequisite: {error}"))?;
            expect_field(&response["data"], "instance_status", &json!("APPROVED"))?;
            check_return(&purchase, &purchase.get(&path)?, "pending_execution")?;
        }
    }
    if matches!(case.id.as_str(), "TC_992" | "TC_2790") {
        let pending = purchase.get(&path)?;
        let version = pending["version"].as_u64().ok_or("missing approved return version")?;
        let historical_version =
            session.prepare_legacy_purchase_return_outbound(id, version).map_err(|error| {
                format!("CSV_BLOCKED historical approved warehouse return awaiting debit: {error}")
            })?;
        let done = purchase.request("POST", &format!("{path}/outbound"), &json!({
            "expected_version":historical_version,"note":"实际退货出库","idempotency_key":"it-outbound-fixture-purchase-return",
        })).map_err(|error| format!("CSV_BLOCKED executed warehouse return prerequisite: {error}"))?;
        if !done["debit_posted_at"].is_null() {
            return Err(format!("CSV_BLOCKED the warehouse outbound posted the debit in its transaction and returned status {}; the documented case needs an outbound return awaiting red-letter settlement", done["status"]).into());
        }
        check_return(&purchase, &done, "returned")?;
    }

    let before = purchase.get(&path)?;
    let before_stock = purchase.stock_snapshot()?;
    let target = render(&case.url, &fields)?;
    let mut command: Value = serde_json::from_str(&render(&case.payload, &fields)?)?;
    command["expected_version"] = before["version"].clone();
    let replay = if case.id == "TC_2788" {
        let first = purchase
            .request(&case.method, &target, &command)
            .map_err(|error| format!("CSV_BLOCKED first outbound with original command: {error}"))?;
        Some((first, purchase.stock_snapshot()?))
    } else {
        None
    };
    let response = session.request(
        &case.method,
        &target,
        Some(&purchase.base.token),
        Some(&command),
        case.expected_status,
    )?;
    let after = purchase.get(&path)?;
    if matches!(case.id.as_str(), "TC_2787" | "TC_2789" | "TC_2790") {
        failure(&response, "CONFLICT")?;
        if after != before {
            return Err("rejected return changed its persisted state".into());
        }
        return same_stock(&purchase, &before_stock);
    }

    expect_field(&response, "success", &json!(true))?;
    expect_field(&response["data"], "id", &json!(id))?;
    if matches!(case.id.as_str(), "TC_990" | "TC_2788") {
        let view = &response["data"];
        let outbound_status = text(view, "status")?;
        if !matches!(outbound_status, "returned" | "completed") {
            return Err(format!("expected an outbound state, found {outbound_status}").into());
        }
        check_return(&purchase, view, outbound_status)?;
        check_return(&purchase, &after, outbound_status)?;
        expect_field(&after, "outbound_note", &command["note"])?;
        expect_field(view, "outbound_note", &command["note"])?;

        let stock_after = purchase.stock_snapshot()?;
        if let Some((first, posted_stock)) = replay {
            expect_field(view, "id", &first["id"])?;
            expect_field(view, "version", &first["version"])?;
            expect_field(view, "status", &first["status"])?;
            if stock_after != posted_stock {
                return Err("replaying the original outbound command changed warehouse stock".into());
            }
        }
        quantity(only_item(&before_stock["balances"])?, "on_hand_quantity", 1)?;
        quantity(only_item(&stock_after["balances"])?, "on_hand_quantity", 0)?;
        let movements =
            stock_after["movements"]["items"].as_array().ok_or("missing return stock movements")?;
        let facts: Vec<_> = movements.iter().filter(|row| row["source_document_id"] == id).collect();
        let [fact] = facts.as_slice() else {
            return Err("expected one purchase-return stock movement".into());
        };
        expect_field(fact, "direction", &json!("DECREASE"))?;
        return quantity(fact, "quantity", 1);
    }

    let expected_status = match case.id.as_str() {
        "TC_986" => "in_approval",
        "TC_992" => "completed",
        "TC_994" => "voided",
        _ => "draft",
    };
    check_return(&purchase, &after, expected_status)?;
    match case.id.as_str() {
        "TC_986" => {
            open_approval_task(session, &reviewer, DOCUMENT, id)?;
        },
        "TC_988" => expect_field(&after["approval"]["instance"], "status", &json!("CANCELLED"))?,
        "TC_1044" => expect_field(&after, "supplier_confirmation", &command["supplier_confirmation"])?,
        _ => {},
    }
    same_stock(&purchase, &before_stock)
}

pub(super) fn prepare_returnable_stock(purchase: &ReceiptPurchase<'_>) -> Result<()> {
    let reservations =
        format!("/admin/stock-reservations?warehouse_id={}&sku_id={}", purchase.warehouse, purchase.sku,);
    let initial = purchase.get(&reservations)?;
    let original = only_item(&initial)?;
    expect_field(original, "status", &json!("ACTIVE"))?;
    quantity(original, "reserved_quantity", 1)?;

    let (approver, reviewer) = purchase.base.provision(
        "it-return-stock-review",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "stock_adjustment:detail",
            "work_item:list",
            "work_item:detail",
        ],
    )?;
    let scope_path = format!("/admin/person-data-scopes/{approver}");
    let scope = purchase.get(&scope_path)?;
    purchase.request(
        "PUT",
        &scope_path,
        &json!({
            "resource": ADJUSTMENT_DOCUMENT,
            "actions": ["detail"],
            "expected_policy_version": scope["policy_version"],
            "grants": [{"actions":["detail"],"terms":[{
                "scope_type":"organization","target_dimension":"warehouse",
                "target_mode":"explicit","scope_targets":[purchase.warehouse],
            }]}],
        }),
    )?;
    purchase.base.publish_approval(ADJUSTMENT_DOCUMENT, &approver)?;

    post_stock_adjustment(purchase, &reviewer, "STOCK_LOSS", "DECREASE")?;
    let after_loss = purchase.get(&reservations)?;
    let released = only_item(&after_loss)?;
    expect_field(released, "id", &original["id"])?;
    expect_field(released, "sales_order_line_id", &original["sales_order_line_id"])?;
    expect_field(released, "status", &json!("RELEASED"))?;
    quantity(released, "reserved_quantity", 0)?;
    quantity(released, "released_quantity", 1)?;
    quantity(released, "consumed_quantity", 0)?;

    post_stock_adjustment(purchase, &reviewer, "STOCK_GAIN", "INCREASE")?;
    let stock = purchase.stock_snapshot()?;
    let balance = only_item(&stock["balances"])?;
    quantity(balance, "on_hand_quantity", 1)?;
    quantity(balance, "available_quantity", 1)?;
    quantity(balance, "reserved_quantity", 0)?;
    if purchase.get(&reservations)? != after_loss {
        return Err("posting the stock gain changed the released sales reservation".into());
    }
    Ok(())
}

fn post_stock_adjustment(
    purchase: &ReceiptPurchase<'_>,
    reviewer: &str,
    reason: &str,
    direction: &str,
) -> Result<()> {
    let stock = purchase.stock_snapshot()?;
    let balance = only_item(&stock["balances"])?;
    let note = "采购退货集成测试盘点";
    let draft = purchase.request(
        "POST",
        ADJUSTMENTS,
        &json!({
            "adjustment_no": format!("IT-PURCHASE-RETURN-{reason}"),
            "balance_id": balance["id"],
            "expected_balance_version": balance["version"],
            "warehouse_id": purchase.warehouse,
            "reason_type": reason,
            "lines": [{"sku_id": purchase.sku, "quantity": "1", "direction": direction}],
            "note": note,
            "occurred_at": 1796000000,
        }),
    )?;
    let id = text(&draft["adjustment"], "id")?;
    let path = format!("{ADJUSTMENTS}/{id}");
    let submit = &draft["approval"]["submit_command"];
    purchase.request(
        "POST",
        &format!("{path}/submit"),
        &json!({
            "expected_version": submit["expected_version"],
            "expected_subject_version": submit["expected_subject_version"],
            "reason_type": reason,
            "lines": [{"line_id": draft["lines"][0]["id"], "quantity": "1", "direction": direction}],
            "balances": [{"balance_id": balance["id"], "expected_version": balance["version"]}],
            "note": note,
            "occurred_at": 1796000000,
            "idempotency_key": format!("it-submit-receipt-stock-{reason}"),
        }),
    )?;
    let task = open_approval_task(purchase.session, reviewer, ADJUSTMENT_DOCUMENT, id)?;
    let decision = purchase.session.request(
        "POST",
        "/admin/approval-decisions",
        Some(reviewer),
        Some(&decision_body(&task, &format!("it-approve-receipt-stock-{reason}"))?),
        200,
    )?;
    expect_field(&decision["data"], "instance_status", &json!("APPROVED"))?;
    let posted = purchase.get(&path)?;
    expect_field(&posted["adjustment"], "status", &json!("POSTED"))?;
    let Some([movement]) = posted["posted_movements"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected one posted stock movement for {id}: {posted}").into());
    };
    expect_field(movement, "movement_type", &json!(reason))?;
    expect_field(movement, "direction", &json!(direction))?;
    quantity(movement, "quantity", 1)
}

fn only_item(view: &Value) -> Result<&Value> {
    let Some([item]) = view["items"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected one receipt stock item: {view}").into());
    };
    Ok(item)
}

fn check_return(purchase: &ReceiptPurchase<'_>, view: &Value, status: &str) -> Result<()> {
    expect_field(view, "purchase_order_id", &json!(purchase.id))?;
    expect_field(view, "return_mode", &json!("company_warehouse_to_supplier"))?;
    expect_field(view, "status", &json!(status))?;
    let line = &view["lines"][0];
    expect_field(line, "purchase_order_revision_line_id", &json!(purchase.line))?;
    expect_field(line, "warehouse_id", &json!(purchase.warehouse))?;
    quantity(line, "return_quantity", 1)
}

fn text<'a>(body: &'a Value, field: &str) -> Result<&'a str> {
    body[field]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("missing {field} in purchase return view {body}").into())
}

fn quantity(body: &Value, field: &str, expected: u32) -> Result<()> {
    let actual: f64 = text(body, field)?.parse()?;
    if actual == f64::from(expected) {
        return Ok(());
    }
    Err(format!("expected {field} to be {expected}, found {actual}").into())
}

fn same_stock(purchase: &ReceiptPurchase<'_>, before: &Value) -> Result<()> {
    if purchase.stock_snapshot()? == *before {
        return Ok(());
    }
    Err("purchase return changed warehouse stock unexpectedly".into())
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_981", "success=true，data 返回原采购单关联的可见采购退单"),
    ("TC_983", "success=true，以可退数量至少 1 的采购行执行，data 返回原采购关联、退货模式及明细"),
    ("TC_985", "success=true，data 返回该退单及其原采购和退货行"),
    (
        "TC_986",
        "success=true，以当前草稿版本和符合条件的退货行执行，data 返回送审结果。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_988",
        "success=true，以可撤回的审批中退单执行，data 返回原退单，审批已撤回。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_990",
        "success=true，以待执行出库且库存充足的仓库退单执行，data 返回出库后的退单，库存扣减与退货数量吻合。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_992",
        "success=true，以已满足完成条件的退单执行，data.status=completed。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_994",
        "success=true，以尚可作废的采购退货单执行，data.status=voided。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_1044",
        "success=true，以可编辑采购退货草稿及当前版本执行，data 返回新的供应商确认凭据。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_2787",
        "公司仓退供应商的退单尚为草稿，使用正确版本和有权限的仓库测试账号。success=false，code=CONFLICT，退货单和库存保持不变",
    ),
    (
        "TC_2788",
        "以公司仓待执行采购退货的原出库人员完成首次出库，业务权限保持。原命令和幂等键重发，data 返回已退货的原退单，库存扣减和出库事实只发生一次",
    ),
    (
        "TC_2789",
        "样本公司仓退货单为待执行，当前版本匹配。success=false，code=CONFLICT，原执行状态和库存保持不变",
    ),
    (
        "TC_2790",
        "采购退货已成功出库且尚未完成红字。当前版本匹配。success=false，code=CONFLICT，库存和退单保持",
    ),
];
