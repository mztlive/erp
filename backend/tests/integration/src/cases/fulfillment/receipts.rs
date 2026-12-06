use serde_json::{Value, json};

use crate::cases::commerce::fixtures::CommerceFixture;
use crate::cases::finance::physical_purchase::PhysicalSourcing;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::{
    SalesFixture, WarehouseApi, array, check_message, data, exercise, failure, must, only, render, text,
};

const RECEIPTS: &str = "/admin/purchase-receipts";
const NUMBER: &str = "IT-RECEIPT-APPROVED-PURCHASE";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, expected_contract)| RegisteredCase {
            module: "fulfillment",
            id,
            expected_contract,
            handler: CaseHandler::Scenario(run),
        })
        .collect()
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let purchase = ReceiptPurchase::new(session, if case.id == "TC_2271" { 2 } else { 1 })
        .map_err(|error| format!("CSV_BLOCKED effective warehouse purchase prerequisite: {error}"))?;
    if matches!(case.id.as_str(), "TC_544" | "TC_2248" | "TC_2271") {
        return create_case(case, &purchase);
    }
    let draft = purchase
        .draft()
        .map_err(|error| format!("CSV_BLOCKED warehouse receipt draft prerequisite: {error}"))?;
    let id = text(&draft, "id")?;
    let path = format!("{RECEIPTS}/{id}");
    let initial = purchase.get(&path)?;
    if case.id == "TC_546" {
        let response = exercise(case, session, &purchase.base.token, &[("purchase_receipt_id", id)])?;
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response["data"], "receipt", &draft)?;
        let line = only(array(&response["data"], "lines")?, "draft receipt lines")?;
        return expect_field(line, "purchase_order_revision_line_id", &json!(purchase.line));
    }

    if matches!(case.id.as_str(), "TC_2244" | "TC_2245") {
        purchase.request("PUT", &path, &json!({"version":draft["version"]}))?;
    }
    if case.id == "TC_2249" {
        purchase.post(&draft)?;
    }
    let other_warehouse = if matches!(case.id.as_str(), "TC_2246" | "TC_2247") {
        let api = WarehouseApi { session, token: &purchase.base.token };
        let other = api.create_warehouse("IT-RECEIPT-OTHER", &api.root_id()?)?;
        text(&other, "id")?.to_owned()
    } else {
        String::new()
    };
    let saved = purchase.get(&path)?;
    let before = purchase.stock_snapshot()?;
    let before_purchase = purchase.purchase_totals()?;
    if matches!(case.id.as_str(), "TC_2244" | "TC_2245") {
        must(
            saved["receipt"]["version"] != initial["receipt"]["version"],
            "test edit did not advance the receipt draft version",
        )?;
    }
    if case.id == "TC_2249" {
        expect_field(&saved["receipt"], "status", &json!("POSTED"))?;
    }
    let vars = [
        ("purchase_receipt_id", id),
        ("posted_purchase_receipt_id", id),
        ("other_warehouse_id", &other_warehouse),
    ];
    let target = render(&case.url, &vars)?;
    let mut payload: Value = serde_json::from_str(&render(&case.payload, &vars)?)?;
    payload["version"] = if matches!(case.id.as_str(), "TC_2244" | "TC_2245") {
        initial["receipt"]["version"].clone()
    } else {
        saved["receipt"]["version"].clone()
    };
    let response = session.request(
        &case.method,
        &target,
        Some(&purchase.base.token),
        Some(&payload),
        case.expected_status,
    )?;
    let after = purchase.get(&path)?;
    match case.id.as_str() {
        "TC_547" => {
            let view = &response["data"];
            expect_field(&response, "success", &json!(true))?;
            expect_field(view, "warehouse_id", &json!(purchase.warehouse))?;
            expect_field(view, "status", &json!("DRAFT"))?;
            expect_field(&after, "receipt", view)?;
        },
        "TC_549" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "status", &json!("POSTED"))?;
            expect_field(&after, "receipt", &response["data"])?;
            let after_purchase = purchase.purchase_totals()?;
            must(
                before_purchase != after_purchase,
                "the purchase's applied fulfillment quantity did not advance",
            )?;
            let purchase_line = only(array(&after_purchase, "quantities")?, "purchase fulfillment rows")?;
            expect_field(purchase_line, "line_id", &json!(purchase.line))?;
            quantity(purchase_line, "inbound_quantity", 1)?;
            let stock = purchase.stock_snapshot()?;
            let balance = only(array(&stock["balances"], "items")?, "stock balances after receipt")?;
            quantity(balance, "on_hand_quantity", 1)?;
            let movements = array(&stock["movements"], "items")?;
            let received: Vec<_> = movements
                .iter()
                .filter(|row| row["source_document_id"] == id && row["direction"] == "INCREASE")
                .collect();
            let [movement] = received.as_slice() else {
                return Err(format!("expected one receipt stock entry: {movements:?}").into());
            };
            return quantity(movement, "quantity", 1);
        },
        _ => {
            let frozen = matches!(case.id.as_str(), "TC_2246" | "TC_2247");
            failure(&response, if frozen { "INVALID_REQUEST" } else { "CONFLICT" })?;
            if frozen {
                check_message(&response, "冻结")?;
            }
            must(after == saved, "the rejected operation changed receipt state or lines")?;
        },
    }
    must(
        purchase.stock_snapshot()? == before,
        "an unposted or rejected receipt changed warehouse balances or movements",
    )?;
    must(
        purchase.purchase_totals()? == before_purchase,
        "an unposted or rejected receipt changed purchase fulfillment",
    )
}

fn create_case(case: &Case, purchase: &ReceiptPurchase<'_>) -> Result<()> {
    let stock = purchase.stock_snapshot()?;
    let before = purchase.purchase_totals()?;
    let listing = format!("{RECEIPTS}?purchase_order_id={}", purchase.id);
    let before_drafts = purchase.get(&listing)?;
    let total = before_drafts["total"].as_u64().ok_or("invalid fixture receipt total")?;
    let response = exercise(
        case,
        purchase.session,
        &purchase.base.token,
        &[
            ("receipt_no", NUMBER),
            ("purchase_order_id", &purchase.id),
            ("warehouse_id", &purchase.warehouse),
            ("purchase_order_revision_line_id", &purchase.line),
        ],
    )?;
    let page = purchase.get(&listing)?;
    if case.id == "TC_2248" {
        failure(&response, "BUSINESS_RULE_BLOCKED")?;
        check_message(&response, "超过到货数量")?;
        expect_field(&page, "total", &json!(total))?;
        expect_field(&page, "items", &before_drafts["items"])?;
    } else {
        expect_field(&response, "success", &json!(true))?;
        let draft = &response["data"];
        expect_field(draft, "status", &json!("DRAFT"))?;
        expect_field(draft, "warehouse_id", &json!(purchase.warehouse))?;
        expect_field(draft, "purchase_order_id", &json!(purchase.id))?;
        expect_field(&page, "total", &json!(total + 1))?;
        let detail = purchase.get(&format!("{RECEIPTS}/{}", text(draft, "id")?))?;
        expect_field(&detail, "receipt", draft)?;
        let line = only(array(&detail, "lines")?, "created receipt lines")?;
        expect_field(line, "purchase_order_revision_line_id", &json!(purchase.line))?;
        let partial = case.id == "TC_2271";
        quantity(line, "received_quantity", if partial { 2 } else { 1 })?;
        quantity(line, "qualified_quantity", 1)?;
        quantity(line, "rejected_quantity", u32::from(partial))?;
        expect_field(line, "quality_result", &json!(if partial { "PARTIAL" } else { "PASSED" }))?;
    }
    must(
        purchase.stock_snapshot()? == stock,
        "creating a draft or rejecting its quantities changed warehouse stock",
    )?;
    must(purchase.purchase_totals()? == before, "unposted draft changed purchase fulfillment quantities")
}

pub(in crate::cases) struct ReceiptPurchase<'a> {
    pub session: &'a TestSession,
    pub base: CommerceFixture<'a>,
    pub id: String,
    pub line: String,
    pub warehouse: String,
    pub sku: String,
}

impl<'a> ReceiptPurchase<'a> {
    pub fn new(session: &'a TestSession, quantity: u64) -> Result<Self> {
        let sales = SalesFixture::new(session)?;
        let sale = sales.create_effective("IT-INBOUND-RECEIPT-SALE", quantity)?;
        let source = PhysicalSourcing::for_sale(&sales, &sale)?;
        let purchase = source.pending_with_quantity("it-source-receipt-purchase", quantity)?;
        let decision = purchase.approve(&purchase.decision("it-approve-receipt-purchase")?)?;
        expect_field(&decision, "instance_status", &json!("APPROVED"))?;
        let order = purchase.recent_order()?;
        expect_field(&order, "status", &json!("EFFECTIVE"))?;
        expect_field(&order, "target_warehouse_id", &json!(source.warehouse_id))?;
        let line = only(array(&order, "lines")?, "effective purchase lines")?;
        Ok(Self {
            session,
            id: purchase.purchase_id,
            line: text(line, "line_id")?.to_owned(),
            warehouse: source.warehouse_id,
            sku: text(&sales.sku, "id")?.to_owned(),
            base: sales.base,
        })
    }

    pub fn get(&self, path: &str) -> Result<Value> {
        data(self.session, &self.base.token, path)
    }

    pub fn request(&self, method: &str, path: &str, payload: &Value) -> Result<Value> {
        let response = self.session.request(method, path, Some(&self.base.token), Some(payload), 200)?;
        expect_field(&response, "success", &json!(true))?;
        Ok(response["data"].clone())
    }

    pub fn draft(&self) -> Result<Value> {
        let page = self.get(&format!("{RECEIPTS}?purchase_order_id={}&status=DRAFT", self.id))?;
        let draft = only(array(&page, "items")?, "inbound tasks' automatic receipt drafts")?;
        expect_field(draft, "warehouse_id", &json!(self.warehouse))?;
        Ok(draft.clone())
    }

    pub fn post(&self, draft: &Value) -> Result<Value> {
        let path = format!("{RECEIPTS}/{}/post", text(draft, "id")?);
        self.request("POST", &path, &json!({"version":draft["version"]}))
    }

    pub fn stock_snapshot(&self) -> Result<Value> {
        let mut snapshot = serde_json::Map::new();
        for (kind, endpoint) in
            [("balances", "/admin/stock-balances"), ("movements", "/admin/stock-movements")]
        {
            let value = self.get(&format!(
                "{endpoint}?warehouse_id={}&sku_id={}&page=1&page_size=20",
                self.warehouse, self.sku
            ))?;
            snapshot.insert(kind.to_owned(), json!({"items":value["items"],"total":value["total"]}));
        }
        Ok(Value::Object(snapshot))
    }

    fn purchase_totals(&self) -> Result<Value> {
        let purchase = self.get(&format!("/admin/purchase-orders/{}", self.id))?;
        Ok(
            json!({"progress":purchase["fulfillment_progress"], "quantities":purchase["fulfillment_quantities"]}),
        )
    }
}

fn quantity(body: &Value, field: &str, expected: u32) -> Result<()> {
    let actual: f64 = text(body, field)?.parse()?;
    if actual == f64::from(expected) {
        Ok(())
    } else {
        Err(format!("expected {field} to be {expected}, found {actual}").into())
    }
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_544", "success=true，前置为可收货采购单及可选仓库，data 返回收货草稿，尚无本次入库流水"),
    ("TC_546", "success=true，data 包含 receipt"),
    ("TC_547", "success=true，前置为待处理入库草稿及当前版本，data.warehouse_id 仍为已冻结仓库"),
    ("TC_549", "success=true，前置为待过账草稿及可收货数量，data 返回已过账收货单，库存及采购已收数量增加"),
    ("TC_2244", "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查入库草稿仍为最新版本"),
    ("TC_2245", "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查入库状态和库存仍为最新版本"),
    ("TC_2246", "success=false，code=INVALID_REQUEST，提示目标仓库已冻结。入库仓库、入库状态和库存不变"),
    ("TC_2247", "success=false，code=INVALID_REQUEST，提示目标仓库已冻结。入库仓库、入库状态和库存不变"),
    (
        "TC_2248",
        "success=false，code=BUSINESS_RULE_BLOCKED，提示合格和不合格数量之和不得超过到货数量，未建立入库单",
    ),
    (
        "TC_2249",
        "success=false，code=CONFLICT，前置为当前账号具有过账权限、有一份已过账的入库单，入库流水、库存和采购已收数量保持不变",
    ),
    ("TC_2271", "success=true，到货 2、合格 1、不合格 1，详情行派生部分合格质量结果，仍是未过账草稿"),
];
