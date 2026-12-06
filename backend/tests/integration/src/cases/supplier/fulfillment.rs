use super::*;
use crate::spec::ABSENT_FIXTURE_ID;

#[path = "linked_refund.rs"]
mod linked_refund;
pub(super) use linked_refund::refund_with_original_cost;

const ORDERS: &str = "/admin/supplier-fulfillment-orders";
const NUMBER: &str = "ERP-IT-FULFILLMENT-ORDER";
const PRICE: &str = "11.30";

struct OrderFixture {
    supplier: SupplierSetup,
    supplier_id: String,
    connection_id: String,
    revision_id: String,
    external_order: String,
}

impl OrderFixture {
    fn new(session: &TestSession) -> Result<Self> {
        Self::with_mode(session, "legacy")
    }

    fn with_mode(session: &TestSession, mode: &str) -> Result<Self> {
        let supplier = SupplierSetup::new(session)?;
        let created = super::offerings::physical_supplier(&supplier, session)?;
        let supplier_id = string(&created["data"], "supplier_id")?.to_owned();
        let sku = super::offerings::sku(session, &supplier, "FULFILLMENT")?;
        let offering = super::offerings::offering(session, &supplier, &supplier_id, &sku, "FULFILLMENT")?;
        let revision_id = string(&offering, "revision_id")?.to_owned();
        let endpoint = session.supplier_fixture_setup(mode, &supplier_id, &supplier.maintainer_id)?;
        let connection_id = string(&endpoint, "connection_id")?.to_owned();
        let external_order = string(&endpoint, "external_order")?.to_owned();
        Ok(Self { supplier, supplier_id, connection_id, revision_id, external_order })
    }

    fn order(&self, number: &str) -> Value {
        json!({"fulfillment_order_no":number,"supplier_id":self.supplier_id,"connection_id":self.connection_id,
            "split_no":1,"address_snapshot_encrypted":"encrypted-synthetic-address","address_snapshot_fingerprint":"synthetic-address-digest",
            "items":[{"supplier_offering_revision_id":self.revision_id,"quantity":"1","unit_cost_snapshot_gross":PRICE,"input_tax_rate":"0.13"}]})
    }

    fn create_order(&self, session: &TestSession, number: &str) -> Result<Value> {
        let response = self.supplier.send(session, "POST", ORDERS, Some(&self.order(number)), 200)?;
        let expected = if number == NUMBER {
            self.external_order.clone()
        } else {
            format!("{}-{number}", self.external_order)
        };
        expect_field(&response["data"], "external_order_no", &json!(expected))?;
        Ok(response["data"].clone())
    }

    fn detail(&self, session: &TestSession, id: &str) -> Result<Value> {
        let response = self.supplier.send(session, "GET", &format!("{ORDERS}/{id}"), None, 200)?;
        Ok(response["data"].clone())
    }

    fn vars(&self) -> [(&str, &str); 6] {
        [
            ("supplier_id", &self.supplier_id),
            ("connection_id", &self.connection_id),
            ("offering_revision_id", &self.revision_id),
            ("fulfillment_order_no", NUMBER),
            ("encrypted_test_address", "encrypted-synthetic-address"),
            ("test_address_fingerprint", "synthetic-address-digest"),
        ]
    }
}

fn check_original_order(fixture: &OrderFixture, session: &TestSession, id: &str) -> Result<Value> {
    let detail = fixture.detail(session, id)?;
    expect_field(&detail["order"], "id", &json!(id))?;
    expect_field(&detail["order"], "external_order_no", &json!(fixture.external_order))?;
    let [item] = array(&detail, "items")? else { return Err("expected one original order item".into()) };
    expect_field(item, "quantity", &json!("1"))?;
    let [action] = array(&detail, "actions")? else { return Err("expected one original dispatch".into()) };
    expect_field(action, "action_type", &json!("PLACE"))?;
    expect_field(action, "status", &json!("SUCCEEDED"))?;
    Ok(detail)
}

pub(super) fn fulfilled_for_settlement(session: &TestSession) -> Result<SupplierSettlementFixture> {
    let fixture = OrderFixture::new(session)?;
    let order = fixture.create_order(session, NUMBER)?;
    let detail = check_original_order(&fixture, session, string(&order, "id")?)?;
    Ok(SupplierSettlementFixture {
        supplier_id: fixture.supplier_id,
        connection_id: fixture.connection_id,
        detail,
    })
}

pub(super) fn ordinary(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = OrderFixture::new(session)?;
    if case.id == "TC_3223" {
        let result = response(case, session, Some(&fixture.supplier.admin), &fixture.vars())?;
        error(&result, "INVALID_REQUEST", None)?;
        let list = fixture.supplier.send(session, "GET", ORDERS, None, 200)?;
        expect_field(&list["data"], "total", &json!(0))?;
        return expect_field(&session.supplier_fixture_status()?, "place_calls", &json!(0));
    }
    let order = fixture.create_order(session, NUMBER)?;
    let id = string(&order, "id")?;
    let initial = check_original_order(&fixture, session, id)?;
    let mut vars = fixture.vars().to_vec();
    let item_id = string(&initial["items"][0], "id")?;
    let other_item = if case.id == "TC_3224" {
        let second = fixture.create_order(session, "ERP-IT-FULFILLMENT-SECOND")?;
        let details = fixture.detail(session, string(&second, "id")?)?;
        Some(string(&details["items"][0], "id")?.to_owned())
    } else {
        None
    };
    vars.extend([
        ("supplier_order_id", id),
        ("supplier_order_item_id", item_id),
        ("operation_id", "ERP-IT-FULFILLMENT-AFTER-SALES"),
        ("unrelated_supplier_order_item_id", other_item.as_deref().unwrap_or_default()),
    ]);
    if case.id == "TC_3467" {
        let path = bind_template(&case.url, &vars)?;
        let body = bind_template(&case.payload, &vars)?;
        let authorization = format!("Bearer {}", fixture.supplier.admin);
        let result = session.send(
            &case.method,
            &path,
            &[("authorization", &authorization), ("content-type", "application/json")],
            Some(body.as_bytes()),
        )?;
        check_original_order(&fixture, session, id)?;
        expect_field(&session.supplier_fixture_status()?, "place_calls", &json!(1))?;
        let list = fixture.supplier.send(session, "GET", ORDERS, None, 200)?;
        expect_field(&list["data"], "total", &json!(1))?;
        result.expect_status(&case.method, &path, case.expected_status)?;
        return error(&result.json()?, "CONFLICT", None);
    }
    let result = response(case, session, Some(&fixture.supplier.admin), &vars)?;
    let data = &result["data"];
    match case.id.as_str() {
        "TC_1381" => {
            expect_field(data, "total", &json!(1))?;
            expect_field(data, "page", &json!(1))?;
            expect_field(data, "page_size", &json!(10))?;
            expect_field(&data["items"][0], "id", &json!(id))?;
            expect_field(&data["items"][0], "supplier_id", &json!(fixture.supplier_id))
        },
        "TC_1383" => {
            expect_field(data, "id", &json!(id))?;
            expect_field(data, "external_order_no", &json!(fixture.external_order))?;
            check_original_order(&fixture, session, id)?;
            expect_field(&session.supplier_fixture_status()?, "place_calls", &json!(1))
        },
        "TC_1388" => {
            expect_field(data, "order", &initial["order"])?;
            expect_field(data, "items", &initial["items"])?;
            expect_field(data, "actions", &initial["actions"])
        },
        "TC_1389" => {
            expect_field(&data["order"], "id", &json!(id))?;
            expect_field(&data["action"], "action_type", &json!("CANCEL"))?;
            expect_field(&data["lines"][0], "supplier_fulfillment_item_id", &json!(item_id))?;
            expect_field(&session.supplier_fixture_status()?, "cancel_calls", &json!(1))
        },
        "TC_3224" => {
            error(&result, "BUSINESS_RULE_BLOCKED", None)?;
            check_original_order(&fixture, session, id)?;
            expect_field(&session.supplier_fixture_status()?, "cancel_calls", &json!(0))
        },
        "TC_3225" => {
            error(&result, "INVALID_REQUEST", None)?;
            check_original_order(&fixture, session, id)?;
            expect_field(&session.supplier_fixture_status()?, "refund_calls", &json!(0))
        },
        "TC_3228" => error(&result, "NOT_FOUND", None),
        _ => unreachable!(),
    }
}

fn create_unknown_order(session: &TestSession, fixture: &OrderFixture, number: &str) -> Result<Value> {
    let order = fixture.supplier.send(session, "POST", ORDERS, Some(&fixture.order(number)), 200)?;
    let id = string(&order["data"], "id")?;
    expect_field(&order["data"], "fulfillment_status", &json!("RESULT_UNKNOWN"))?;
    expect_field(&order["data"], "external_order_no", &Value::Null)?;
    let detail = fixture.detail(session, id)?;
    expect_field(&detail["actions"][0], "status", &json!("RESULT_UNKNOWN"))?;
    fixture_work_item(session, fixture, id)?;
    Ok(detail)
}

fn fixture_work_item(session: &TestSession, fixture: &OrderFixture, id: &str) -> Result<Value> {
    let queue = fixture.supplier.send(
        session,
        "GET",
        "/admin/work-items?scope=mine&page=1&page_size=10",
        None,
        200,
    )?;
    let candidate = array(&queue["data"], "items")?
        .iter()
        .find(|item| item["business_object_id"] == id)
        .ok_or("expected a linked supplier exception work item")?;
    expect_field(candidate, "status", &json!("OPEN"))?;
    Ok(candidate.clone())
}

pub(super) fn investigation(case: &Case, session: &TestSession) -> Result<()> {
    let from_task = case.id == "TC_1386";
    let mode = if from_task { "legacy_unknown" } else { "legacy" };
    let fixture = OrderFixture::with_mode(session, mode)?;
    let initial = if from_task {
        create_unknown_order(session, &fixture, NUMBER)?
    } else {
        let order = fixture.create_order(session, NUMBER)?;
        fixture.detail(session, string(&order, "id")?)?
    };
    let id = string(&initial["order"], "id")?;
    let action_id = string(&initial["actions"][0], "id")?;
    let work = if from_task { fixture_work_item(session, &fixture, id)? } else { Value::Null };
    let vars = [
        ("supplier_order_id", id),
        ("supplier_action_id", action_id),
        ("work_item_id", work["id"].as_str().unwrap_or_default()),
        ("task_version", work["task_version"].as_str().unwrap_or_default()),
        ("subject_version", work["subject_version"].as_str().unwrap_or_default()),
        ("operation_id", "it-original-supplier-investigation"),
        ("operation_key", "it-original-supplier-investigation-request"),
    ];
    let path = bind_template(&case.url, &vars)?;
    let mut input: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    if case.id == "TC_1386" {
        input["action"]["expected_order_lock_version"] = initial["order"]["version"].clone();
    } else {
        input["expected_lock_version"] = initial["order"]["version"].clone();
    }
    let result = fixture.supplier.send(session, &case.method, &path, Some(&input), case.expected_status)?;
    expect_field(&result, "success", &json!(true))?;
    let data = &result["data"];
    expect_field(data, "operation_id", &json!("it-original-supplier-investigation"))?;
    let evidence = &data["evidence"];
    string(evidence, "evidence_id")?;
    expect_field(evidence, "target_supplier_action_id", &json!(action_id))?;
    let outcome = if from_task { "RESULT_UNKNOWN" } else { "VERIFIED_TERMINAL" };
    expect_field(evidence, "outcome", &json!(outcome))?;
    if !from_task {
        expect_field(evidence, "verified_resolution", &json!("ORDER_ACCEPTED"))?;
        expect_field(evidence, "verified_supplier_action_result_id", &evidence["evidence_id"])?;
    }
    expect_field(evidence, "can_safe_retry", &json!(false))?;
    expect_field(&data["order"], "id", &json!(id))?;
    if case.id == "TC_1386" {
        expect_field(&data["work_item"], "id", &work["id"])?;
        expect_field(&data["work_item"], "status", &json!("OPEN"))?;
    }
    let calls = session.supplier_fixture_status()?;
    expect_field(&calls, "query_calls", &json!(u8::from(from_task)))?;
    expect_field(&calls, "place_calls", &json!(1))
}

pub(super) fn verified_task_completion(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = OrderFixture::with_mode(session, "legacy_recoverable")
        .map_err(|error| format!("CSV_BLOCKED recoverable supplier adapter: {error}"))?;
    let initial = create_unknown_order(session, &fixture, NUMBER)?;
    let id = string(&initial["order"], "id")?;
    let target = string(&initial["actions"][0], "id")?;
    let work = fixture_work_item(session, &fixture, id)?;
    let work_id = string(&work, "id")?;
    let investigate = |kind: &str, key: &str, work: &Value, order: &Value| {
        fixture.supplier.send(
            session,
            "POST",
            &format!("{ORDERS}/task-investigations"),
            Some(&json!({
                "work_item_id":work_id,"expected_task_version":work["task_version"],
                "expected_subject_version":work["subject_version"],"idempotency_key":key,
                "action":{"type":kind,"order_id":id,"expected_order_lock_version":order["version"],
                    "target_supplier_action_id":target,"operation_id":key}
            })),
            200,
        )
    };
    let empty = investigate("QUERY_RESULT", "it-confirm-original-absence", &work, &initial["order"])?;
    expect_field(&empty["data"]["evidence"], "outcome", &json!("VERIFIED_NO_RESULT"))?;
    expect_field(&empty["data"]["evidence"], "can_safe_retry", &json!(true))?;

    let work = fixture_work_item(session, &fixture, id)?;
    let order = fixture.detail(session, id)?;
    let replayed = investigate("REPLAY", "it-confirm-original-replay", &work, &order["order"])?;
    let evidence = &replayed["data"]["evidence"];
    expect_field(evidence, "outcome", &json!("VERIFIED_TERMINAL"))?;
    expect_field(evidence, "target_supplier_action_id", &json!(target))?;
    let terminal = string(evidence, "verified_supplier_action_result_id")?;
    let resolution = string(evidence, "verified_resolution")?;
    check(resolution == "ORDER_ACCEPTED", "local replacement proof did not resolve the original order")?;
    let work = fixture_work_item(session, &fixture, id)?;
    let order = fixture.detail(session, id)?;
    let vars = [
        ("work_item_id", work_id),
        ("task_version", string(&work, "task_version")?),
        ("subject_version", string(&work, "subject_version")?),
        ("operation_key", "it-complete-original-supplier-task"),
        ("supplier_order_id", id),
        ("verified_action_result_id", terminal),
        ("verified_resolution", resolution),
    ];
    let path = bind_template(&case.url, &vars)?;
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    payload["decision"]["expected_order_lock_version"] = order["order"]["version"].clone();
    let completed =
        fixture.supplier.send(session, &case.method, &path, Some(&payload), case.expected_status)?;
    expect_field(&completed, "success", &json!(true))?;
    expect_field(&completed["data"], "work_item_id", &json!(work_id))?;
    expect_field(&completed["data"], "work_item_status", &json!("COMPLETED"))?;
    expect_field(&completed["data"], "resolution", &json!("ORDER_ACCEPTED"))?;
    let persisted =
        fixture.supplier.send(session, "GET", &format!("/admin/work-items/{work_id}"), None, 200)?;
    expect_field(&persisted["data"], "status", &json!("COMPLETED"))?;
    let calls = session.supplier_fixture_status()?;
    expect_field(&calls, "place_calls", &json!(2))?;
    expect_field(&calls, "query_calls", &json!(1))
}

pub(super) fn after_sales_replay(case: &Case, session: &TestSession) -> Result<()> {
    let mode = if case.id == "TC_1392" { "legacy_unknown" } else { "legacy" };
    let fixture = OrderFixture::with_mode(session, mode)?;
    let initial = if case.id == "TC_1392" {
        create_unknown_order(session, &fixture, NUMBER)?
    } else {
        let order = fixture.create_order(session, NUMBER)?;
        fixture.detail(session, string(&order, "id")?)?
    };
    let id = string(&initial["order"], "id")?;
    let item_id = string(&initial["items"][0], "id")?;
    let vars = [
        ("supplier_order_id", id),
        ("supplier_order_item_id", item_id),
        ("operation_id", "IT-LEGACY-SUPPLIER-REFUND"),
        ("external_event_id", "IT-LEGACY-SUPPLIER-REJECTION"),
    ];
    let result = response(case, session, Some(&fixture.supplier.admin), &vars)?;
    let replay = response(case, session, Some(&fixture.supplier.admin), &vars)?;
    check(result["data"] == replay["data"], "supplier request replay changed the original receipt")?;
    let stored = fixture.detail(session, id)?;
    if case.id == "TC_1390" {
        let data = &result["data"];
        expect_field(&data["action"], "action_type", &json!("REFUND"))?;
        expect_field(&data["action"], "status", &json!("SUCCEEDED"))?;
        expect_field(&data["lines"][0], "supplier_fulfillment_item_id", &json!(item_id))?;
        expect_field(&session.supplier_fixture_status()?, "refund_calls", &json!(1))?;
        check(
            array(&stored, "actions")?.iter().filter(|action| action["action_type"] == "REFUND").count() == 1,
            "expected a single persisted refund action",
        )
    } else {
        let data = &result["data"];
        expect_field(data, "previous_status", &initial["order"]["fulfillment_status"])?;
        expect_field(data, "new_status", &json!("REJECTED"))?;
        expect_field(data, "external_event_id", &json!("IT-LEGACY-SUPPLIER-REJECTION"))?;
        expect_field(&stored["order"], "fulfillment_status", &json!("REJECTED"))?;
        check(
            array(&stored, "status_history")?.iter().filter(|history| history["id"] == data["id"]).count()
                == 1,
            "expected a single persisted rejection history",
        )
    }
}

pub(super) fn follow_up_handover(case: &Case, session: &TestSession) -> Result<()> {
    let mode = if case.id == "TC_1393" { "legacy_unknown" } else { "legacy" };
    let fixture = OrderFixture::with_mode(session, mode)?;
    let initial = if case.id == "TC_1393" {
        create_unknown_order(session, &fixture, NUMBER)?
    } else {
        let order = fixture.create_order(session, NUMBER)?;
        fixture.detail(session, string(&order, "id")?)?
    };
    let id = string(&initial["order"], "id")?;
    let role = fixture.supplier.send(
        session,
        "POST",
        "/admin/roles",
        Some(&json!({
            "name":"supplier-order-followup","permissions":["supplier_fulfillment_order:handover"]
        })),
        200,
    )?;
    let role_ids = json!([role["data"]]);
    const USER: &str = "it-supplier-order-followup";
    fixture.supplier.send(
        session,
        "POST",
        "/admin/admins",
        Some(&json!({
            "account":USER,"name":"供应商履约跟进人","password":session.admin_password(),"role_ids":role_ids
        })),
        200,
    )?;
    let qualified_id = account_id(session, &fixture.supplier.admin, USER)?;
    let organization = fixture.supplier.send(session, "GET", "/admin/org-units", None, 200)?;
    organization_change(
        session,
        &fixture.supplier.admin,
        &organization["data"]["version"],
        "it-fulfillment-follow-up-membership",
        json!({"operation":"transfer_member","user_id":qualified_id,"org_unit_id":fixture.supplier.org_id}),
    )?;
    let vars = [
        ("supplier_order_id", id),
        ("operation_key", "it-fulfillment-follow-up-handover"),
        ("qualified_owner_id", qualified_id.as_str()),
    ];
    if case.id == "TC_1394" {
        let result = response(case, session, Some(&fixture.supplier.admin), &vars)?;
        let candidates = array(&result, "data")?;
        check(
            candidates.iter().any(|row| row["user_id"] == qualified_id && row["account"] == USER)
                && candidates.iter().all(|row| row["user_id"] != initial["order"]["follow_up_user_id"]),
            "handover candidates should contain the qualified replacement and exclude the existing owner",
        )
    } else {
        let work = fixture_work_item(session, &fixture, id)?;
        let path = bind_template(&case.url, &vars)?;
        let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
        payload["expected_version"] = initial["order"]["version"].clone();
        let result =
            fixture.supplier.send(session, &case.method, &path, Some(&payload), case.expected_status)?;
        expect_field(&result["data"], "follow_up_user_id", &json!(qualified_id))?;
        expect_field(&result["data"], "transferred_work_item_ids", &json!([work["id"]]))?;
        let current = fixture.detail(session, id)?;
        expect_field(&current["order"], "follow_up_user_id", &json!(qualified_id))?;
        let work_id = string(&work, "id")?;
        let new_work =
            fixture.supplier.send(session, "GET", &format!("/admin/work-items/{work_id}"), None, 200)?;
        expect_field(&new_work["data"], "owner_user_id", &json!(qualified_id))
    }
}

pub(super) fn unconfigured_order(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = OrderFixture::with_mode(session, "legacy_unconfigured")?;
    let result = response(case, session, Some(&fixture.supplier.admin), &fixture.vars())?;
    expect_field(&result["data"], "external_order_no", &Value::Null)?;
    let id = string(&result["data"], "id")?;
    let detail = fixture.detail(session, id)?;
    let [action] = array(&detail, "actions")? else {
        return Err("expected one local failed dispatch".into());
    };
    expect_field(action, "action_type", &json!("PLACE"))?;
    expect_field(action, "status", &json!("FAILED"))?;
    let messages = fixture.supplier.send(
        session,
        "GET",
        "/admin/integration/inbox-messages?status=failed&page=1&page_size=10",
        None,
        200,
    )?;
    let [message] = array(&messages["data"], "items")? else {
        return Err("expected one persisted failed inbox message".into());
    };
    let message_id = string(message, "id")?;
    let message = fixture.supplier.send(
        session,
        "GET",
        &format!("/admin/integration/inbox-messages/{message_id}"),
        None,
        200,
    )?;
    expect_field(&message["data"], "status", &json!("failed"))?;
    expect_field(
        &message["data"],
        "payload_reference",
        &json!(format!("supplier-order-action:{}", string(action, "id")?)),
    )?;
    fixture_work_item(session, &fixture, id)?;
    expect_field(&session.supplier_fixture_status()?, "place_calls", &json!(0))
}

pub(super) fn mutually_exclusive_execution_setup(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = OrderFixture::with_mode(session, "catalog")?;
    let order = fixture.supplier.send(session, "POST", ORDERS, Some(&fixture.order(NUMBER)), 200)?;
    let id = string(&order["data"], "id")?;
    let initial = fixture.detail(session, id)?;
    let result = response(
        case,
        session,
        Some(&fixture.supplier.admin),
        &[
            ("supplier_order_id", id),
            ("operation_key", "it-exclude-address-and-choice"),
            ("confirmed_town_ticket", "isolated-address-ticket-not-read"),
        ],
    )?;
    error(&result, "INVALID_REQUEST", None)?;
    let message = string(&result, "errorMessage")?;
    check(
        message.contains("收货地址、坐标或确认配送方案"),
        &format!("expected mutually exclusive execution selection, got {message}"),
    )?;
    check(fixture.detail(session, id)? == initial, "rejected setup changed the persisted supplier order")
}

pub(super) fn callback_intake(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let supplier = fixture.make_supplier(session)?;
    let setup = session.supplier_fixture_setup(
        "callbacks",
        string(&supplier["data"], "supplier_id")?,
        &fixture.maintainer_id,
    )?;
    let connection = string(&setup, "connection_id")?;
    let path = bind_template(
        &case.url,
        &[("dangaoshushu_connection_id", connection), ("missing_connection_id", ABSENT_FIXTURE_ID)],
    )?;
    let intake = session.supplier_fixture_status()?;
    let mut vendor_body = intake["callback_envelope"].clone();
    vendor_body["data"] = json!([{"product_id":"product-1","spec_id":"spec-1","price":"11.00"}]);
    if case.id == "TC_3192" {
        vendor_body["sign"] = json!("unsigned-fixture-envelope");
    }
    if matches!(case.id.as_str(), "TC_3193" | "TC_3194") {
        vendor_body = json!({});
    }
    let bytes = serde_json::to_vec(&vendor_body)?;
    let post = || session.send(&case.method, &path, &[("content-type", "application/json")], Some(&bytes));
    let result = post()?;
    result.expect_status(&case.method, &path, case.expected_status)?;
    let body = result.json()?;
    match case.id.as_str() {
        "TC_1354" => {
            expect_field(&body, "code", &json!(200))?;
            expect_field(&body, "message", &json!("success"))?;
            let replay = post()?;
            replay.expect_status(&case.method, &path, case.expected_status)?;
            check(replay.body == result.body, "callback replay changed protocol confirmation")?;
            let reads = session.supplier_fixture_status()?;
            let [receipt] = array(&reads, "receipts")? else {
                return Err("callback replay should create one receipt".into());
            };
            expect_field(receipt, "status", &json!("received"))?;
            expect_field(&receipt["hints"][0], "object_id", &json!("spec-1"))?;
            expect_field(&reads, "callback_reads", &json!(0))
        },
        "TC_3192" | "TC_3193" | "TC_3194" => {
            let code = match case.id.as_str() {
                "TC_3192" => "UNAUTHENTICATED",
                "TC_3193" => "INVALID_REQUEST",
                _ => "NOT_FOUND",
            };
            error(&body, code, None)?;
            expect_field(&session.supplier_fixture_status()?, "receipts", &json!([]))
        },
        _ => unreachable!(),
    }
}
