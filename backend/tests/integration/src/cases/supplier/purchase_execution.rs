//! Approved supplier-direct purchase using a real catalog adoption and ERP approval.

use super::*;
use crate::cases::commerce::fixtures::SalesFixture;
use crate::cases::finance::purchase_fixtures::{PendingPurchase, purchase_approver};
use std::cell::OnceCell;

const ORDERS: &str = "/admin/supplier-fulfillment-orders";
const UNIT: &str = "ERP-IT-ADOPTED-SOURCE";

pub(in crate::cases) struct ApiPurchaseSource<'a> {
    sales: SalesFixture<'a>,
    pub supplier_id: String,
    pub connection_id: String,
    pub sku_id: String,
    sku: Value,
    unit_code: &'static str,
    approver: OnceCell<String>,
}

pub(in crate::cases) struct ApprovedApiPurchase {
    pub purchase_id: String,
    pub purchase_no: String,
    pub supplier_order_id: String,
    pub execution: Value,
    connection_id: String,
}

pub(in crate::cases) fn api_purchase_source(session: &TestSession) -> Result<ApiPurchaseSource<'_>> {
    let sales = SalesFixture::new(session)?;
    let company = sales.base.request(
        "POST",
        "/admin/companies",
        Some(&json!({
            "party_no":"IT-SUPPLIER-API-COMPANY","legal_name":COMPANY_NAME,"status":"active"
        })),
    )?;
    let setup = SupplierSetup {
        admin: sales.base.token.clone(),
        maintainer_id: sales.base.account.clone(),
        company_id: string(&company, "id")?.to_owned(),
        org_id: sales.base.org_id.clone(),
    };
    let source = super::callback_catalog::configured_source_for(session, setup, "purchase_orders")?;
    let catalog = super::catalog_adoption::AdoptionFixture::from_source(session, source)?;
    let supplier_id = catalog.supplier_id.clone();
    super::callback_catalog::refresh_purchase_source(session, &catalog.connection_id)?;
    let adopted = super::catalog_adoption::adopt_source(session, catalog, "1.00")?;
    let product_path = format!("/admin/products/{}/skus?page=1&page_size=10", adopted.product_id);
    let catalog = sales.base.request("GET", &product_path, None)?;
    let sku = array(&catalog, "items")?
        .iter()
        .find(|row| row["id"] == adopted.sku_id)
        .ok_or("the adopted company SKU was not readable after purchase source adoption")?
        .clone();
    if sku["listing_status"] != "listed" {
        sales.base.request(
            "PUT",
            &format!("/admin/skus/{}/listing-status", adopted.sku_id),
            Some(&json!({"version":sku["version"],"listing_status":"listed"})),
        )?;
    }
    sales.base.drain_resource_grants()?;
    Ok(ApiPurchaseSource {
        sales,
        supplier_id,
        connection_id: adopted.connection_id,
        sku_id: adopted.sku_id,
        sku,
        unit_code: UNIT,
        approver: OnceCell::new(),
    })
}

pub(in crate::cases) fn approved_api_purchase(
    session: &TestSession,
    source: &ApiPurchaseSource<'_>,
    sale_key: &str,
    quantity: u64,
) -> Result<ApprovedApiPurchase> {
    let admin = source.sales.base.token.as_str();
    let mut draft = source.sales.editable_draft(quantity);
    let allocation = json!({"recipient":"测试收货人","phone":"13800000000","region_code":"110101","address":"测试地址1号","quantity":quantity.to_string()});
    let goods = &mut draft["lines"][0]["goods"];
    goods["sku_id"] = json!(source.sku_id);
    goods["sku_revision_id"] = source.sku["current_revision_id"].clone();
    goods["base_unit_code"] = json!(source.unit_code);
    goods["procurement_supply_price_gross"] = json!("1.00");
    goods["delivery_allocations"] = json!([allocation.clone()]);
    draft["lines"][0]["item_name_snapshot"] = source.sku["name"].clone();
    let sale = source.sales.create_effective_with_draft(sale_key, &draft)?;
    let sale_id = string(&sale, "id")?;
    source.sales.base.drain_resource_grants()?;
    let queue = source.sales.base.request("GET", &format!(
        "/admin/work-items?scope=mine&work_item_type=PROCUREMENT_ORDER_CREATION&sales_order_ids={sale_id}&page_size=20"
    ),None)?;
    let task = array(&queue, "items")?
        .iter()
        .find(|row| row["business_object_id"] == sale_id)
        .ok_or("missing actual procurement assignment on the effective API-sourced sale")?;
    let task_id = string(task, "id")?;
    let bases = source.sales.base.request(
        "GET",
        &format!("/admin/purchase-creation-bases?sales_order_id={sale_id}&work_item_id={task_id}"),
        None,
    )?;
    let basis = bases
        .as_array()
        .ok_or("expected purchase creation basis list")?
        .iter()
        .find(|basis| {
            basis["supplier_id"] == source.supplier_id
                && basis["price_basis"] == "DROPSHIP"
                && basis["fulfillment_responsibility"] == "SUPPLIER_DIRECT"
        })
        .ok_or_else(|| {
            format!("missing actual API supplier direct purchase source for {}: {bases}", source.supplier_id)
        })?;
    expect_field(basis, "payment_term_code", &json!("PERIOD_MONTH_15"))?;
    if source.approver.get().is_none() {
        let token = purchase_approver(session, admin)?;
        let _ = source.approver.set(token);
    }
    let approver = source.approver.get().ok_or("purchase approval actor missing")?;
    let [line] = array(basis, "lines")? else {
        return Err("expected a single supplier direct purchase source line".into());
    };
    let created = source.sales.base.request("POST","/admin/purchase-orders/from-sourcing",Some(&json!({
        "work_item_id":task_id,"sales_order_id":sale_id,"idempotency_key":format!("it-api-source-{sale_key}"),
        "lines":[{"sales_order_line_id":line["sales_order_line_id"],"source_type":"PURCHASE",
            "basis_id":basis["basis_id"],"quantity":quantity.to_string(),
            "expected_delivery_date":line["expected_delivery_date"],"delivery_allocations":[allocation]}]
    })))?;
    let [row] = array(&created, "orders")? else {
        return Err(format!("expected one API supplier purchase: {created}").into());
    };
    let purchase_id = string(row, "purchase_order_id")?.to_owned();
    let pending = PendingPurchase::from_order(
        session,
        admin,
        approver.clone(),
        purchase_id.clone(),
        source.supplier_id.clone(),
    )?;
    let result = pending.approve(&pending.decision(&format!("it-api-approve-{sale_key}"))?)?;
    expect_field(&result, "instance_status", &json!("APPROVED"))?;
    let approved = pending.recent_order()?;
    expect_field(&approved, "status", &json!("EFFECTIVE"))?;
    expect_field(&approved["totals"], "gross", &json!(format!("{quantity}.00")))?;
    let purchase_no = string(&approved, "purchase_no")?.to_owned();
    let controls = tick_api_purchase(session, &purchase_id, "execute", false)?;
    let [row] = array(&controls, "executions")? else {
        return Err(format!("approved purchase did not register one API execution: {controls}").into());
    };
    let supplier_order_id = string(row, "order_id")?.to_owned();
    let execution =
        source.sales.base.request("GET", &format!("{ORDERS}/{supplier_order_id}/execution-setup"), None)?;
    expect_field(&execution, "purchase_order_id", &json!(purchase_id))?;
    Ok(ApprovedApiPurchase {
        purchase_id,
        purchase_no,
        supplier_order_id,
        execution,
        connection_id: source.connection_id.clone(),
    })
}

fn jd_address_source(session: &TestSession) -> Result<ApiPurchaseSource<'_>> {
    let sales = SalesFixture::new(session)?;
    let company = sales.base.request(
        "POST",
        "/admin/companies",
        Some(&json!({
            "party_no":"IT-JD-API-COMPANY","legal_name":COMPANY_NAME,"status":"active"
        })),
    )?;
    let setup = SupplierSetup {
        admin: sales.base.token.clone(),
        maintainer_id: sales.base.account.clone(),
        company_id: string(&company, "id")?.into(),
        org_id: sales.base.org_id.clone(),
    };
    let (setup, supplier_id, connection_id) =
        super::callback_catalog::configured_source_for(session, setup, "jd_addresses")?;
    let sku = super::offerings::sku_with_unit(session, &setup, "JD-ADDRESS", "30.00", "个")?;
    let sku_id = string(&sku, "id")?.to_owned();
    if sku["listing_status"] != "listed" {
        sales.base.request(
            "PUT",
            &format!("/admin/skus/{sku_id}/listing-status"),
            Some(&json!({"version":sku["version"],"listing_status":"listed"})),
        )?;
    }
    setup.send(session,"POST","/admin/supplier-offerings",Some(&json!({
        "sku_id":sku_id,"supplier_id":supplier_id,"supplier_product_code":"spu:1001","supplier_sku_code":"1011",
        "source_type":"API","source_connection_id":connection_id,
        "terms":{"dropship_supply_price_gross":"1.00","input_tax_rate":"0.13","valid_from":BUSINESS_DATE},
        "availability_status":"AVAILABLE","available_quantity":"20","change_reason":"预置京东地址用例供给",
        "idempotency_key":"it-jd-address-offering"
    })),200)?;
    sales.base.drain_resource_grants()?;
    Ok(ApiPurchaseSource {
        sales,
        supplier_id,
        connection_id,
        sku_id,
        sku,
        unit_code: "IT-OFFER-UNIT-JD-ADDRESS",
        approver: OnceCell::new(),
    })
}

pub(super) fn jd_supplier_address(case: &Case, session: &TestSession) -> Result<()> {
    let source =
        jd_address_source(session).map_err(|error| format!("CSV_BLOCKED JD purchase source: {error}"))?;
    let order = approved_api_purchase(session, &source, "IT-JD-ADDRESS-ORDER", 1)
        .map_err(|error| format!("CSV_BLOCKED approved JD procurement and address setup: {error}"))?;
    expect_field(&order.execution, "stage", &json!("AWAITING_SETUP"))?;
    let id = &order.supplier_order_id;
    let admin = &source.sales.base.token;
    let url = format!("{ORDERS}/{id}/execution-address-candidates");
    let province = if case.id == "TC_1399" {
        response(case, session, Some(admin), &[("supplier_order_id", id)])?["data"].clone()
    } else {
        source.sales.base.request("GET", &format!("{url}?level=PROVINCE"), None)?
    };
    let [candidate] = array(&province, "candidates")? else {
        return Err("expected one isolated JD province".into());
    };
    expect_field(candidate, "code", &json!("1"))?;
    expect_field(candidate, "name", &json!("北京市"))?;
    let mut ticket = string(candidate, "ticket")?.to_owned();
    if case.id == "TC_1399" {
        let state = session.supplier_fixture_status()?;
        expect_field(&state["jd_oauth"], "address_reads", &json!(1))?;
        return expect_field(&state["jd_oauth"], "address_checks", &json!(0));
    }

    for (level, code) in [("CITY", "2"), ("COUNTY", "3"), ("TOWN", "4")] {
        let escaped = ticket
            .bytes()
            .map(|byte| {
                if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                    char::from(byte).to_string()
                } else {
                    format!("%{byte:02X}")
                }
            })
            .collect::<String>();
        let result = source.sales.base.request(
            "GET",
            &format!("{url}?level={level}&parent_ticket={escaped}"),
            None,
        )?;
        let [candidate] = array(&result, "candidates")? else {
            return Err(format!("no JD {level} candidate").into());
        };
        expect_field(candidate, "code", &json!(code))?;
        ticket = string(candidate, "ticket")?.to_owned();
    }
    let vars = [
        ("supplier_order_id", id.as_str()),
        ("operation_key", "it-jd-address-setup"),
        ("confirmed_town_ticket", ticket.as_str()),
    ];
    let path = bind_template(&case.url, &vars)?;
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    payload["expected_version"] = order.execution["execution_version"].clone();
    let saved = session.request(&case.method, &path, Some(admin), Some(&payload), case.expected_status)?;
    expect_field(&saved, "success", &json!(true))?;
    let data = &saved["data"];
    expect_field(data, "stage", &json!("PREPARE_ADDRESS"))?;
    for (level, code) in [("province", "1"), ("city", "2"), ("county", "3"), ("town", "4")] {
        expect_field(&data["supplier_address"][level], "code", &json!(code))?;
    }
    check(
        data["execution_version"].as_u64() > order.execution["execution_version"].as_u64(),
        "saving the confirmed address must advance the execution version",
    )?;
    if case.id == "TC_3227" {
        let replay =
            session.request(&case.method, &path, Some(admin), Some(&payload), case.expected_status)?;
        expect_field(&replay, "data", data)?;
    }
    let now = source.sales.base.request("GET", &path, None)?;
    expect_field(&now, "execution_version", &data["execution_version"])?;
    let state = session.supplier_fixture_status()?;
    expect_field(&state["jd_oauth"], "address_reads", &json!(8))?;
    expect_field(&state["jd_oauth"], "address_checks", &json!(1))
}

pub(super) fn read_order_setup(case: &Case, session: &TestSession) -> Result<()> {
    let source =
        api_purchase_source(session).map_err(|error| format!("CSV_BLOCKED API source fixture: {error}"))?;
    let approved = approved_api_purchase(session, &source, "IT-API-EXECUTION-SETUP", 1)
        .map_err(|error| format!("CSV_BLOCKED API procurement fixture: {error}"))?;
    let admin = source.sales.base.token.as_str();
    let result = response(case, session, Some(admin), &[("supplier_order_id", &approved.supplier_order_id)])?;
    expect_field(&result["data"], "execution_version", &approved.execution["execution_version"])?;
    expect_field(&result["data"], "purchase_order_id", &json!(approved.purchase_id))?;
    expect_field(&result["data"], "stage", &json!("AWAITING_SETUP"))?;
    array(&result["data"], "choices")?;
    expect_field(&result["data"]["recipient"], "region", &json!("110101"))
}

pub(in crate::cases) fn tick_api_purchase(
    session: &TestSession,
    purchase_id: &str,
    phase: &str,
    due: bool,
) -> Result<Value> {
    session.supplier_catalog_fixture(
        json!({"operation":"api_order_worker","purchase_id":purchase_id,"phase":phase,"due":due}),
    )
}

pub(in crate::cases) fn configure_api_geocode(
    session: &TestSession,
    approved: &ApprovedApiPurchase,
) -> Result<Value> {
    let token = session.login_admin()?;
    let target = format!("/admin/supplier-api-connections/{}", approved.connection_id);
    let connection = session.request("GET", &target, Some(&token), None, 200)?;
    if connection["data"]["last_health_result"] != "healthy" {
        let job = session.request("POST",&format!("{target}/commands"),Some(&token),Some(&json!({
            "expected_version":connection["data"]["version"],"idempotency_key":"it-api-order-check-authentication",
            "action":"RUN_HEALTH_CHECK","check_type":"AUTHENTICATION"
        })),200)?;
        let health = session
            .supplier_catalog_fixture(json!({"operation":"health_authentication","fails":false,
            "job_id":string(&job["data"],"job_id")?}))?;
        expect_field(&health, "status", &json!("SUCCEEDED"))?;
    }

    let path = format!("{ORDERS}/{}/execution-setup", approved.supplier_order_id);
    let current = session.request("GET", &path, Some(&token), None, 200)?;
    let result = session.request("POST", &path, Some(&token), Some(&json!({
        "expected_version":current["data"]["execution_version"],
        "idempotency_key":format!("it-api-geocode-{}",approved.purchase_no),
        "geocode":{"city_name":"北京市","district":"东城区","latitude":"39.92","longitude":"116.42","coordinate_system":"BD09"}
    })), 200)?;
    expect_field(&result, "success", &json!(true))?;
    Ok(result["data"].clone())
}

fn order_write_unknown(session: &TestSession, approved: &ApprovedApiPurchase) -> Result<Value> {
    session.supplier_catalog_fixture(json!({
        "operation":"api_order_transport","options":{"lose_create_reply":true}
    }))?;
    configure_api_geocode(session, approved)?;
    for _ in 0..6 {
        let observed = tick_api_purchase(session, &approved.purchase_id, "execute", true)?;
        if observed["executions"][0]["stage"] == "CREATION_UNKNOWN" && observed["create_calls"] == 1 {
            return Ok(observed);
        }
        if observed["executions"][0]["stage"] == "AWAITING_SETUP" {
            return Err(format!(
                "configured execution returned to setup: {}",
                observed["executions"][0]["blocker"]
            )
            .into());
        }
    }
    let observed = tick_api_purchase(session, &approved.purchase_id, "read", false)?;
    Err(format!("execution did not reach original-order investigation state: {}", observed).into())
}

pub(super) fn recover_order_response(case: &Case, session: &TestSession) -> Result<()> {
    let source =
        api_purchase_source(session).map_err(|error| format!("CSV_BLOCKED API source fixture: {error}"))?;
    let approved = approved_api_purchase(session, &source, "IT-API-ORIGINAL-ORDER", 1)
        .map_err(|error| format!("CSV_BLOCKED API procurement fixture: {error}"))?;
    order_write_unknown(session, &approved)
        .map_err(|error| format!("CSV_BLOCKED original upstream order lost-response fixture: {error}"))?;
    let admin = source.sales.base.token.as_str();
    if case.id == "TC_3468" {
        let connection = format!("/admin/supplier-api-connections/{}", source.connection_id);
        let current = source.sales.base.request("GET", &connection, None)?;
        source.sales.base.request(
            "POST",
            &format!("{connection}/commands"),
            Some(&json!({
                "expected_version":current["version"],"idempotency_key":"it-disable-api-after-original-order",
                "action":"DISABLE","reason_code":"TEST_MAINTENANCE"
            })),
        )?;
        let disabled = source.sales.base.request("GET", &connection, None)?;
        expect_field(&disabled, "status", &json!("disabled"))?;
    }
    let baseline = tick_api_purchase(session, &approved.purchase_id, "read", false)?;
    let path = bind_template(&case.url, &[("supplier_order_id", &approved.supplier_order_id)])?;
    let setup = source.sales.base.request(
        "GET",
        &format!("{ORDERS}/{}/execution-setup", approved.supplier_order_id),
        None,
    )?;
    let version =
        setup["execution_version"].as_u64().ok_or("missing authoritative original execution version")?;
    check(version > 1, "fixture did not advance execution version")?;
    let version_text = version.to_string();
    let vars = [
        ("supplier_order_id", approved.supplier_order_id.as_str()),
        ("current_execution_version", version_text.as_str()),
    ];
    let mut command: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    if case.id != "TC_1402" {
        command["expected_version"] = json!(version);
    }
    let result = session.request(&case.method, &path, Some(admin), Some(&command), case.expected_status)?;
    let after = tick_api_purchase(session, &approved.purchase_id, "read", false)?;
    expect_field(&after, "create_calls", &baseline["create_calls"])?;
    expect_field(&after, "query_calls", &baseline["query_calls"])?;
    if case.id == "TC_1402" {
        error(&result, "CONFLICT", None)?;
        return check(after == baseline, "outdated query command changed the execution schedule");
    }
    expect_field(&result, "success", &json!(true))?;
    expect_field(&after["executions"][0], "stage", &json!("CREATION_UNKNOWN"))?;
    if case.id == "TC_3468" {
        let first = tick_api_purchase(session, &approved.purchase_id, "execute", false)?;
        expect_field(&first, "create_calls", &json!(1))?;
        expect_field(&first, "query_calls", &json!(1))?;
        expect_field(&first["executions"][0], "stage", &json!("CREATION_UNKNOWN"))?;
        let recovered = tick_api_purchase(session, &approved.purchase_id, "execute", true)?;
        expect_field(&recovered, "create_calls", &json!(1))?;
        expect_field(&recovered, "query_calls", &json!(2))?;
        let order =
            source.sales.base.request("GET", &format!("{ORDERS}/{}", approved.supplier_order_id), None)?;
        expect_field(
            &order["order"],
            "external_order_no",
            &json!(format!("it-upstream-{}", approved.supplier_order_id)),
        )?;
    }
    Ok(())
}

fn advance_created_order(session: &TestSession, approved: &ApprovedApiPurchase) -> Result<()> {
    configure_api_geocode(session, approved)?;
    for _ in 0..7 {
        let worker = tick_api_purchase(session, &approved.purchase_id, "execute", true)?;
        if worker["executions"][0]["stage"] == "OBSERVE" {
            return expect_field(&worker, "create_calls", &json!(1));
        }
    }
    let worker = tick_api_purchase(session, &approved.purchase_id, "read", false)?;
    Err(format!("supplier order did not reach official observation: {worker}").into())
}

fn replace_unsent_purchase(
    session: &TestSession,
    source: &ApiPurchaseSource<'_>,
    approved: &ApprovedApiPurchase,
) -> Result<()> {
    use crate::cases::finance::purchase_fixtures::open_approval_task;
    use crate::cases::finance::{assign_home_department, provision_account, publish_single_node_approval};

    let base = &source.sales.base;
    let admin = &base.token;
    let name = "it-api-purchase-change-reviewer";
    let user = provision_account(
        session,
        admin,
        name,
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:detail",
            "work_item:list",
            "purchase_order:detail",
            "purchase_change_order:detail",
        ],
    )?;
    assign_home_department(session, admin, &user)?;
    publish_single_node_approval(session, admin, "purchase_change_order", &user)?;
    let po_path = format!("/admin/purchase-orders/{}", approved.purchase_id);
    let original = base.request("GET", &po_path, None)?;
    let change = base.request(
        "POST",
        &format!("{po_path}/changes"),
        Some(&json!({
            "expected_lock_version":original["version"],"reason":"更新使用的采购履约安排",
            "idempotency_key":"it-api-retire-original-draft"
        })),
    )?;
    let id = string(&change, "change_id")?;
    let path = format!("/admin/purchase-change-orders/{id}");
    let draft = base.request("GET", &format!("{path}/draft"), None)?;
    let [line] = array(&draft, "lines")? else {
        return Err("purchase change must carry the original frozen line".into());
    };
    let mut target = line.clone();
    target["specification"] = json!("复核后保留原来源规格");
    let submitted = base.request("POST",&format!("{path}/submit"),Some(&json!({
        "expected_lock_version":draft["version"],"lines":[target],"payment_term_code":draft["payment_term_code"],
        "idempotency_key":"it-api-submit-replacement"
    })))?;
    expect_field(&submitted, "status", &json!("IN_APPROVAL"))?;
    let token = session.login(name, session.admin_password())?;
    let work = open_approval_task(session, &token, "purchase_change_order", id)?;
    let result = session.request(
        "POST",
        "/admin/approval-decisions",
        Some(&token),
        Some(&json!({
            "work_item_id":work["id"],"expected_task_version":work["task_version"],"decision":"APPROVE",
            "idempotency_key":"it-api-approve-replacement"
        })),
        200,
    )?;
    expect_field(&result["data"], "instance_status", &json!("APPROVED"))?;
    let replaced = base.request("GET", &po_path, None)?;
    check(
        original["current_revision_id"] != replaced["current_revision_id"],
        "purchase approval did not publish a new revision",
    )?;
    let executions = tick_api_purchase(session, &approved.purchase_id, "read", false)?;
    let old = array(&executions, "executions")?
        .iter()
        .find(|row| row["order_id"] == approved.supplier_order_id)
        .ok_or("original execution evidence should survive purchase replacement")?;
    expect_field(old, "stage", &json!("STOPPED"))
}

pub(super) fn real_order_callback(case: &Case, session: &TestSession) -> Result<()> {
    let source =
        api_purchase_source(session).map_err(|error| format!("CSV_BLOCKED API source fixture: {error}"))?;
    let approved = approved_api_purchase(session, &source, "IT-API-ORDER-NOTIFICATION", 1)
        .map_err(|error| format!("CSV_BLOCKED approved API purchase fixture: {error}"))?;
    let retired = case.id == "TC_3473";
    if retired {
        replace_unsent_purchase(session, &source, &approved).map_err(|error| {
            format!(
                "CSV_BLOCKED could not retire the original execution through actual purchase change: {error}"
            )
        })?;
    } else {
        advance_created_order(session, &approved)
            .map_err(|error| format!("CSV_BLOCKED vendor order setup fixture: {error}"))?;
    }
    let base = &source.sales.base;
    let po_path = format!("/admin/purchase-orders/{}", approved.purchase_id);
    let original = base.request("GET", &po_path, None)?;
    expect_field(&original["fulfillment_quantities"][0], "shipped_quantity", &json!("0"))?;
    let path = bind_template(&case.url, &[("dangaoshushu_connection_id", &source.connection_id)])?;
    let state = session.supplier_fixture_status()?;
    let mut notification = state["callback_envelope"].clone();
    notification["out_order_no"] = json!(approved.supplier_order_id);
    let signed = serde_json::to_vec(&notification)?;
    let send = || {
        let response =
            session.send(&case.method, &path, &[("content-type", "application/json")], Some(&signed))?;
        response.expect_status(&case.method, &path, case.expected_status)?;
        let body = response.json()?;
        expect_field(&body, "code", &json!(200))?;
        expect_field(&body, "message", &json!("success"))
    };
    send()?;
    let notified = session.supplier_fixture_status()?;
    let matching: Vec<_> = array(&notified, "receipts")?
        .iter()
        .filter(|item| {
            item["route_kind"] == "order" && item["hints"][0]["object_id"] == approved.supplier_order_id
        })
        .collect();
    let [receipt] = matching.as_slice() else {
        return Err("expected one signed supplier order receipt linked to the original merchant order".into());
    };
    let receipt_id = string(receipt, "id")?;
    expect_field(receipt, "status", &json!("received"))?;
    expect_field(&receipt["hints"][0], "object_id", &json!(approved.supplier_order_id))?;
    let paused = base.request("GET", &po_path, None)?;
    expect_field(&paused["fulfillment_quantities"][0], "shipped_quantity", &json!("0"))?;
    session
        .supplier_catalog_fixture(json!({"operation":"api_order_transport","options":{"shipped":true}}))?;
    tick_api_purchase(session, &approved.purchase_id, "tracking", true)?;
    let consumed = session.supplier_fixture_status()?;
    let processed = array(&consumed, "receipts")?
        .iter()
        .find(|item| item["id"] == receipt_id)
        .ok_or("signed receipt disappeared after production tracking")?;
    if processed["status"] == "received" && processed["error"].is_null() {
        return Err("CSV_BLOCKED isolated host did not advance the production order callback consumer".into());
    }
    expect_field(processed, "status", &json!(if retired { "ignored_retired" } else { "applied" }))?;
    let updated = base.request("GET", &po_path, None)?;
    let expected = json!(if retired { "0" } else { "1" });
    expect_field(&updated["fulfillment_quantities"][0], "shipped_quantity", &expected)?;
    send()?;
    let worker = tick_api_purchase(session, &approved.purchase_id, "tracking", true)?;
    expect_field(&worker, "create_calls", &json!(u8::from(!retired)))?;
    if retired {
        expect_field(&worker, "query_calls", &json!(0))?;
    }
    let replayed = session.supplier_fixture_status()?;
    check(
        array(&replayed, "receipts")?
            .iter()
            .filter(|item| {
                item["route_kind"] == "order" && item["hints"][0]["object_id"] == approved.supplier_order_id
            })
            .count()
            == 1,
        "duplicate vendor notice should retain a single order receipt",
    )?;
    expect_field(
        &base.request("GET", &po_path, None)?["fulfillment_quantities"][0],
        "shipped_quantity",
        &expected,
    )
}
