use super::*;

const ACCOUNT: &str = "supplier-it-user";
pub(super) const PASSWORD: &str = "fixture-portal-password";
const ACCOUNT_KEY: &str = "open-supplier-portal-account";
const ACCOUNTS: &str = "/admin/supplier-portal/accounts";
const SESSION: &str = "/supplier-portal/session";

pub(super) fn open_account(session: &TestSession, fixture: &SupplierSetup, supplier: &str) -> Result<Value> {
    fixture.send(
        session,
        "POST",
        ACCOUNTS,
        Some(&json!({
            "supplier_id":supplier,"account":ACCOUNT,"name":"测试门户人员","password":PASSWORD,
            "role":"maintainer","idempotency_key":ACCOUNT_KEY,
        })),
        200,
    )
}

pub(super) fn credentials(session: &TestSession, password: &str) -> Result<Value> {
    session.request(
        "POST",
        "/supplier-portal/login",
        None,
        Some(&json!({"account":ACCOUNT,"password":password})),
        200,
    )
}

pub(super) fn token(login: &Value) -> Result<&str> {
    string(&login["data"], "token")
}

fn verify_profile(actual: &Value, supplier: &str) -> Result<()> {
    expect_field(actual, "account", &json!(ACCOUNT))?;
    expect_field(actual, "supplier_id", &json!(supplier))?;
    expect_field(actual, "role", &json!("maintainer"))?;
    string(actual, "account_id")?;
    Ok(())
}

pub(super) fn accounts(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let supplier = fixture.make_supplier(session)?;
    let supplier_id = string(&supplier["data"], "supplier_id")?;
    let original = match case.id.as_str() {
        "TC_1468" | "TC_1472" | "TC_3317" => Some(open_account(session, &fixture, supplier_id)?),
        _ => None,
    };
    let (operation, account_id, original_login) = if case.id == "TC_1472" {
        (
            "disable-supplier-portal-account",
            string(&original.as_ref().unwrap()["data"], "account_id")?,
            Some(credentials(session, PASSWORD)?),
        )
    } else {
        (ACCOUNT_KEY, "", None)
    };
    let result = response(
        case,
        session,
        Some(&fixture.admin),
        &[
            ("supplier_id", supplier_id),
            ("portal_test_account", ACCOUNT),
            ("portal_test_password", PASSWORD),
            ("operation_key", operation),
            ("portal_account_id", account_id),
        ],
    )?;
    let data = &result["data"];
    check(!result.to_string().contains(PASSWORD), "portal management response includes test password")?;
    match case.id.as_str() {
        "TC_1468" => {
            expect_field(data, "total", &json!(1))?;
            let items = array(data, "items")?;
            check(items.len() == 1, "expected exactly one fixture account")?;
            expect_field(&items[0], "account_version", &json!(1))?;
            expect_field(&items[0], "binding_version", &json!(1))?;
            verify_profile(&items[0], supplier_id)
        },
        "TC_1470" => {
            verify_profile(data, supplier_id)?;
            expect_field(data, "active", &json!(true))?;
            expect_field(data, "account_version", &json!(1))?;
            expect_field(data, "binding_version", &json!(1))?;
            let login = credentials(session, PASSWORD)?;
            expect_field(&login["data"]["profile"], "account_id", &data["account_id"])
        },
        "TC_1471" => error(&result, "REQUEST_FIELD_INVALID", Some("role")),
        "TC_1472" => {
            expect_field(data, "active", &json!(false))?;
            let denied =
                session.request("GET", SESSION, Some(token(&original_login.unwrap())?), None, 401)?;
            error(&denied, "UNAUTHENTICATED", None)
        },
        "TC_1473" | "TC_1475" => empty_page(data),
        "TC_3316" => error(&result, "INVALID_REQUEST", None),
        "TC_3317" => {
            expect_field(data, "account_id", &original.unwrap()["data"]["account_id"])?;
            let accounts =
                fixture.send(session, "GET", &format!("{ACCOUNTS}?supplier_id={supplier_id}"), None, 200)?;
            expect_field(&accounts["data"], "total", &json!(1))?;
            let items = array(&accounts["data"], "items")?;
            check(items.len() == 1, "portal account unexpectedly duplicated on retry")?;
            expect_field(&items[0], "account_id", &data["account_id"])
        },
        _ => unreachable!(),
    }
}

pub(super) fn login(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let supplier = fixture.make_supplier(session)?;
    let supplier_id = string(&supplier["data"], "supplier_id")?;
    let account = open_account(session, &fixture, supplier_id)?;
    let result = response(
        case,
        session,
        None,
        &[("portal_test_account", ACCOUNT), ("portal_test_password", PASSWORD)],
    )?;
    match case.id.as_str() {
        "TC_1428" => {
            token(&result)?;
            let profile = &result["data"]["profile"];
            expect_field(profile, "account_id", &account["data"]["account_id"])?;
            verify_profile(profile, supplier_id)
        },
        "TC_1429" => {
            error(&result, "UNAUTHENTICATED", None)?;
            expect_field(&result, "data", &Value::Null)
        },
        "TC_1430" => error(&result, "REQUEST_FIELD_INVALID", Some("password")),
        _ => unreachable!(),
    }
}

pub(super) fn session_cases(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let supplier = fixture.make_supplier(session)?;
    let supplier_id = string(&supplier["data"], "supplier_id")?;
    let account = open_account(session, &fixture, supplier_id)?;
    let login = credentials(session, PASSWORD)?;
    let original_token = token(&login)?;
    if matches!(case.id.as_str(), "TC_1440" | "TC_1458") {
        return raw_portal(case, session, original_token);
    }
    let result = response(
        case,
        session,
        Some(original_token),
        &[
            ("portal_test_password", PASSWORD),
            ("operation_key", "supplier-portal-operation"),
            ("supplier_profile_id", string(&supplier["data"], "revision_id")?),
            ("supplier_sku_code", "IT-PORTAL-PRODUCT-01"),
            ("business_date", BUSINESS_DATE),
        ],
    )?;
    let data = &result["data"];
    match case.id.as_str() {
        "TC_1431" => {
            let next_version =
                account["data"]["account_version"].as_u64().ok_or("expected original account version")? + 1;
            expect_field(data, "account_version", &json!(next_version))?;
            let old = session.request("GET", SESSION, Some(original_token), None, 401)?;
            error(&old, "UNAUTHENTICATED", None)?;
            let relogin = credentials(session, "new-test-password-01")?;
            verify_profile(&relogin["data"]["profile"], supplier_id)
        },
        "TC_1432" => {
            error(&result, "UNAUTHENTICATED", None)?;
            let session_result = session.request("GET", SESSION, Some(original_token), None, 200)?;
            verify_profile(&session_result["data"], supplier_id)?;
            expect_field(&session_result["data"], "account_version", &account["data"]["account_version"])
        },
        "TC_1433" => verify_profile(data, supplier_id),
        "TC_1435" | "TC_1443" => empty_page(data),
        "TC_1442" => error(&result, "QUERY_INVALID", None),
        "TC_1445" => {
            expect_field(data, "supplier_no", &json!(SUPPLIER_NUMBER))?;
            expect_field(data, "supplier_name", &json!(SUPPLIER_NAME))?;
            expect_field(data, "settlement_mode", &json!("monthly"))?;
            expect_field(data, "payment_term", &json!("PERIOD_MONTH_15"))
        },
        "TC_1453" => {
            string(data, "id")?;
            expect_field(data, "status", &json!("DRAFT"))?;
            expect_field(&data["input"]["brand"], "raw_name", &json!("测试品牌"))?;
            expect_field(&data["input"]["category"], "raw_name", &json!("测试/新品"))?;
            expect_field(&data["input"]["skus"][0], "ordering_code", &json!("IT-PORTAL-PRODUCT-01"))?;
            let products = fixture.send(session, "GET", "/admin/products?page=1&page_size=10", None, 200)?;
            expect_field(&products["data"], "total", &json!(0))
        },
        "TC_1454" => {
            string(data, "id")?;
            expect_field(data, "status", &json!("DRAFT"))?;
            let official =
                session.request("GET", "/supplier-portal/cooperation", Some(original_token), None, 200)?;
            expect_field(&official["data"], "current_profile_id", &supplier["data"]["revision_id"])?;
            expect_field(&official["data"], "version", &json!(1))
        },
        "TC_3271" | "TC_3272" | "TC_3280" => error(&result, "INVALID_REQUEST", None),
        _ => unreachable!(),
    }
}

fn raw_portal(case: &Case, session: &TestSession, token: &str) -> Result<()> {
    let authorization = format!("Bearer {token}");
    let result = session.send(&case.method, &case.url, &[("authorization", &authorization)], None)?;
    check(
        result.status == case.expected_status,
        &format!("expected HTTP {}, got {}", case.expected_status, result.status),
    )?;
    if case.id == "TC_1458" {
        check(
            result.headers.get("cache-control").and_then(|value| value.to_str().ok())
                == Some("private, no-store"),
            "portal task list cache control must be private, no-store",
        )?;
        let body = result.json()?;
        expect_field(&body, "success", &json!(true))?;
        empty_page(&body["data"])?;
    }
    Ok(())
}

fn empty_page(data: &Value) -> Result<()> {
    expect_field(data, "total", &json!(0))?;
    expect_field(data, "items", &json!([]))?;
    expect_field(data, "page", &json!(1))?;
    expect_field(data, "page_size", &json!(10))
}

pub(super) fn required_supplier(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let result = response(case, session, Some(&admin), &[])?;
    error(&result, "QUERY_INVALID", None)
}

pub(super) fn dictionary(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let (name, path, query_name) = if case.id == "TC_1439" {
        ("SupplierDictionaryCategory", "/admin/product-categories", "category_search")
    } else {
        ("SupplierDictionaryUnit", "/admin/unit-of-measures", "unit_search")
    };
    let mut input = json!({"name":name});
    if case.id == "TC_1439" {
        input["product_kind"] = json!("PHYSICAL");
    } else {
        input["unit_code"] = json!("IT-DICT-UNIT");
        input["symbol"] = json!("台");
        input["quantity_scale"] = json!(0);
    }
    let entry = fixture.send(session, "POST", path, Some(&input), 200)?;
    let login = if case.id == "TC_1439" {
        let supplier = fixture.make_supplier(session)?;
        open_account(session, &fixture, string(&supplier["data"], "supplier_id")?)?;
        Some(credentials(session, PASSWORD)?)
    } else {
        None
    };
    let operator = match &login {
        Some(login) => token(login)?,
        None => &fixture.admin,
    };
    let result = response(case, session, Some(operator), &[(query_name, name)])?;
    let entry_id = string(&entry["data"], "id")?;
    let returned = array(&result, "data")?
        .iter()
        .find(|item| item["id"] == entry_id)
        .ok_or("created dictionary entry omitted from results")?;
    expect_field(returned, "name", &json!(name))?;
    expect_field(returned, "version", &entry["data"]["version"])?;
    string(returned, "code")?;
    Ok(())
}
