use super::*;
use crate::cases::fulfillment::WarehouseShipment;
use crate::cases::warehouse::WarehouseApi;

const QUEUE: &str = "/admin/work-items/fulfillment-queue";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = WarehouseShipment::with_price_and_stock(session, "1", "20.00", "30")?;
    let root = &fixture.sales.base.token;
    fixture.allocate("1")?;
    let delivery_list = fixture.deliveries()?;
    let [delivery] = array(&delivery_list, "items")? else {
        return Err("expected one warehouse delivery".into());
    };
    let delivery_id = text(delivery, "id")?;
    fixture.prepare_packing(delivery_id)?;
    if case.id == "TC_1532" {
        let response = exercise(case, session, Some(root), &[("warehouse_id", &fixture.warehouse)])?;
        ok(&response)?;
        let data = &response["data"];
        let [task] = array(data, "items")? else {
            return Err(format!("expected one active packing operation: {data}").into());
        };
        expect_field(task, "operation_id", &json!(delivery_id))?;
        expect_field(task, "warehouse_id", &json!(fixture.warehouse))?;
        text(task, "work_item_id")?;
        expect_field(data, "total", &json!(1))?;
        ensure(!array(data, "metrics")?.is_empty(), "matching fulfillment queue omitted metrics")?;
        ensure(
            array(data, "visible_types")?.iter().any(|kind| *kind == task["operation_type"]),
            "returned operation is absent from actor's visible types",
        )?;
        text(data, "scope_version")?;
        let api = WarehouseApi { session, token: root };
        let other = api.create_warehouse("IT-OTHER-FULFILLMENT-QUEUE", &api.root_id()?)?;
        let comparison = get_data(
            session,
            root,
            &format!("{QUEUE}?warehouse_id={}&page=1&page_size=10", text(&other, "id")?),
        )?;
        return expect_field(&comparison, "total", &json!(0));
    }
    if case.id == "TC_3391" {
        for serial in 2..=11 {
            let sale =
                fixture.sales.create_effective(&format!("IT-WAREHOUSE-QUEUE-CONTROL-{serial:02}"), 1)?;
            let sale_id = text(&sale, "id")?;
            let path = format!("/admin/purchase-creation-bases?sales_order_id={sale_id}");
            let bases = fixture.sales.base.request("GET", &path, None)?;
            let rows = bases.as_array().ok_or("sales sourcing page must be an array")?;
            let warehouse_basis = rows
                .iter()
                .find(|row| {
                    row["warehouse_id"] == fixture.warehouse && row["source_type"] == "EXISTING_STOCK"
                })
                .ok_or("fixture warehouse stock does not appear in the additional sales sourcing page")?;
            let [line] = array(warehouse_basis, "lines")? else {
                return Err("expected one stock sourcing line".into());
            };
            fixture.sales.base.request("POST", "/admin/purchase-orders/from-sourcing", Some(&json!({
                "work_item_id":warehouse_basis["work_item_id"], "sales_order_id":sale_id, "idempotency_key":format!("it-multi-fulfill-sourcing-{serial}"),
                "lines":[{"sales_order_line_id":line["sales_order_line_id"],"basis_id":warehouse_basis["basis_id"],
                    "source_type":"EXISTING_STOCK", "quantity":"1", "expected_delivery_date":"2027-02-01"}],
            })))?;
            let list =
                get_data(session, root, &format!("/admin/deliveries?sales_order_id={sale_id}&page_size=10"))?;
            let [delivery] = array(&list, "items")? else {
                return Err("expected one delivery per additional sale".into());
            };
            fixture.prepare_packing(text(delivery, "id")?)?;
        }
    }
    let first = get_data(session, root, &format!("{QUEUE}?page=1&page_size=10"))?;
    let first_page = array(&first, "items")?;
    let context = text(&first, "queue_context_id")?;
    let scope = text(&first, "scope_version")?;
    if case.id == "TC_3392" {
        let live = find(first_page, "operation_id", delivery_id)?;
        let task_id = text(live, "work_item_id")?;
        fixture.post(delivery_id)?;
        let task = get_data(session, root, &format!("/admin/work-items/{task_id}"))?;
        ensure(
            task["task_version"] != live["task_version"],
            "warehouse posting did not change the open fulfillment task revision",
        )?;
        let denied = exercise(case, session, Some(root), &[("stale_scope_version", scope)])?;
        failed(&denied, "DATA_SCOPE_CHANGED")?;
        return ensure(
            text(&denied, "errorMessage")?.contains("刷新"),
            "stale queue error omitted refresh instruction",
        );
    }
    expect_field(&first, "total", &json!(11))?;
    ensure(first_page.len() == 10, "first page did not contain ten genuine open fulfillment tasks")?;
    let response =
        exercise(case, session, Some(root), &[("queue_context_id", context), ("scope_version", scope)])?;
    ok(&response)?;
    let second = &response["data"];
    expect_field(second, "page", &json!(2))?;
    expect_field(second, "metrics", &first["metrics"])?;
    expect_field(second, "total", &first["total"])?;
    let [next] = array(second, "items")? else {
        return Err("expected one operation on the second page".into());
    };
    ensure(
        first_page.iter().all(|row| row["work_item_id"] != next["work_item_id"]),
        "fulfillment pagination duplicated an open task",
    )
}
