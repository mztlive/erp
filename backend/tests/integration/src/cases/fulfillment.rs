//! Real stock sourcing, warehouse delivery and customer acceptance scenarios.

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::commerce::fixtures::{CommerceFixture, SalesFixture};
use super::operations_input::{check_message, data, exercise, failure, render};
use super::warehouse::WarehouseApi;

mod acceptance;
mod nonphysical;
pub(super) mod receipts;
pub(super) mod supplier_direct;

const DELIVERIES: &str = "/admin/deliveries";
const BASIS: &str = "/admin/purchase-creation-bases";
const SOURCING: &str = "/admin/purchase-orders/from-sourcing";
const ACCEPTANCES: &str = "/admin/customer-acceptances";
const DELIVERY_DATE: &str = "2027-02-01";

pub fn cases() -> Vec<RegisteredCase> {
    let mut cases: Vec<_> = CONTRACTS
        .iter()
        .map(|&(module, id, expected_contract)| RegisteredCase {
            module,
            id,
            expected_contract,
            handler: CaseHandler::Scenario(run),
        })
        .collect();
    cases.extend(receipts::cases());
    cases.extend(nonphysical::cases());
    cases.extend(supplier_direct::cases());
    cases
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let is_full_stock = case.id == "TC_3451";
    let stock = WarehouseShipment::new(session, if is_full_stock { "5" } else { "1" })
        .map_err(|e| format!("CSV_BLOCKED warehouse shipment fixture setup: {e}"))?;
    if case.id == "TC_553" {
        stock
            .allocate("1")
            .map_err(|e| format!("CSV_BLOCKED available stock reservation prerequisite: {e}"))?;
        let vars = [
            ("delivery_no", "IT-MANUAL-DELIVERY"),
            ("sales_order_id", stock.sale_id.as_str()),
            ("sales_order_line_id", stock.line_id.as_str()),
            ("warehouse_id", stock.warehouse.as_str()),
        ];
        let before = stock.balance()?;
        let response = exercise(case, session, stock.token(), &vars)?;
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response["data"], "status", &json!("DRAFT"))?;
        expect_field(&response["data"], "delivery_type", &json!("WAREHOUSE_SHIP"))?;
        expect_field(&response["data"], "warehouse_id", &json!(stock.warehouse))?;
        expect_field(&stock.balance()?, "on_hand_quantity", &before["on_hand_quantity"])?;
        return expect_field(&stock.balance()?, "available_quantity", &before["available_quantity"]);
    }
    if case.id == "TC_2270" {
        let response = exercise(
            case,
            session,
            stock.token(),
            &[("sales_order_pending_fulfillment_id", &stock.sale_id)],
        )?;
        expect_field(&response, "success", &json!(true))?;
        let groups = array(&response["data"], "sales_lines")?;
        let [group] = groups else { return Err("expected one pending sales line".into()) };
        expect_field(group, "sales_order_line_id", &json!(stock.line_id))?;
        expect_field(group, "net_accepted_quantity", &json!("0"))?;
        return expect_field(group, "fulfillment_facts", &json!([]));
    }

    let balance_before = stock.balance()?;
    let allocation = if is_full_stock {
        let response = exercise(case, session, stock.token(), &stock.source_fields())?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        stock.allocate("1").map_err(|e| format!("CSV_BLOCKED prerequisite stock allocation: {e}"))?
    };
    let reserved = only(array(&allocation, "stock_reservations")?, "sourcing reservations")?;
    let reserve_id = text(reserved, "stock_reservation_id")?;
    if is_full_stock {
        expect_field(&allocation, "orders", &json!([]))?;
        expect_field(&allocation, "work_item_status", &json!("COMPLETED"))?;
        expect_field(reserved, "quantity", &json!("5"))?;
        expect_field(reserved, "warehouse_id", &json!(stock.warehouse))?;
        expect_field(reserved, "sales_order_line_id", &json!(stock.line_id))?;
        let after = stock.balance()?;
        expect_field(&after, "on_hand_quantity", &balance_before["on_hand_quantity"])?;
        expect_field(&after, "available_quantity", &json!("0"))?;
        expect_field(&after, "reserved_quantity", &json!("5"))?;
        let shipments = stock.deliveries()?;
        let [row] = array(&shipments, "items")? else { return Err("expected one draft delivery".into()) };
        expect_field(row, "status", &json!("DRAFT"))?;
        let detail = stock.delivery(text(row, "id")?)?;
        let line = only(array(&detail, "lines")?, "draft delivery lines")?;
        expect_field(line, "quantity", &json!("5"))?;
        expect_field(line, "stock_reservation_id", &json!(reserve_id))?;
        for path in [
            "/admin/purchase-orders",
            "/admin/approval-instances?view=started&document_type=purchase_order&limit=20",
        ] {
            expect_field(&stock.get(path)?, "total", &json!(0))?;
        }
        return Ok(());
    }
    if case.id == "TC_630" {
        let response = exercise(case, session, stock.token(), &[("sales_order_line_id", &stock.line_id)])?;
        expect_field(&response, "success", &json!(true))?;
        let page = &response["data"];
        expect_field(page, "total", &json!(1))?;
        expect_field(page, "page", &json!(1))?;
        expect_field(page, "page_size", &json!(10))?;
        let row = only(array(page, "items")?, "active stock reservations")?;
        expect_field(row, "id", &json!(reserve_id))?;
        expect_field(row, "status", &json!("ACTIVE"))?;
        expect_field(row, "sales_order_line_id", &json!(stock.line_id))?;
        return expect_field(row, "warehouse_id", &json!(stock.warehouse));
    }
    let shipments = stock.deliveries()?;
    let id = text(only(array(&shipments, "items")?, "warehouse drafts")?, "id")?;
    match case.id.as_str() {
        "TC_539" | "TC_540" | "TC_2253" => arrangement(case, &stock, id),
        "TC_555" | "TC_556" | "TC_558" | "TC_2250" | "TC_2251" => delivery(case, &stock, id),
        _ => acceptance::run(case, &stock, id),
    }
}

fn arrangement(case: &Case, stock: &WarehouseShipment<'_>, id: &str) -> Result<()> {
    let path = format!("{DELIVERIES}/{id}/delivery-arrangements");
    let initial = stock.get(&path)?;
    let line = only(array(&initial, "lines")?, "delivery arrangement lines")?;
    let line_id = text(line, "line_id")?;
    let version = text(&initial, "version")?;
    if case.id == "TC_539" {
        let response = exercise(case, stock.session(), stock.token(), &[("delivery_id", id)])?;
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response["data"], "version", &json!(version))?;
        return expect_field(&response["data"]["lines"][0], "line_id", &json!(line_id));
    }

    if case.id == "TC_2253" {
        stock.set_address(id, &initial, "初次分配地址", "1")?;
    }
    let before = stock.get(&path)?;
    let vars = [
        ("delivery_id", id),
        ("delivery_line_id", line_id),
        ("arrangement_version", version),
        ("stale_arrangement_version", version),
    ];
    let response = exercise(case, stock.session(), stock.token(), &vars)?;
    let after = stock.get(&path)?;
    if case.id == "TC_2253" {
        failure(&response, "CONFLICT")?;
        return must(
            after == before && after["version"] != version,
            "stale write changed the current arrangement",
        );
    }

    expect_field(&response, "success", &json!(true))?;
    expect_field(&response, "data", &Value::Null)?;
    must(text(&after, "version")? != version, "address allocation did not change its version")?;
    let row = only(array(&after, "lines")?, "saved arrangement lines")?;
    expect_field(row, "line_id", &json!(line_id))?;
    let item = only(array(row, "allocations")?, "saved addresses")?;
    for (key, value) in [
        ("recipient", "测试收货人"),
        ("phone", "13800000000"),
        ("region_code", "440305"),
        ("address", "测试路1号"),
        ("quantity", "1"),
    ] {
        expect_field(item, key, &json!(value))?;
    }
    Ok(())
}

fn delivery(case: &Case, stock: &WarehouseShipment<'_>, id: &str) -> Result<()> {
    let initial = stock.delivery(id)?;
    if case.id == "TC_555" {
        let response = exercise(case, stock.session(), stock.token(), &[("delivery_id", id)])?;
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response["data"]["delivery"], "id", &json!(id))?;
        return expect_field(&response["data"]["delivery"], "sales_order_id", &json!(stock.sale_id));
    }
    if case.id == "TC_556" {
        let response = delivery_command(
            case,
            stock,
            id,
            &initial["delivery"]["version"],
            &initial["delivery"]["version"],
        )?;
        expect_field(&response, "success", &json!(true))?;
        let view = &stock.delivery(id)?["delivery"];
        must(
            view["version"] != initial["delivery"]["version"],
            "tracking write did not advance its version",
        )?;
        return expect_field(&view["tracking_entries"][0], "tracking_no", &json!("TEST-TRACK-001"));
    }
    stock.prepare_packing(id)?;
    let pre_post = stock.delivery(id)?;
    let balance_before = stock.balance()?;
    let before_ship =
        stock.get(&format!("/admin/stock-reservations?sales_order_line_id={}", stock.line_id))?;
    if case.id == "TC_2250" {
        let response = delivery_command(
            case,
            stock,
            id,
            &pre_post["delivery"]["version"],
            &initial["delivery"]["version"],
        )?;
        failure(&response, "CONFLICT")?;
        expect_field(&stock.delivery(id)?, "delivery", &pre_post["delivery"])?;
        let after = stock.get(&format!("/admin/stock-reservations?sales_order_line_id={}", stock.line_id))?;
        return expect_field(&after, "items", &before_ship["items"]);
    }
    if case.id == "TC_2251" {
        stock.post(id)?;
    }
    let before_repeat = stock.delivery(id)?;
    let before_repeat_balance = stock.balance()?;
    let response = delivery_command(
        case,
        stock,
        id,
        &before_repeat["delivery"]["version"],
        &initial["delivery"]["version"],
    )?;
    if case.id == "TC_2251" {
        failure(&response, "CONFLICT")?;
        expect_field(&stock.delivery(id)?, "delivery", &before_repeat["delivery"])?;
        return expect_field(
            &stock.balance()?,
            "on_hand_quantity",
            &before_repeat_balance["on_hand_quantity"],
        );
    }
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response["data"], "status", &json!("SHIPPED"))?;
    let after = stock.balance()?;
    expect_field(&balance_before, "on_hand_quantity", &json!("1"))?;
    expect_field(&after, "on_hand_quantity", &json!("0"))?;
    expect_field(&after, "reserved_quantity", &json!("0"))?;
    let eligibility = stock.get(&format!("{ACCEPTANCES}/eligible?sales_order_id={}", stock.sale_id))?;
    expect_field(
        &eligibility["sales_lines"][0]["fulfillment_facts"][0],
        "net_successful_quantity",
        &json!("1"),
    )
}

fn delivery_command(
    case: &Case,
    stock: &WarehouseShipment<'_>,
    id: &str,
    current: &Value,
    stale: &Value,
) -> Result<Value> {
    let method = &case.method;
    let url = render(&case.url, &[("delivery_id", id), ("shipped_delivery_id", id)])?;
    let mut payload: Value =
        serde_json::from_str(&render(&case.payload, &[("sales_order_line_id", &stock.line_id)])?)?;
    payload["version"] = if case.id == "TC_2250" { stale.clone() } else { current.clone() };
    stock.session().request(method, &url, Some(stock.token()), Some(&payload), case.expected_status)
}

pub(in crate::cases) struct WarehouseShipment<'a> {
    pub(in crate::cases) sales: SalesFixture<'a>,
    pub(in crate::cases) sale_id: String,
    pub(in crate::cases) line_id: String,
    pub(in crate::cases) warehouse: String,
    pub(in crate::cases) stock_basis: Value,
    balance_id: String,
}

impl<'a> WarehouseShipment<'a> {
    pub(in crate::cases) fn new(session: &'a TestSession, quantity: &str) -> Result<Self> {
        Self::with_price(session, quantity, "20.00")
    }

    pub(in crate::cases) fn with_price(
        session: &'a TestSession,
        quantity: &str,
        price: &str,
    ) -> Result<Self> {
        Self::with_price_and_stock(session, quantity, price, quantity)
    }

    pub(in crate::cases) fn with_price_and_stock(
        session: &'a TestSession,
        quantity: &str,
        price: &str,
        inventory: &str,
    ) -> Result<Self> {
        Self::with_price_stock_and_tax(session, quantity, price, inventory, "0.13")
    }

    pub(in crate::cases) fn with_price_stock_and_tax(
        session: &'a TestSession,
        quantity: &str,
        price: &str,
        inventory: &str,
        tax: &str,
    ) -> Result<Self> {
        let sales = SalesFixture::new(session)?;
        let mut draft = sales.editable_draft(quantity.parse()?);
        draft["lines"][0]["goods"]["unit_price_gross"] = json!(price);
        for field in ["sales_tax_rate", "input_tax_rate", "tax_rate"] {
            draft["lines"][0][field] = json!(tax);
        }
        Self::with_sale_draft(sales, "IT-WAREHOUSE-SALE", &draft, inventory)
    }

    pub(in crate::cases) fn with_sale_draft(
        sales: SalesFixture<'a>,
        order_no: &str,
        draft: &Value,
        inventory: &str,
    ) -> Result<Self> {
        let session = sales.base.session;
        let warehouse = WarehouseApi { session, token: &sales.base.token };
        let wh = warehouse.create_warehouse("IT-SHIPPING", &warehouse.root_id()?)?;
        let warehouse = text(&wh, "id")?.to_owned();
        let balance = session.seed_stock(&warehouse, text(&sales.sku, "id")?, inventory)?;
        let sale = sales.create_effective_with_draft(order_no, draft)?;
        let sale_id = text(&sale, "id")?.to_owned();
        let bases = sales.base.request("GET", &format!("{BASIS}?sales_order_id={sale_id}"), None)?;
        let stock_basis = bases
            .as_array()
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|row| row["source_type"] == "EXISTING_STOCK" && row["warehouse_id"] == warehouse)
            })
            .ok_or_else(|| format!("eligible sales sourcing did not expose the seeded stock basis: {bases}"))?
            .clone();
        let line_id =
            text(only(array(&stock_basis, "lines")?, "stock sourcing lines")?, "sales_order_line_id")?
                .to_owned();
        Ok(Self { sales, sale_id, line_id, warehouse, stock_basis, balance_id: balance.balance_id })
    }

    fn source_fields(&self) -> [(&str, &str); 5] {
        [
            ("sourcing_work_item_id", self.stock_basis["work_item_id"].as_str().unwrap_or_default()),
            ("sales_order_id", &self.sale_id),
            ("sales_order_line_id", &self.line_id),
            ("stock_basis_id", self.stock_basis["basis_id"].as_str().unwrap_or_default()),
            ("expected_delivery_date", DELIVERY_DATE),
        ]
    }

    pub(in crate::cases) fn allocate(&self, quantity: &str) -> Result<Value> {
        self.sales.base.request("POST",SOURCING,Some(&json!({
            "work_item_id":text(&self.stock_basis,"work_item_id")?,"sales_order_id":self.sale_id,
            "lines":[{"sales_order_line_id":self.line_id,"basis_id":text(&self.stock_basis,"basis_id")?,
                "source_type":"EXISTING_STOCK","quantity":quantity,"expected_delivery_date":DELIVERY_DATE}],
            "idempotency_key":"it-source-stock",
        })))
    }

    fn session(&self) -> &TestSession {
        self.sales.base.session
    }
    fn token(&self) -> &str {
        &self.sales.base.token
    }

    pub(in crate::cases) fn get(&self, path: &str) -> Result<Value> {
        data(self.session(), self.token(), path)
    }

    pub(in crate::cases) fn deliveries(&self) -> Result<Value> {
        self.get(&format!("{DELIVERIES}?sales_order_id={}&page=1&page_size=10", self.sale_id))
    }

    pub(in crate::cases) fn delivery(&self, id: &str) -> Result<Value> {
        self.get(&format!("{DELIVERIES}/{id}"))
    }

    pub(in crate::cases) fn balance(&self) -> Result<Value> {
        Ok(self.get(&format!("/admin/stock-balances/{}", self.balance_id))?["balance"].clone())
    }

    fn set_address(&self, id: &str, current: &Value, name: &str, quantity: &str) -> Result<()> {
        set_delivery_address(&self.sales.base, id, current, name, quantity)
    }

    pub(in crate::cases) fn prepare_packing(&self, id: &str) -> Result<()> {
        self.prepare_packing_quantity(id, "1")
    }

    pub(in crate::cases) fn prepare_packing_quantity(&self, id: &str, quantity: &str) -> Result<()> {
        prepare_delivery_packing(&self.sales.base, id, quantity)
    }

    pub(in crate::cases) fn post(&self, id: &str) -> Result<Value> {
        post_delivery(&self.sales.base, id)
    }
}

fn set_delivery_address(
    base: &CommerceFixture<'_>,
    id: &str,
    current: &Value,
    name: &str,
    quantity: &str,
) -> Result<()> {
    let path = format!("{DELIVERIES}/{id}/delivery-arrangements");
    base.request("PUT",&path,Some(&json!({
        "expected_version":text(current,"version")?,"reason":"集成测试准备收货地址","reset_packages":false,
        "lines":[{"line_id":text(&current["lines"][0],"line_id")?,"allocations":[
            {"recipient":name,"phone":"13800000000","region_code":"440305","address":"测试路1号","quantity":quantity}
        ]}],
    })))?;
    Ok(())
}

pub(in crate::cases) fn prepare_delivery_packing(
    base: &CommerceFixture<'_>,
    id: &str,
    quantity: &str,
) -> Result<()> {
    let current = base.request("GET", &format!("{DELIVERIES}/{id}/delivery-arrangements"), None)?;
    set_delivery_address(base, id, &current, "测试收货人", quantity)?;
    let path = format!("{DELIVERIES}/{id}");
    let ready = base.request("GET", &path, None)?;
    let address = &ready["address_snapshot"];
    let key = text(only(array(address, "destinations")?, "delivery destinations")?, "key")?;
    let line = text(only(array(&ready, "lines")?, "delivery lines")?, "id")?;
    let items = json!([{"delivery_line_id":line,"quantity":quantity}]);
    base.request("PUT",&path,Some(&json!({
        "version":ready["delivery"]["version"],
        "packing":{"source_version":text(address,"source_version")?,
            "dispatch":[{"destination_key":key,"items":items}],
            "packages":[{"id":"box-1","destination_key":key,"carrier":"测试承运商","tracking_no":"IT-TRACK","items":items}]}
    })))?;
    Ok(())
}

pub(in crate::cases) fn post_delivery(base: &CommerceFixture<'_>, id: &str) -> Result<Value> {
    let path = format!("{DELIVERIES}/{id}");
    let record = base.request("GET", &path, None)?;
    base.request("POST", &format!("{path}/post"), Some(&json!({"version":record["delivery"]["version"]})))
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key].as_str().filter(|v| !v.is_empty()).ok_or_else(|| format!("missing text {key}: {value}").into())
}

fn array<'a>(value: &'a Value, key: &str) -> Result<&'a [Value]> {
    value[key].as_array().map(Vec::as_slice).ok_or_else(|| format!("missing array {key}: {value}").into())
}

fn only<'a>(items: &'a [Value], what: &str) -> Result<&'a Value> {
    match items {
        [item] => Ok(item),
        _ => Err(format!("expected one {what}, found {}", items.len()).into()),
    }
}

fn must(condition: bool, message: &str) -> Result<()> {
    if condition { Ok(()) } else { Err(message.to_owned().into()) }
}

const CONTRACTS: &[(&str, &str, &str)] = &[
    ("fulfillment", "TC_539", "success=true，以当前发货任务经办人调用，data 返回该单可编辑收货安排和版本"),
    (
        "fulfillment",
        "TC_540",
        "由当前发货任务经办人操作仅含一条可编辑发货明细的本地发货草稿，可安排数量不少于 1，且未登记包裹。先按 TC_539 读取 data.version 和 data.lines 中的发货明细 line_id，再保存地址。返回 success=true、data=null；重读同一发货任务，核对版本已变化且同一发货明细的地址分配与请求一致",
    ),
    (
        "fulfillment",
        "TC_553",
        "success=true，前置为可发货销售单和可用仓库，data 返回仓发草稿，库存尚未过账扣减",
    ),
    ("fulfillment", "TC_555", "success=true，data 返回对应的业务数据"),
    ("fulfillment", "TC_556", "success=true，前置为可编辑发货草稿，data 返回更新后的物流信息与版本"),
    (
        "fulfillment",
        "TC_558",
        "success=true，前置为待过账仓发草稿及足量预占，data 返回已过账发货单，库存、预占与已发数量同步更新",
    ),
    ("fulfillment", "TC_580", "success=true，data 返回该销售单行、可验收履约事实、可验收数量与验收历史"),
    (
        "fulfillment",
        "TC_585",
        "success=false，code=INVALID_REQUEST，行分配合计应等于通过数量，未新增验收过账记录",
    ),
    (
        "fulfillment",
        "TC_2250",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查发货状态和库存预占仍为最新版本",
    ),
    (
        "fulfillment",
        "TC_2251",
        "success=false，code=CONFLICT，已有成功发货记录时重复调用，拒绝状态迁移，仓库流水与销售已发数量不重复",
    ),
    (
        "fulfillment",
        "TC_2253",
        "按 TC_540 成功更新同一发货任务的收货安排，再使用保存前的安排版本提交，发货明细 ID 仍取该任务。success=false，code=CONFLICT，回读保留最新版本和地址分配",
    ),
    (
        "fulfillment",
        "TC_2270",
        "success=true，data 中包含销售行但没有可确认履约来源，剩余可立即验收的数量为零",
    ),
    (
        "inventory",
        "TC_630",
        "success=true，status=200，data.items 仅含授权范围、指定销售明细的 ACTIVE 预占记录及分页信息",
    ),
    (
        "purchase_order",
        "TC_3451",
        "同一开放任务仅有一条待供 5 件的实物行，指定仓库 SKU 可用 5、预占 0，无既有仓发草稿；使用任务返回的现有库存依据及有效交期。success=true，data.orders=[]，stock_reservations 仅一条，属于该行和仓库且数量 5，work_item_status=COMPLETED。回查库存可用 0、预占 5、实存不变；一笔建立预占的流水、一份 5 件仓发草稿，采购单和采购审批均为零。",
    ),
    (
        "fulfillment",
        "TC_578",
        "success=true，前置为可验收销售单，data 返回验收草稿和数量，未产生验收过账影响",
    ),
    (
        "fulfillment",
        "TC_583",
        "success=true，前置为可验收销售单当前版本并有足量履约来源，data 返回已过账验收及剩余可验收事实",
    ),
    (
        "fulfillment",
        "TC_584",
        "先用相同幂等键执行成功再重试。success=true，返回原验收结果，累计验收数量只增加一次",
    ),
    ("fulfillment", "TC_587", "success=true，data 返回对应的业务数据"),
    (
        "fulfillment",
        "TC_588",
        "success=true，前置为验收草稿并有足量已确认履约，data 返回已过账验收，分配与验收数量守恒",
    ),
    ("fulfillment", "TC_589", "success=false，code=CONFLICT，既有验收和分配未重复过账"),
    (
        "fulfillment",
        "TC_591",
        "success=true，前置为支持冲正的已过账验收，data 返回反向验收单，已有原验收事实保留",
    ),
    ("fulfillment", "TC_593", "返回归属当前业务记录的凭证文件，文件类型和内容与夹具一致"),
    (
        "fulfillment",
        "TC_2265",
        "success=true，修改已存在验收草稿，使用该草稿和销售单当前版本，确认最终验收分配并过账。返回原验收 ID 和剩余可验收余额",
    ),
    (
        "fulfillment",
        "TC_2266",
        "success=false，code=CONFLICT，前置为销售单已变化。拒绝旧版本，全事务未建立新验收或分配",
    ),
    (
        "fulfillment",
        "TC_2267",
        "success=false，code=CONFLICT，原命令已成功，重复使用命令键更换凭证被拒绝，原验收证据和分配保留",
    ),
    (
        "fulfillment",
        "TC_2268",
        "success=true，前置为相同账号用相同幂等键成功冲正，返回原反向验收单且只存在一份反向分配",
    ),
    (
        "fulfillment",
        "TC_2269",
        "success=false，code=CONFLICT，使用已被成功写入取代的版本，复查原验收和反向记录仍为最新版本",
    ),
];
