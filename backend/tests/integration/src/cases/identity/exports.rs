use std::io::{Cursor, Read};

use base64::prelude::{BASE64_STANDARD, Engine as _};
use zip::ZipArchive;

use super::transfers::{DATA_TRANSFER_TRIALS, REQUEST_ID, TRANSFERS, create_transfer, private_body};
use super::*;
use crate::cases::commerce::contracts::archive_for_customer;
use crate::cases::commerce::fixtures::{
    CUSTOMER_NAME, CommerceFixture, PRODUCT_NAME, SKU_CODE, SalesFixture,
};
use crate::cases::finance::purchase_fixtures::{PendingPurchase, create_purchase_supplier, expense_body};
use crate::cases::finance::receipt_fixtures::ReceiptFixture;
use crate::cases::fulfillment::WarehouseShipment;
use crate::cases::inventory::Stock;
use crate::cases::supplier::fulfilled_for_settlement;
use crate::cases::warehouse::WarehouseApi;

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let _serial = DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|error| error.into_inner());
    match case.id.as_str() {
        "TC_2533" => sales(case, session),
        "TC_2534" => purchase(case, session),
        "TC_2535" => contract(case, session),
        "TC_2536" | "TC_2537" | "TC_2538" => stock(case, session),
        "TC_2539" => reservation(case, session),
        "TC_2540" => supplier_fulfillment(case, session),
        "TC_2541" | "TC_2542" | "TC_2543" | "TC_2544" | "TC_2545" | "TC_2546" => finance(case, session),
        "TC_2552" | "TC_2553" => master_data(case, session),
        "TC_2554" | "TC_2555" | "TC_2562" | "TC_2563" => pool(case, session),
        "TC_2576" => no_customer_scope(case, session),
        "TC_765" | "TC_2599" => historical_result(case, session),
        "TC_2583" => source_write_failure(case, session),
        id => Err(format!("unrecognized transfer export case {id}").into()),
    }
}

fn source_write_failure(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let visible = get_data(session, &base.token, "/admin/customers?page_size=20")?;
    find(array(&visible, "items")?, "id", &base.customer_id)?;
    let initial = get_data(session, &base.token, TRANSFERS)?;
    expect_field(&initial, "total", &json!(0))?;
    session.fail_next_fixture_put()?;
    let rejected = exercise(case, session, Some(&base.token), &[("transfer_request_id", REQUEST_ID)])?;
    failed(&rejected, "INTERNAL_ERROR")?;
    expect_field(&rejected, "data", &Value::Null)?;
    let after = get_data(session, &base.token, TRANSFERS)?;
    ensure(
        after["items"] == initial["items"] && after["total"] == initial["total"],
        "source storage failure registered a formal file task",
    )?;
    let retried = create_transfer(session, &base.token, REQUEST_ID, "customers", json!({}))?;
    let current = get_data(session, &base.token, TRANSFERS)?;
    let [saved] = array(&current, "items")? else { return Err("expected one file task after retry".into()) };
    expect_field(saved, "id", &retried["id"])
}

fn historical_result(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let job = create_transfer(session, &base.token, REQUEST_ID, "customers", json!({}))?;
    let exported = result(session, &base.token, &job)?;
    expect_field(&exported["metadata"], "row_count", &json!(1))?;
    let id = text(&job, "id")?;
    let (operation, code) = if case.id == "TC_765" {
        ("expire_result", "BUSINESS_RULE_BLOCKED")
    } else {
        ("remove_result_reference", "NOT_FOUND")
    };
    session.change_data_transfer_fixture(&base.account, id, operation)?;
    let saved = get_data(session, &base.token, &format!("{TRANSFERS}/{id}"))?;
    expect_field(&saved, "status", &json!("succeeded"))?;
    if case.id == "TC_2599" {
        expect_field(&saved, "result_expires_at", &exported["metadata"]["expires_at"])?;
    }
    let rejected = exercise(case, session, Some(&base.token), &[("transfer_id", id)])?;
    failed(&rejected, code)?;
    expect_field(&rejected, "data", &Value::Null)
}

pub(super) fn result(session: &TestSession, token: &str, job: &Value) -> Result<Value> {
    text(job, "id")?;
    expect_field(job, "domain_job_type", &json!("DATA_TRANSFER"))?;
    expect_field(job, "status", &json!("pending"))?;
    let id = text(job, "id")?;
    ensure(session.tick_data_transfer()? == 1, "worker did not select the submitted file task")?;
    let job_path = format!("{TRANSFERS}/{id}");
    let completed = get_data(session, token, &job_path)?;
    expect_field(&completed, "status", &json!("succeeded"))?;
    let authorization = format!("Bearer {token}");
    let result_path = format!("{job_path}/result");
    let response = session.send("GET", &result_path, &[("Authorization", &authorization)], None)?;
    response.expect_status("GET", &result_path, 200)?;
    let result = private_body(&response)?["data"].clone();
    expect_field(&result["metadata"], "completed_at", &completed["finished_at"])?;
    expect_field(&result["metadata"], "expires_at", &completed["result_expires_at"])?;
    Ok(result)
}

pub(super) fn export(
    case: &Case,
    session: &TestSession,
    token: &str,
    args: &[(&str, &str)],
) -> Result<Value> {
    let mut vars = vec![("transfer_request_id", REQUEST_ID)];
    vars.extend_from_slice(args);
    let request = exercise(case, session, Some(token), &vars)?;
    ok(&request)?;
    let result = result(session, token, &request["data"])?;
    let submitted: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    expect_field(&result["metadata"], "kind", &submitted["kind"])?;
    Ok(result)
}

pub(super) fn csv_rows(result: &Value, headers: &[&str]) -> Result<Vec<csv::StringRecord>> {
    ensure(text(result, "file_name")?.ends_with(".csv"), "export filename must end in .csv")?;
    ensure(text(result, "content_type")?.starts_with("text/csv"), "file result must have CSV media type")?;
    let bytes = BASE64_STANDARD.decode(text(result, "content_base64")?)?;
    let mut reader = csv::Reader::from_reader(bytes.as_slice());
    let actual = reader.headers()?;
    ensure(actual.iter().eq(headers.iter().copied()), &format!("unexpected export columns {actual:?}"))?;
    let rows = reader.records().collect::<std::result::Result<Vec<_>, _>>()?;
    expect_field(&result["metadata"], "row_count", &json!(rows.len()))?;
    Ok(rows)
}

fn sales(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SalesFixture::new(session)?;
    let base = &fixture.base;
    let chosen = "IT-EXPORT-CUSTOMER-SALE";
    let excluded = "IT-EXPORT-OTHER-CUSTOMER-SALE";
    fixture.create_draft(chosen, 4)?;
    let company = base.request("POST", "/admin/parties", Some(&json!({
        "party_no":"IT-EXPORT-COMPARISON-PARTY", "legal_name":"导出对照客户", "change_reason":"导出筛选测试",
    })))?;
    let customer = base.request(
        "POST",
        "/admin/customers",
        Some(&json!({
            "party_id":company["id"], "customer_no":"IT-EXPORT-COMPARISON-CUSTOMER",
            "valid_from":"2026-01-01", "change_reason":"导出筛选测试",
        })),
    )?;
    base.request(
        "POST",
        "/admin/sales-orders",
        Some(&json!({
            "order_no":excluded, "business_type":"GOODS_SERVICE", "customer_id":customer["id"],
            "idempotency_key":"it-create-comparison-order", "intent":"SAVE_DRAFT",
            "evidence_file_asset_ids":[fixture.evidence_id], "draft":fixture.editable_draft(1),
        })),
    )?;
    let result = export(case, session, &base.token, &[("customer_id", &base.customer_id)])?;
    let rows = csv_rows(
        &result,
        &[
            "销售单号",
            "客户",
            "合同",
            "业务性质",
            "状态",
            "创建来源",
            "成交金额（含税）",
            "负责人",
            "提交时间",
        ],
    )?;
    ensure(
        rows.len() == 1 && rows[0].get(0) == Some(chosen) && rows[0].get(1) == Some(CUSTOMER_NAME),
        &format!("sales export did not isolate the selected customer and order: {rows:?}"),
    )
}

fn purchase(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let admin = &sales.base.token;
    let order = sales.create_effective("IT-EXPORT-PURCHASE-SALE", 10)?;
    let purchase = PendingPurchase::from_expense(session, admin, text(&order, "id")?)?;
    purchase.approve(&purchase.decision("it-approve-export-purchase")?)?;
    let approved = purchase.verify_approved("106.00")?;
    let number = text(&approved.order, "purchase_no")?;
    let mut comparison_expense = expense_body(&purchase.supplier_id);
    comparison_expense["idempotency_key"] = json!("it-export-comparison-expense");
    let comparison = sales.base.request(
        "POST",
        &format!("/admin/sales-orders/{}/expense-purchases", text(&order, "id")?),
        Some(&comparison_expense),
    )?;
    let comparison = get_data(
        session,
        admin,
        &format!("/admin/purchase-orders/{}", text(&comparison, "purchase_order_id")?),
    )?;
    ensure(
        comparison["purchase_no"] != number,
        "expected unrelated purchase with a different purchase number",
    )?;

    let result = export(case, session, admin, &[("purchase_order_no", number)])?;
    let rows = csv_rows(
        &result,
        &[
            "采购单号",
            "状态",
            "供应商",
            "销售单号",
            "销售",
            "客户名称",
            "类型",
            "含税金额",
            "付款",
            "履约",
            "负责人",
        ],
    )?;
    ensure(
        rows.len() == 1 && rows[0].get(0) == Some(number),
        &format!("purchase export did not isolate the matching purchase number: {rows:?}"),
    )
}

fn stock(case: &Case, session: &TestSession) -> Result<()> {
    let stock = Stock::new(session)?;
    let api = WarehouseApi { session, token: &stock.admin };
    let warehouse = api.create_warehouse("IT-EXPORT-OTHER-WAREHOUSE", &api.root_id()?)?;
    let other = text(&warehouse, "id")?;
    let balance = stock.get(&format!("/admin/stock-balances/{}", stock.balance))?;
    let sku = text(&balance["balance"], "sku_id")?;
    let comparison = session.seed_stock(other, sku, "17")?;
    let (headers, check): (&[&str], &[(usize, &str)]) = match case.id.as_str() {
        "TC_2536" => (&["仓库", "SKU", "现存", "预占", "可用"], &[(2, "5"), (4, "5")]),
        "TC_2537" => {
            (&["仓库", "SKU", "类型", "数量", "经办人"], &[(0, &stock.warehouse), (1, sku), (3, "5")])
        },
        "TC_2538" => {
            stock.configure_approval()?;
            stock.draft("IT-EXPORT-STOCK-ADJUSTMENT", 1)?;
            ok(&session.request("POST", "/admin/stock-adjustments", Some(&stock.admin), Some(&json!({
                "adjustment_no":"IT-EXPORT-ADJUSTMENT-COMPARISON", "balance_id":comparison.balance_id,
                "expected_balance_version":comparison.version, "warehouse_id":other,
                "reason_type":"STOCK_GAIN", "lines":[{"sku_id":sku, "quantity":"2", "direction":"INCREASE"}],
                "note":"导出范围对照", "occurred_at":1796000000,
            })), 200)?)?;
            (
                &["调整单", "仓库", "经办人", "申请人", "当前审批人", "状态"],
                &[(0, "IT-EXPORT-STOCK-ADJUSTMENT"), (1, &stock.warehouse)],
            )
        },
        _ => return Err("unrecognized stock export".into()),
    };
    let file = export(case, session, &stock.admin, &[("warehouse_id", &stock.warehouse)])?;
    let rows = csv_rows(&file, headers)?;
    ensure(
        rows.len() == 1
            && check.iter().all(|&(column, value)| {
                rows[0].get(column).is_some_and(|actual| {
                    actual == value || (value == "5" && actual.parse::<f64>() == Ok(5.0))
                })
            }),
        &format!("stock export includes unexpected warehouse data: {rows:?}"),
    )
}

fn finance(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let headers: &[&str] = match case.id.as_str() {
        "TC_2541" => &[
            "子账",
            "销售单",
            "获授权已核销",
            "整单金额",
            "整单已核销",
            "未分配",
            "超收待退",
            "超开待红票",
            "状态",
            "范围版本",
        ],
        "TC_2542" => &["回款单号", "获授权已分配", "整单金额", "整单已分配", "未分配", "状态", "范围版本"],
        "TC_2543" => &["发票号码", "获授权已分配", "整单金额", "整单已分配", "未分配", "状态", "范围版本"],
        "TC_2544" => &[
            "子账",
            "采购单",
            "获授权已核销",
            "整单金额",
            "整单已核销",
            "未分配",
            "超付待退",
            "超收待进项红票",
            "状态",
            "范围版本",
        ],
        "TC_2545" => &["付款单号", "获授权已分配", "整单金额", "整单已分配", "未分配", "状态", "范围版本"],
        "TC_2546" => &["分配", "进项发票", "应付子账", "获授权分配", "整单分配", "范围版本"],
        _ => return Err("unrecognized finance export".into()),
    };
    let receipt_number = "IT-EXPORT-RECEIPT";
    let receipt_amount = "37.25";
    if case.id == "TC_2542" {
        let sales = SalesFixture::new(session)?;
        let sale = sales.create_effective("IT-EXPORT-RECEIPT-SALE", 10)?;
        let receipt = ReceiptFixture::for_sale(session, &admin, &sale)?;
        receipt.posted(receipt_number, receipt_amount, "it-export-post-receipt")?;
    }
    let file = export(case, session, &admin, &[])?;
    let rows = csv_rows(&file, headers)?;
    if case.id == "TC_2542" {
        ensure(
            rows.len() == 1
                && rows[0].get(0) == Some(receipt_number)
                && rows[0].get(2).and_then(|amount| amount.parse::<f64>().ok()) == Some(37.25),
            &format!("receipt export omitted the posted receipt or amount: {rows:?}"),
        )?;
    }
    Ok(())
}

fn master_data(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let (number, name) = if case.id == "TC_2552" {
        base.product()?;
        let products = base.request("GET", "/admin/products?page=1&page_size=20", None)?;
        let product = find(array(&products, "items")?, "name", PRODUCT_NAME)?;
        (text(product, "product_no")?.to_owned(), PRODUCT_NAME)
    } else {
        create_purchase_supplier(session, &base.token, "transfer")?;
        ("IT-F-S-transfer".to_owned(), "集成测试财务供应商 transfer")
    };
    let file = export(case, session, &base.token, &[])?;
    let rows = csv_rows(
        &file,
        &[
            "资料编号",
            "名称",
            "版本",
            "启用状态",
            "版本状态",
            "生效开始",
            "生效结束",
            "不可用原因",
            "业务事实",
        ],
    )?;
    let row = rows
        .iter()
        .find(|row| row.get(0) == Some(number.as_str()) && row.get(1) == Some(name))
        .ok_or_else(|| format!("fixture master record missing from export: {rows:?}"))?;
    ensure(
        row.get(2).is_some_and(|field| !field.is_empty())
            && row.get(3).is_some_and(|field| !field.is_empty()),
        "export omitted the master record revision or lifecycle",
    )?;
    if case.id == "TC_2553" {
        let facts = row.get(8).ok_or("supplier facts column is absent")?;
        for expected in ["结算方式：monthly", "付款条件：PERIOD_MONTH_15", "发票类型：vat_special"]
        {
            ensure(
                facts.contains(expected),
                &format!("supplier business facts omitted {expected}: {facts}"),
            )?;
        }
        ensure(!facts.contains("99900001234"), "supplier export exposed the private bank account")?;
    }
    Ok(())
}

fn pool(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let sku = base.product()?;
    let vars = [("sellable_sku_id", text(&sku, "id")?)];
    if case.id == "TC_2562" {
        let before = get_data(session, &base.token, TRANSFERS)?;
        let body =
            exercise(case, session, Some(&base.token), &[("transfer_request_id", REQUEST_ID), vars[0]])?;
        failed(&body, "INVALID_REQUEST")?;
        return ensure(
            get_data(session, &base.token, TRANSFERS)? == before,
            "duplicate SKU submitted a transfer",
        );
    }
    let other = additional_sellable(&base)?;
    let other_id = text(&other, "id")?;
    let available = get_data(session, &base.token, "/admin/sellable-skus?page_size=20")?;
    for id in [vars[0].1, other_id] {
        find(array(&available, "items")?, "sku_id", id)?;
    }
    if case.id == "TC_2563" {
        let denied = exercise(
            case,
            session,
            Some(&base.token),
            &[("transfer_request_id", REQUEST_ID), vars[0], ("other_sellable_sku_id", other_id)],
        )?;
        failed(&denied, "CONFLICT")?;
        ensure(
            text(&denied, "errorMessage")?.contains("重新选择"),
            "filtered SKU conflict lacks a re-selection hint",
        )?;
        return expect_field(&get_data(session, &base.token, TRANSFERS)?, "total", &json!(0));
    }
    let file = export(case, session, &base.token, &vars)?;
    let internal = case.id == "TC_2554";
    expect_field(
        &file,
        "file_name",
        &json!(if internal { "公司商品池-对内版.xlsx" } else { "公司商品池-对外版.xlsx" }),
    )?;
    expect_field(&file["metadata"], "row_count", &json!(1))?;
    let bytes = BASE64_STANDARD.decode(text(&file, "content_base64")?)?;
    let mut workbook = ZipArchive::new(Cursor::new(bytes))?;
    let mut strings = String::new();
    workbook.by_name("xl/sharedStrings.xml")?.read_to_string(&mut strings)?;
    let mut table = String::new();
    workbook.by_name("xl/tables/table1.xml")?.read_to_string(&mut table)?;
    let public = [
        "主图",
        "商品名称",
        "规格",
        "SKU 编号",
        "市场价（含税）",
        "商品类型",
        "基础单位",
        "条码",
        "需求数量",
        "销售价",
        "需求备注",
        "询价说明",
        "单位编码",
        "配送关联",
    ];
    let private =
        ["SPU 编号", "一件代发价（含税）", "集采价（含税）", "集采起订量", "供应商编号", "供应保障"];
    ensure(
        public.iter().all(|header| table.contains(&format!("name=\"{header}\""))),
        "public pool columns are missing",
    )?;
    ensure(
        private.iter().all(|header| table.contains(&format!("name=\"{header}\"")) == internal),
        "pool columns do not match the requested visibility",
    )?;
    ensure(
        strings.contains(&format!("<t>{SKU_CODE}</t>"))
            && strings.contains(&format!("<t>{PRODUCT_NAME}</t>")),
        "selected SKU missing from pool workbook",
    )?;
    ensure(!strings.contains("ERP-IT-POOL-OTHER-SKU"), "unselected sellable SKU appears in workbook")
}

fn additional_sellable(base: &CommerceFixture<'_>) -> Result<Value> {
    let category = base.request(
        "POST",
        "/admin/product-categories",
        Some(&json!({
            "name":"导出对照商品类", "product_kind":"PHYSICAL",
        })),
    )?;
    let brand = base.request("POST", "/admin/product-brands", Some(&json!({"name":"导出对照品牌"})))?;
    let unit = base.request(
        "POST",
        "/admin/unit-of-measures",
        Some(&json!({
            "unit_code":"ITPOOL", "name":"导出对照件", "symbol":"件", "quantity_scale":0,
        })),
    )?;
    let product = base.request("POST", "/admin/products", Some(&json!({
        "product_kind":"PHYSICAL","name":"导出对照商品","category_id":category["id"],"brand_id":brand["id"],
        "effective_from":"2026-01-01","skus":[{"sku_no":"ERP-IT-POOL-OTHER-SKU","name":"导出对照商品",
            "base_unit_id":unit["id"],"sales_visible_price_gross":"23.00"}],
    })))?;
    let skus =
        base.request("GET", &format!("/admin/products/{}/skus?page_size=10", text(&product, "id")?), None)?;
    let [sku] = array(&skus, "items")? else { return Err("fixture must create one comparison SKU".into()) };
    let id = text(sku, "id")?;
    if sku["listing_status"] != "listed" {
        base.request(
            "PUT",
            &format!("/admin/skus/{id}/listing-status"),
            Some(&json!({
                "version":sku["version"], "listing_status":"listed",
            })),
        )?;
    }
    let supplier = base.request("GET", "/admin/suppliers?page_size=20", None)?;
    let supplier = find(array(&supplier, "items")?, "supplier_no", "IT-COMMERCE-SUPPLIER")?;
    base.request("POST", "/admin/supplier-offerings", Some(&json!({
        "sku_id":id, "supplier_id":supplier["id"], "supplier_sku_code":"ERP-IT-POOL-OTHER-SKU", "source_type":"MANUAL",
        "terms":{"dropship_supply_price_gross":"15.00","bulk_supply_price_gross":"12.00","input_tax_rate":"0.13",
            "bulk_minimum_order_quantity":"10","valid_from":"2026-01-01"},
        "availability_status":"AVAILABLE","available_quantity":"50","change_reason":"配置商品池导出对照项",
        "idempotency_key":"it-pool-second-supply",
    })))?;
    Ok(sku.clone())
}

fn no_customer_scope(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    provision(session, &base.token, TEST_ACCOUNT, TEST_PASSWORD, &["customer:list"], &[])?;
    let limited = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
    let customers = get_data(session, &limited, "/admin/customers?page=1&page_size=20")?;
    expect_field(&customers, "total", &json!(0))?;
    let payload = bind_template(&case.payload, &[("transfer_request_id", REQUEST_ID)])?;
    let authorization = format!("Bearer {limited}");
    let response = session.send(
        &case.method,
        &case.url,
        &[
            ("authorization", &authorization),
            ("content-type", "application/json"),
            ("x-erp-it-transfer-customer-scope", "no_scope"),
        ],
        Some(payload.as_bytes()),
    )?;
    response.expect_status(&case.method, &case.url, case.expected_status)?;
    let denied = response.json()?;
    failed(&denied, "PERMISSION_DENIED")?;
    ensure(text(&denied, "errorMessage")?.contains("无可导出范围"), "missing no export scope explanation")?;
    expect_field(&denied, "data", &Value::Null)?;
    expect_field(&get_data(session, &limited, TRANSFERS)?, "total", &json!(0))
}

fn contract(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    base.settlement_company()?;
    let archived = archive_for_customer(&base)?;
    expect_field(&archived, "customer_id", &json!(base.customer_id))?;
    let number = text(&archived, "contract_no")?;
    let file = export(case, session, &base.token, &[("customer_id", &base.customer_id)])?;
    let headers = ["合同编号", "客户", "结算主体", "状态", "当前跟进负责人", "有效期起", "有效期止"];
    let rows = csv_rows(&file, &headers)?;
    ensure(
        rows.len() == 1 && rows[0].get(0) == Some(number) && rows[0].get(1) == Some(CUSTOMER_NAME),
        &format!("contract export did not identify the expected contract and customer: {rows:?}"),
    )?;
    let party = base.request("POST", "/admin/parties", Some(&json!({
        "party_no":"IT-CONTRACT-EXPORT-EXCLUDED", "legal_name":"合同导出对照客户", "change_reason":"构造合同筛选对照",
    })))?;
    let other_customer = base.request("POST", "/admin/customers", Some(&json!({
        "party_id":party["id"], "customer_no":"IT-OTHER-CONTRACT-EXPORT", "valid_from":"2026-01-01", "change_reason":"构造合同筛选对照",
    })))?;
    let job = create_transfer(
        session,
        &base.token,
        "it-export-other-customer-contract",
        "contracts",
        json!({"customer_id":other_customer["id"]}),
    )?;
    let control = result(session, &base.token, &job)?;
    ensure(
        csv_rows(&control, &headers)?.is_empty(),
        "contract export included facts belonging to an unselected customer",
    )
}

fn reservation(case: &Case, session: &TestSession) -> Result<()> {
    let shipment = WarehouseShipment::new(session, "3")?;
    let admin = &shipment.sales.base.token;
    shipment.allocate("2")?;
    let expected = shipment.get(&format!(
        "/admin/stock-reservations?sales_order_line_id={}&status=ACTIVE&page_size=20",
        shipment.line_id
    ))?;
    let [reserved] = array(&expected, "items")? else {
        return Err("expected one active reservation after allocating existing inventory".into());
    };
    let reservation_id = text(reserved, "id")?;
    expect_field(reserved, "warehouse_id", &json!(shipment.warehouse))?;
    let headers = ["预占编号", "销售明细", "仓库", "SKU", "有效预占数量", "已消耗数量", "已释放数量", "状态"];
    let file = export(case, session, admin, &[("warehouse_id", &shipment.warehouse)])?;
    let rows = csv_rows(&file, &headers)?;
    let [row] = rows.as_slice() else {
        return Err(format!("expected one reservation in warehouse export: {rows:?}").into());
    };
    for (column, field) in [
        (0, reservation_id),
        (1, &shipment.line_id),
        (2, &shipment.warehouse),
        (3, text(&shipment.sales.sku, "id")?),
    ] {
        ensure(
            row.get(column) == Some(field),
            &format!("reservation export column {column} did not match {field}: {row:?}"),
        )?;
    }
    ensure(
        row.get(4).is_some_and(|quantity| quantity.parse::<f64>() == Ok(2.0)),
        "reservation export did not retain the allocated quantity",
    )?;
    let api = WarehouseApi { session, token: admin };
    let comparison = api.create_warehouse("IT-EXPORT-RESERVATION-OTHER", &api.root_id()?)?;
    let job = create_transfer(
        session,
        admin,
        "it-reservation-other-warehouse",
        "inventory_reservation",
        json!({"warehouse_id":comparison["id"]}),
    )?;
    ensure(
        csv_rows(&result(session, admin, &job)?, &headers)?.is_empty(),
        "other warehouse export includes reserved inventory from the first warehouse",
    )
}

fn supplier_fulfillment(case: &Case, session: &TestSession) -> Result<()> {
    let supplier = fulfilled_for_settlement(session)?;
    let admin = session.login_admin()?;
    let order = &supplier.detail["order"];
    let order_no = text(order, "fulfillment_order_no")?;
    let headers = ["订单号", "供应商", "供应商订单号", "履约状态", "取消状态", "退款状态"];
    let file = export(case, session, &admin, &[("supplier_id", &supplier.supplier_id)])?;
    let rows = csv_rows(&file, &headers)?;
    let [row] = rows.as_slice() else {
        return Err(format!("supplier export did not isolate its fulfillment order: {rows:?}").into());
    };
    ensure(
        row.get(0) == Some(order_no) && row.get(1) == Some(supplier.supplier_id.as_str()),
        "supplier export contains the wrong order or supplier",
    )?;
    ensure(
        row.get(2) == Some(text(order, "external_order_no")?),
        "supplier export lost the external order number",
    )?;
    let excluded = create_purchase_supplier(session, &admin, "export-excluded")?;
    let job = create_transfer(
        session,
        &admin,
        "it-excluded-supplier-export",
        "supplier_orders",
        json!({"supplier_id":excluded,"view":"all"}),
    )?;
    ensure(
        csv_rows(&result(session, &admin, &job)?, &headers)?.is_empty(),
        "second supplier received another supplier's order",
    )
}
