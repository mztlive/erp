//! Supplier portal approvals, scopes, offering changes and asynchronous tasks.

use super::*;
use crate::client::HttpResponse;
use base64::prelude::{BASE64_STANDARD, Engine as _};

const PORTAL: &str = "/supplier-portal";
const APPLICATIONS: &str = "/supplier-portal/applications";
const ADMIN_APPS: &str = "/admin/supplier-portal/applications";
const GRANTS: &str = "/admin/supplier-portal/catalog-grants";
const TASKS: &str = "/supplier-portal/data-transfers";
const TEST_KEY: &str = "portal-acceptance-case";

struct PortalFixture {
    setup: SupplierSetup,
    supplier_id: String,
    sku: Value,
    offering_id: String,
    account_id: String,
    token: String,
}

impl PortalFixture {
    fn new(session: &TestSession, readonly: bool) -> Result<Self> {
        let setup = SupplierSetup::new(session)?;
        let supplier = super::offerings::physical_supplier(&setup, session)?;
        let supplier_id = string(&supplier["data"], "supplier_id")?.to_owned();
        let sku = super::offerings::sku_with_price(session, &setup, "PORTAL", "30.00")?;
        let offering = super::offerings::offering_with_price(
            session,
            &setup,
            &supplier_id,
            string(&sku, "id")?,
            "PORTAL",
            "17.00",
        )?;
        let account = if readonly {
            setup.send(
                session,
                "POST",
                "/admin/supplier-portal/accounts",
                Some(&json!({"supplier_id":supplier_id,
                "account":"supplier-it-user","name":"供应商只读测试账号","password":super::portal::PASSWORD,
                "role":"read_only","idempotency_key":"portal-read-only-fixture"})),
                200,
            )?
        } else {
            super::portal::open_account(session, &setup, &supplier_id)?
        };
        let account_id = string(&account["data"], "account_id")?.to_owned();
        let login = super::portal::credentials(session, super::portal::PASSWORD)?;
        let token = super::portal::token(&login)?.to_owned();
        let offering_id = string(&offering, "offering_id")?.to_owned();
        Ok(Self { setup, supplier_id, sku, offering_id, account_id, token })
    }

    fn request(
        &self,
        session: &TestSession,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value> {
        Ok(session.request(method, path, Some(&self.token), body, 200)?["data"].clone())
    }

    fn offering(&self, session: &TestSession) -> Result<Value> {
        self.request(session, "GET", &format!("{PORTAL}/offerings/{}", self.offering_id), None)
    }

    fn snapshot(&self) -> Value {
        json!({"kind":"TERMS_CHANGE","offering_id":self.offering_id,"expected_offering_version":1,
            "expected_revision_no":1,"terms":{"dropship_supply_price_gross":"15.00","bulk_supply_price_gross":"12.00",
                "input_tax_rate":"0.13","bulk_minimum_order_quantity":"100","valid_from":BUSINESS_DATE}})
    }

    fn draft(&self, session: &TestSession, key: &str) -> Result<Value> {
        self.request(
            session,
            "POST",
            APPLICATIONS,
            Some(&json!({"idempotency_key":key,"reason":"原始冻结条款测试","snapshot":self.snapshot()})),
        )
    }

    fn submit(&self, session: &TestSession, id: &str) -> Result<Value> {
        self.request(
            session,
            "POST",
            &format!("{APPLICATIONS}/{id}/submit"),
            Some(&json!({"idempotency_key":"portal-fixture-draft-submission","expected_version":1})),
        )
    }

    fn read_application(&self, session: &TestSession, id: &str) -> Result<Value> {
        self.request(session, "GET", &format!("{APPLICATIONS}/{id}"), None)
    }

    fn admin_application(&self, session: &TestSession, id: &str) -> Result<Value> {
        Ok(self.setup.send(session, "GET", &format!("{ADMIN_APPS}/{id}"), None, 200)?["data"].clone())
    }

    fn work(&self, session: &TestSession, id: &str) -> Result<Value> {
        Ok(self.setup.send(session, "GET", &format!("/admin/work-items/{id}"), None, 200)?["data"].clone())
    }

    fn sync_grant(&self, session: &TestSession, active: bool, key: &str) -> Result<Value> {
        let mut body = json!({"idempotency_key":key,"supplier_id":self.supplier_id,"sku_id":self.sku["id"],"active":active});
        if !active {
            body["expected_version"] = json!(1);
        }
        Ok(self.setup.send(session, "POST", GRANTS, Some(&body), 200)?["data"].clone())
    }
}

pub(super) fn availability(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = PortalFixture::new(session, case.id == "TC_1447")?;
    if case.id == "TC_3274" {
        fixture.request(
            session,
            "POST",
            &format!("{PORTAL}/offerings/{}/availability", fixture.offering_id),
            Some(&json!({
                "expected_version":1,"availability_status":"AVAILABLE","available_quantity":"40",
                "reason":"已更新到新可供版本","idempotency_key":"portal-stale-baseline"
            })),
        )?;
    }
    let before = fixture.offering(session)?;
    let result = response(
        case,
        session,
        Some(&fixture.token),
        &[("offering_id", &fixture.offering_id), ("operation_key", TEST_KEY)],
    )?;
    let data = &result["data"];
    let after = fixture.offering(session)?;
    expect_field(&after, "current_revision_id", &before["current_revision_id"])?;
    expect_field(&after, "terms", &before["terms"])?;
    match case.id.as_str() {
        "TC_1436" => {
            expect_field(data, "id", &json!(fixture.offering_id))?;
            expect_field(data, "sku_id", &fixture.sku["id"])?;
            expect_field(data, "availability_version", &json!(1))?;
            expect_field(data, "available_quantity", &json!("120"))?;
            expect_field(data, "terms", &before["terms"])
        },
        "TC_1437" => {
            let [row] = array(&result, "data")? else {
                return Err("expected original offering revision".into());
            };
            expect_field(row, "revision_no", &json!(1))?;
            expect_field(row, "id", &before["current_revision_id"])?;
            expect_field(row, "terms", &before["terms"])
        },
        "TC_1446" | "TC_3275" => {
            let (status, quantity) =
                if case.id == "TC_3275" { ("UNAVAILABLE", Value::Null) } else { ("AVAILABLE", json!("20")) };
            expect_field(&after, "availability_status", &json!(status))?;
            expect_field(&after, "available_quantity", &quantity)?;
            expect_field(&after, "availability_version", &json!(2))?;
            expect_field(&data["before"], "availability_status", &before["availability_status"])?;
            expect_field(&data["after"], "availability_status", &after["availability_status"])
        },
        "TC_1455" => {
            expect_field(data, "valid", &json!(true))?;
            expect_field(&data["rows"][0], "row_id", &json!("row-1"))?;
            expect_field(&data["rows"][0], "status", &json!("valid"))?;
            expect_field(&after, "available_quantity", &before["available_quantity"])?;
            expect_field(&after, "availability_version", &before["availability_version"])
        },
        "TC_1447" | "TC_3274" | "TC_3276" | "TC_3281" | "TC_3282" => {
            match case.id.as_str() {
                "TC_1447" => error(&result, "PERMISSION_DENIED", None)?,
                "TC_3274" => error(&result, "CONFLICT", None)?,
                "TC_3276" => error(&result, "REQUEST_FIELD_INVALID", Some("terms"))?,
                _ => error(&result, "INVALID_REQUEST", None)?,
            }
            expect_field(&after, "available_quantity", &before["available_quantity"])?;
            expect_field(&after, "availability_version", &before["availability_version"])
        },
        _ => unreachable!(),
    }
}

fn read_scope_page(fixture: &PortalFixture, session: &TestSession, expected: Option<&str>) -> Result<()> {
    let page = fixture.request(session, "GET", &format!("{PORTAL}/catalog?page=1&page_size=10"), None)?;
    let items = array(&page, "items")?;
    match expected {
        Some(id) => {
            let [item] = items else { return Err("one eligible SKU expected in the portal catalog".into()) };
            expect_field(item, "id", &json!(id))?;
            expect_field(&page, "total", &json!(1))
        },
        None => expect_field(&page, "total", &json!(0)),
    }
}

pub(super) fn grants(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = PortalFixture::new(session, false)?;
    let sku_id = string(&fixture.sku, "id")?;
    if matches!(case.id.as_str(), "TC_1438" | "TC_3319") {
        fixture.sync_grant(session, true, "portal-catalog-grant-fixture")?;
        super::offerings::sku(session, &fixture.setup, "NON-GRANTED")?;
    }
    let token = if case.id == "TC_1438" { &fixture.token } else { &fixture.setup.admin };
    let result = response(
        case,
        session,
        Some(token),
        &[("supplier_id", &fixture.supplier_id), ("sku_id", sku_id), ("operation_key", TEST_KEY)],
    )?;
    match case.id.as_str() {
        "TC_1438" => {
            let [item] = array(&result["data"], "items")? else {
                return Err("expected one explicitly granted SKU".into());
            };
            expect_field(item, "id", &json!(sku_id))?;
            expect_field(&result["data"], "total", &json!(1))
        },
        "TC_1474" | "TC_3319" => {
            let active = case.id == "TC_1474";
            expect_field(&result["data"], "active", &json!(active))?;
            expect_field(&result["data"], "sku_id", &json!(sku_id))?;
            expect_field(&result["data"], "supplier_id", &json!(fixture.supplier_id))?;
            read_scope_page(&fixture, session, active.then_some(sku_id))
        },
        _ => unreachable!(),
    }
}

pub(super) fn session_scope(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = PortalFixture::new(session, false)?;
    if case.id == "TC_3267" {
        fixture.setup.send(session,"PUT",&format!("/admin/supplier-portal/accounts/{}",fixture.account_id),Some(&json!({
            "idempotency_key":"disable-original-binding","expected_account_version":1,"expected_binding_version":1,
            "role":"maintainer","active":false
        })),200)?;
    }
    if case.id == "TC_3268" {
        fixture.setup.send(
            session,
            "DELETE",
            &format!("/admin/suppliers/{}", fixture.supplier_id),
            None,
            200,
        )?;
    }
    let token = if case.id == "TC_1467" { &fixture.setup.admin } else { &fixture.token };
    let denied = response(case, session, Some(token), &[])?;
    error(&denied, "UNAUTHENTICATED", None)?;
    expect_field(&denied, "data", &Value::Null)
}

fn request_versioned(
    case: &Case,
    session: &TestSession,
    token: &str,
    vars: &[(&str, &str)],
) -> Result<Value> {
    let path = bind_template(&case.url, vars)?;
    let mut input: Value = serde_json::from_str(&bind_template(&case.payload, vars)?)?;
    for key in ["expected_version", "work_item_version"] {
        if let Some(value) = input[key].as_str() {
            input[key] = json!(value.parse::<u64>()?);
        }
    }
    let result = session.request(&case.method, &path, Some(token), Some(&input), case.expected_status)?;
    expect_field(&result, "success", &json!(case.expected_status < 400))?;
    Ok(result)
}

pub(super) fn application(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = PortalFixture::new(session, false)?;
    let draft =
        if case.id == "TC_1448" { None } else { Some(fixture.draft(session, "supplier-it-terms-draft")?) };
    let id = match &draft {
        Some(draft) => string(draft, "id")?,
        None => "",
    };
    let mut prior = Value::Null;
    let mut work_id = String::new();
    if matches!(
        case.id.as_str(),
        "TC_1444" | "TC_1452" | "TC_1476" | "TC_1477" | "TC_3270" | "TC_3277" | "TC_3322"
    ) {
        prior = fixture.submit(session, id)?;
        expect_field(&prior, "status", &json!("SUBMITTED"))?;
        let detail = fixture.admin_application(session, id)?;
        work_id = string(&detail, "work_item_id")?.into();
        expect_field(&fixture.work(session, &work_id)?, "status", &json!("OPEN"))?;
    }
    if case.id == "TC_3270" {
        fixture.draft(session, "supplier-it-unsubmitted-draft")?;
    }
    if case.id == "TC_3278" {
        prior = fixture.request(
            session,
            "PUT",
            &format!("{APPLICATIONS}/{id}"),
            Some(&json!({"idempotency_key":"supplier-it-draft-new-version",
            "reason":"当前草稿已经修订","snapshot":fixture.snapshot(),"expected_version":1})),
        )?;
    }
    let version = prior["version"].to_string();
    let vars = [
        ("portal_application_id", id),
        ("offering_id", &fixture.offering_id),
        ("operation_key", TEST_KEY),
        ("business_date", BUSINESS_DATE),
        ("portal_application_version", version.as_str()),
        ("work_item_id", work_id.as_str()),
        ("portal_review_work_item_version", "1"),
    ];
    let token = if case.module == "supplier_portal_admin" { &fixture.setup.admin } else { &fixture.token };
    let result = if matches!(case.id.as_str(), "TC_1452" | "TC_1477" | "TC_3277") {
        request_versioned(case, session, token, &vars)?
    } else {
        response(case, session, Some(token), &vars)?
    };
    let data = &result["data"];
    match case.id.as_str() {
        "TC_1444" | "TC_1476" => {
            expect_field(data, "id", &json!(id))?;
            expect_field(data, "status", &json!("SUBMITTED"))?;
            expect_field(&data["input"], "offering_id", &json!(fixture.offering_id))?;
            let submissions = array(data, "submissions")?;
            check(submissions.len() == 1, "submission history did not preserve the frozen draft")?;
            if case.id == "TC_1476" {
                expect_field(data, "work_item_id", &json!(work_id))?;
            }
            Ok(())
        },
        "TC_1448" | "TC_1449" => {
            expect_field(data, "status", &json!("DRAFT"))?;
            expect_field(&data["input"], "offering_id", &json!(fixture.offering_id))?;
            let version = if case.id == "TC_1448" { 1 } else { 2 };
            expect_field(data, "version", &json!(version))?;
            if case.id == "TC_1449" {
                expect_field(data, "reason", &json!("保存第二版说明"))?;
            }
            expect_field(&fixture.offering(session)?, "current_revision_no", &json!(1))
        },
        "TC_1450" => {
            expect_field(data, "status", &json!("SUBMITTED"))?;
            expect_field(data, "version", &json!(2))?;
            expect_field(&data["input"], "offering_id", &json!(fixture.offering_id))?;
            let admin = fixture.admin_application(session, id)?;
            let work = fixture.work(session, string(&admin, "work_item_id")?)?;
            expect_field(&work, "status", &json!("OPEN"))
        },
        "TC_1451" => error(&result, "REQUEST_FIELD_INVALID", Some("expected_version")),
        "TC_1452" | "TC_1477" | "TC_3322" => {
            let status = match case.id.as_str() {
                "TC_1452" => "WITHDRAWN",
                "TC_1477" => "RETURNED",
                _ => "EFFECTIVE",
            };
            let current = fixture.read_application(session, id)?;
            expect_field(&current, "status", &json!(status))?;
            expect_field(&current, "submissions", &prior["submissions"])?;
            check(
                fixture.work(session, &work_id)?["status"] != "OPEN",
                "portal review task should be closed",
            )?;
            if case.id == "TC_1477" {
                expect_field(&current["decisions"][0], "reason", &json!("请补充测试说明"))?;
            }
            expect_field(
                &fixture.offering(session)?,
                "current_revision_no",
                &json!(if case.id == "TC_3322" { 2 } else { 1 }),
            )
        },
        "TC_3270" => {
            let canonical = fixture.request(
                session,
                "GET",
                &format!("{APPLICATIONS}?status=SUBMITTED&page=1&page_size=100"),
                None,
            )?;
            let [only] = array(data, "items")? else {
                return Err("legacy status should select only submitted application".into());
            };
            expect_field(only, "id", &json!(id))?;
            expect_field(data, "items", &canonical["items"])
        },
        "TC_3277" | "TC_3278" | "TC_3279" => {
            error(&result, "CONFLICT", None)?;
            let current = fixture.read_application(session, id)?;
            let original = if case.id == "TC_3279" { draft.as_ref().unwrap() } else { &prior };
            for field in ["status", "version", "input", "submissions", "decisions"] {
                expect_field(&current, field, &original[field])?;
            }
            Ok(())
        },
        _ => unreachable!(),
    }
}

fn raw_portal_case(
    case: &Case,
    session: &TestSession,
    token: &str,
    vars: &[(&str, &str)],
) -> Result<HttpResponse> {
    let path = bind_template(&case.url, vars)?;
    let payload = if case.payload.is_empty() { None } else { Some(bind_template(&case.payload, vars)?) };
    let authorization = format!("Bearer {token}");
    let response = session.send(
        &case.method,
        &path,
        &[("authorization", &authorization), ("content-type", "application/json")],
        payload.as_deref().map(str::as_bytes),
    )?;
    response.expect_status(&case.method, &path, case.expected_status)?;
    Ok(response)
}

pub(super) fn data_tasks(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = PortalFixture::new(session, false)?;
    let operation = "portal-it-data-task";
    let mut transfer_id = String::new();
    if matches!(case.id.as_str(), "TC_1459" | "TC_1460" | "TC_1462") {
        let task=fixture.request(session,"POST",TASKS,Some(&json!({"request_id":operation,"kind":"portal_batch","input":{"mode":"availability","validate_only":true,
            "rows":[{"row_id":"row-1","idempotency_key":TEST_KEY,"input":{"expected_version":1,"availability_status":"AVAILABLE",
                "available_quantity":"20","reason":"补货测试","offering_id":fixture.offering_id}}]}})))?;
        transfer_id = string(&task, "id")?.into();
        if case.id == "TC_1462" {
            check(session.tick_data_transfer()? > 0, "portal worker did not claim the task")?;
        }
    }
    let response = raw_portal_case(
        case,
        session,
        &fixture.token,
        &[
            ("operation_id", operation),
            ("operation_key", TEST_KEY),
            ("offering_id", &fixture.offering_id),
            ("portal_transfer_id", &transfer_id),
        ],
    )?;
    let body = response.json()?;
    let data = &body["data"];
    if case.expected_status == 200 {
        check(
            response.headers.get("cache-control").and_then(|h| h.to_str().ok()) == Some("private, no-store"),
            "expected private, no-store for portal transfer",
        )?;
        expect_field(&body, "success", &json!(true))?;
    }
    match case.id.as_str() {
        "TC_1456" => {
            string(data, "id")?;
            Ok(())
        },
        "TC_1457" => error(&body, "REQUEST_FIELD_INVALID", Some("kind")),
        "TC_1459" => {
            expect_field(data, "id", &json!(transfer_id))?;
            expect_field(data, "status", &json!("pending"))?;
            expect_field(data, "processed_count", &json!(0))?;
            expect_field(data, "total_count", &json!(1))
        },
        "TC_1460" => {
            expect_field(data, "kind", &json!("portal_batch"))?;
            expect_field(data, "resume_state", &json!("pending"))?;
            expect_field(data, "can_recover", &json!(false))?;
            expect_field(&data["context"], "mode", &json!("availability"))?;
            check(data["context"].get("rows").is_none(), "transfer context exposed private input rows")
        },
        "TC_1462" => {
            for field in ["file_name", "content_type", "content_base64"] {
                string(data, field)?;
            }
            check(data.get("metadata").is_some(), "transfer result omitted metadata")
        },
        "TC_3283" => {
            error(&body, "PERMISSION_DENIED", None)?;
            let list = fixture.request(session, "GET", TASKS, None)?;
            expect_field(&list, "total", &json!(0))
        },
        _ => unreachable!(),
    }
}

pub(super) fn recover_original_transfer(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = PortalFixture::new(session, false)?;
    let row = json!({"row_id":"original-row","idempotency_key":"portal-it-original-write","input":{
        "expected_version":1,"availability_status":"AVAILABLE","available_quantity":"20",
        "reason":"补货测试","offering_id":fixture.offering_id
    }});
    let queue = |request_id: &str, recovery_only: bool| -> Result<String> {
        let result = fixture.request(session, "POST", TASKS, Some(&json!({
            "request_id":request_id,"kind":"portal_batch","input":{
                "mode":"availability","validate_only":recovery_only,"recovery_only":recovery_only,"rows":[row]
            }
        })))?;
        Ok(string(&result, "id")?.into())
    };
    let result_row = |file: &Value| -> Result<Value> {
        let content = BASE64_STANDARD.decode(string(file, "content_base64")?)?;
        let decoded: Value = serde_json::from_slice(&content)?;
        let [result] = array(&decoded, "rows")? else {
            return Err("expected exactly the original transfer row".into());
        };
        expect_field(result, "row_id", &row["row_id"])?;
        Ok(result.clone())
    };
    let unknown = queue("portal-it-receipt-recovery", true)?;
    let unknown_result = format!("{TASKS}/{unknown}/result");
    check(session.tick_data_transfer()? > 0, "original portal receipt check was not processed")?;
    let before = fixture.request(session, "GET", &unknown_result, None)?;
    expect_field(&result_row(&before)?, "status", &json!("unknown"))?;

    let committed = queue("portal-it-original-command", false)?;
    check(session.tick_data_transfer()? > 0, "the original portal write was not processed")?;
    let command = fixture.request(session, "GET", &format!("{TASKS}/{committed}/result"), None)?;
    let original = result_row(&command)?;
    expect_field(&original, "status", &json!("succeeded"))?;
    let offering = fixture.offering(session)?;
    expect_field(&offering, "availability_version", &json!(2))?;

    let response = raw_portal_case(case, session, &fixture.token, &[("portal_transfer_id", &unknown)])?;
    check(
        response.headers.get("cache-control").and_then(|header| header.to_str().ok())
            == Some("private, no-store"),
        "portal recovery result must be private and non-cacheable",
    )?;
    let envelope = response.json()?;
    expect_field(&envelope, "success", &json!(true))?;
    let recovered = &envelope["data"];
    string(recovered, "file_name")?;
    expect_field(recovered, "content_type", &before["content_type"])?;
    check(recovered.get("metadata").is_some(), "recovered transfer omitted metadata")?;
    let recovered_row = result_row(recovered)?;
    expect_field(&recovered_row, "status", &json!("replayed"))?;
    expect_field(&recovered_row, "result", &original["result"])?;
    check(
        fixture.offering(session)? == offering,
        "receipt recovery sent the original business command again",
    )?;
    let readback = fixture.request(session, "GET", &unknown_result, None)?;
    expect_field(&readback, "content_base64", &recovered["content_base64"])
}

pub(super) fn other_supplier_application(case: &Case, session: &TestSession) -> Result<()> {
    let first = PortalFixture::new(session, false)?;
    let mut profile = first.setup.supplier_profile("other-portal-profile");
    profile["party_no"] = json!("IT-PORTAL-OTHER-PARTY");
    profile["supplier_no"] = json!("IT-PORTAL-OTHER-SUPPLIER");
    profile["legal_name"] = json!("另一供应商");
    profile["capability_codes"] = json!(["physical"]);
    profile["capability_owners"] =
        json!([{"capability_code":"physical","owner_user_id":first.setup.maintainer_id}]);
    let other = first.setup.create_supplier(session, &profile)?;
    let supplier_id = string(&other["data"], "supplier_id")?;
    first.setup.send(session, "POST", "/admin/supplier-portal/accounts", Some(&json!({
        "supplier_id":supplier_id,"account":"supplier-it-other","name":"另一供应商门户人员",
        "password":super::portal::PASSWORD,"role":"maintainer","idempotency_key":"other-supplier-portal-account",
    })), 200)?;
    let login = session.request(
        "POST",
        "/supplier-portal/login",
        None,
        Some(&json!({
            "account":"supplier-it-other","password":super::portal::PASSWORD
        })),
        200,
    )?;
    let other_token = super::portal::token(&login)?;
    let draft =
        super::assets::portal_draft(session, other_token, "另一供应商的新品申请", "other-supplier-draft")?;
    let id = string(&draft, "id")?;
    session.request("GET", &format!("{APPLICATIONS}/{id}"), Some(other_token), None, 200)?;
    let denied = response(case, session, Some(&first.token), &[("other_supplier_application_id", id)])?;
    error(&denied, "NOT_FOUND", None)?;
    let absent_id = crate::spec::ABSENT_FIXTURE_ID;
    let absent =
        response(case, session, Some(&first.token), &[("other_supplier_application_id", absent_id)])?;
    error(&absent, "NOT_FOUND", None)?;
    for field in ["code", "errorMessage", "retryable", "data"] {
        expect_field(&denied, field, &absent[field])?;
    }
    expect_field(&denied, "data", &Value::Null)
}

pub(super) fn admin_read_models(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = PortalFixture::new(session, false)?;
    let admin = fixture.setup.admin.as_str();
    if case.id == "TC_1478" {
        let result = response(case, session, Some(admin), &[("offering_id", &fixture.offering_id)])?;
        expect_field(&result["data"], "offering_id", &json!(fixture.offering_id))?;
        expect_field(&result["data"], "page", &json!(1))?;
        expect_field(&result["data"], "page_size", &json!(10))?;
        expect_field(&result["data"], "total", &json!(0))?;
        return expect_field(&result["data"], "items", &json!([]));
    }
    if case.id == "TC_3320" {
        let sku_id = string(&fixture.sku, "id")?;
        let product_id = string(&fixture.sku, "product_id")?;
        let path = format!("/admin/products/{product_id}");
        let product = fixture.setup.send(session, "GET", &path, None, 200)?;
        let disabled = fixture.setup.send(
            session,
            "PUT",
            &format!("{path}/disable"),
            Some(&json!({
                "version":product["data"]["version"],"effective_from":"2026-01-01"
            })),
            200,
        )?;
        expect_field(&disabled["data"], "status", &json!("disabled"))?;
        let result = response(
            case,
            session,
            Some(admin),
            &[
                ("supplier_id", &fixture.supplier_id),
                ("disabled_sku_id", sku_id),
                ("operation_key", TEST_KEY),
            ],
        )?;
        return error(&result, "BUSINESS_RULE_BLOCKED", None);
    }
    if case.id == "TC_3321" {
        let draft = fixture.draft(session, "it-portal-admin-restricted-draft")?;
        let id = string(&draft, "id")?;
        fixture.submit(session, id)?;
        fixture.admin_application(session, id)?;
        let (_, out_of_scope) = super::integration_ops::operator(
            session,
            admin,
            "it-portal-detail-out-of-scope",
            &["supplier_portal_request:detail"],
        )?;
        let denied = response(case, session, Some(&out_of_scope), &[("portal_application_id", id)])?;
        error(&denied, "NOT_FOUND", None)?;
        return expect_field(&denied, "data", &Value::Null);
    }

    let draft = super::assets::portal_draft(
        session,
        &fixture.token,
        "公司商品候选核对",
        "it-portal-duplicate-draft",
    )?;
    let id = string(&draft, "id")?;
    super::assets::portal_image_for_review(session, &fixture.token, id)?;
    let current = fixture.read_application(session, id)?;
    let submitted = fixture.request(session, "POST", &format!("{APPLICATIONS}/{id}/submit"),
        Some(&json!({"idempotency_key":"it-portal-submit-duplicate-draft","expected_version":current["version"]})))?;
    expect_field(&submitted, "status", &json!("SUBMITTED"))?;
    let sku_no = string(&fixture.sku, "sku_no")?;
    let result =
        response(case, session, Some(admin), &[("portal_application_id", id), ("product_search", sku_no)])?;
    let duplicates = array(&result["data"], "duplicates")?;
    let product = duplicates
        .iter()
        .find(|product| product["product_id"] == fixture.sku["product_id"])
        .ok_or("expected the matching company product in duplicate suggestions")?;
    check(product["version"].as_u64().is_some(), "missing frozen company product version")?;
    string(product, "revision_id")?;
    let matched = array(product, "skus")?
        .iter()
        .find(|sku| sku["sku_id"] == fixture.sku["id"])
        .ok_or("expected matching company SKU in duplicate suggestions")?;
    expect_field(matched, "sku_no", &json!(sku_no))?;
    string(matched, "revision_id")?;
    check(matched["version"].as_u64().is_some(), "missing frozen company SKU version")
}

pub(super) fn category_mapping_history(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = PortalFixture::new(session, false)?;
    let draft = super::assets::portal_draft(
        session,
        &fixture.token,
        "历史分类映射测试商品",
        "it-prior-category-mapping",
    )?;
    let id = string(&draft, "id")?;
    super::assets::portal_image_for_review(session, &fixture.token, id)?;
    let current = fixture.read_application(session, id)?;
    let submitted = fixture.request(
        session,
        "POST",
        &format!("{APPLICATIONS}/{id}/submit"),
        Some(&json!({
            "idempotency_key":"it-submit-historical-category-mapping","expected_version":current["version"]
        })),
    )?;
    expect_field(&submitted, "status", &json!("SUBMITTED"))?;
    let admin_view = fixture.admin_application(session, id)?;
    let work_id = string(&admin_view, "work_item_id")?;
    let work = fixture.work(session, work_id)?;
    expect_field(&work, "status", &json!("OPEN"))?;
    let category = fixture.setup.send(
        session,
        "POST",
        "/admin/product-categories",
        Some(&json!({
            "name":"已审核正式分类","product_kind":"PHYSICAL"
        })),
        200,
    )?;
    let brand = fixture.setup.send(
        session,
        "POST",
        "/admin/product-brands",
        Some(&json!({"name":"测试品牌"})),
        200,
    )?;
    let unit = fixture.setup.send(
        session,
        "POST",
        "/admin/unit-of-measures",
        Some(&json!({
            "unit_code":"IT-PORTAL-REV-UNIT","name":"件","symbol":"件","quantity_scale":0
        })),
        200,
    )?;
    let review = fixture.setup.send(session,"POST",&format!("{ADMIN_APPS}/{id}/review"),Some(&json!({
        "idempotency_key":"it-confirm-historical-category-mapping","expected_version":submitted["version"],
        "work_item_id":work_id,"work_item_version":string(&work,"task_version")?.parse::<u64>()?,
        "decision":"approve","comment":"已核对供应商原始分类与公司字典",
        "availability_reported_at_confirmed":true,"maintainer_user_id":fixture.setup.maintainer_id,
        "normalized_product":{
            "name":"历史分类映射测试商品","brand_id":brand["data"]["id"],"brand_version":brand["data"]["version"],
            "category_id":category["data"]["id"],"category_version":category["data"]["version"],
            "category_hierarchy":[{"id":category["data"]["id"],"version":category["data"]["version"],
                "name":"已审核正式分类","parent_id":null,"product_kind":"PHYSICAL"}],
            "sku_mappings":[{"row_id":"row-1","name":"测试 SKU","unit_id":unit["data"]["id"],"unit_version":unit["data"]["version"]}]
        }
    })),200)?;
    expect_field(&review["data"], "status", &json!("EFFECTIVE"))?;
    let next = super::assets::portal_draft(
        session,
        &fixture.token,
        "当前不应改写的分类草稿",
        "it-current-unmapped-draft",
    )?;
    let next_id = string(&next, "id")?;
    let before = fixture.read_application(session, next_id)?;
    let result = response(
        case,
        session,
        Some(&fixture.token),
        &[("category_path", "%E6%B5%8B%E8%AF%95%2F%E6%96%B0%E5%93%81")],
    )?;
    let suggestion = &result["data"];
    string(suggestion, "mapping_id")?;
    expect_field(suggestion, "confirmed_category_id", &category["data"]["id"])?;
    expect_field(suggestion, "confirmed_category_version", &category["data"]["version"])?;
    expect_field(suggestion, "original_category_path", &json!("测试/新品"))?;
    expect_field(suggestion, "status", &json!("confirmation_required"))?;
    check(
        fixture.read_application(session, next_id)? == before,
        "category suggestion must leave the supplier draft unchanged",
    )
}

pub(super) fn independent_binding_version(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = PortalFixture::new(session, false)?;
    session.supplier_fixture_setup("callbacks", &fixture.supplier_id, &fixture.setup.maintainer_id)?;
    let seed = session.supplier_catalog_fixture(
        json!({"operation":"age_portal_binding","account_id":fixture.account_id}),
    )?;
    expect_field(&seed, "binding_version", &json!(2))?;
    let accounts =
        format!("/admin/supplier-portal/accounts?supplier_id={}&page=1&page_size=10", fixture.supplier_id);
    let before = fixture.setup.send(session, "GET", &accounts, None, 200)?;
    let [binding] = array(&before["data"], "items")? else {
        return Err("expected one portal account with an independently aged binding".into());
    };
    expect_field(binding, "account_version", &json!(1))?;
    expect_field(binding, "binding_version", &json!(2))?;
    let denied = response(
        case,
        session,
        Some(&fixture.setup.admin),
        &[
            ("portal_account_id", &fixture.account_id),
            ("operation_key", "it-independent-binding-lock-version"),
        ],
    )?;
    error(&denied, "CONFLICT", None)?;
    let stored = fixture.setup.send(session, "GET", &accounts, None, 200)?;
    check(
        stored["data"] == before["data"],
        "stale binding version must leave role, enablement and both versions unchanged",
    )
}
