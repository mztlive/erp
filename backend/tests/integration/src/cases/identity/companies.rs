use super::*;

const COMPANY_NO: &str = "ERP-IT-COMPANY";
const LEGAL_NAME: &str = "集成测试公司";
const ALIAS: &str = "测试别名";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    match case.id.as_str() {
        "TC_326" | "TC_327" | "TC_1985" => list(case, session, &admin),
        "TC_328" | "TC_329" | "TC_330" | "TC_331" | "TC_1984" | "TC_1986" | "TC_1987" | "TC_1992" => {
            create(case, session, &admin)
        },
        "TC_332" | "TC_333" | "TC_1989" => detail(case, session, &admin),
        "TC_1988" => deleted_company_number(case, session, &admin),
        "TC_334" | "TC_335" | "TC_336" | "TC_337" | "TC_338" | "TC_1990" | "TC_1991" => {
            update(case, session, &admin)
        },
        _ => Err(format!("unknown company scenario {}", case.id).into()),
    }
}

fn deleted_company_number(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let code = "IT-HISTORY-COMPANY-REMOVED";
    let response = session.request(
        "POST",
        "/admin/companies",
        Some(admin),
        Some(&json!({"party_no": code, "legal_name": "集成测试公司补充", "status": "active"})),
        200,
    )?;
    ok(&response)?;
    let id = text(&response["data"], "id")?;
    session.change_master_history_fixture("soft_delete_company", id)?;
    let path = format!("/admin/companies/{id}");
    let removed = session.request("GET", &path, Some(admin), None, 404)?;
    failed(&removed, "NOT_FOUND")?;
    let rejected = exercise(case, session, Some(admin), &[("deleted_company_no", code)])?;
    failed(&rejected, "CONFLICT")?;
    failed(&session.request("GET", &path, Some(admin), None, 404)?, "NOT_FOUND")?;
    let directory = get_data(session, admin, &format!("/admin/companies?keyword={code}"))?;
    expect_field(&directory, "total", &json!(0))?;
    expect_field(&directory, "items", &json!([]))
}

fn seed(
    session: &TestSession,
    admin: &str,
    number: &str,
    name: &str,
    alias: &str,
    status: &str,
    credit: Option<&str>,
) -> Result<Value> {
    let response = session.request(
        "POST",
        "/admin/companies",
        Some(admin),
        Some(&json!({
            "party_no": number, "legal_name": name,
            "short_name": if number == COMPANY_NO { "集成测试" } else { "其他简称" },
            "aliases": [alias], "status": status, "unified_credit_code": credit,
        })),
        200,
    )?;
    ok(&response)?;
    Ok(response["data"].clone())
}

fn lookup(session: &TestSession, admin: &str, company: &Value) -> Result<Value> {
    get_data(session, admin, &format!("/admin/companies/{}", text(company, "id")?))
}

fn by_number(session: &TestSession, admin: &str) -> Result<Vec<Value>> {
    let page = get_data(session, admin, "/admin/companies?page_size=100")?;
    Ok(array(&page, "items")?.iter().filter(|company| company["party_no"] == COMPANY_NO).cloned().collect())
}

fn list(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let fixture = match case.id.as_str() {
        "TC_326" => {
            let company = seed(
                session,
                admin,
                COMPANY_NO,
                LEGAL_NAME,
                "integration-company-keyword",
                "disabled",
                None,
            )?;
            seed(
                session,
                admin,
                "ERP-IT-COMPANY-ACTIVE",
                "其他集成公司",
                "integration-company-keyword-other",
                "active",
                None,
            )?;
            Some(company)
        },
        "TC_1985" => Some(seed(session, admin, COMPANY_NO, LEGAL_NAME, "Sample（Name）", "active", None)?),
        _ => None,
    };
    let result = exercise(case, session, Some(admin), &[("company_keyword", "integration-company-keyword")])?;
    ok(&result)?;
    let data = &result["data"];
    if let Some(company) = fixture {
        expect_field(data, "total", &json!(1))?;
        expect_field(data, "page", &json!(1))?;
        expect_field(data, "page_size", &json!(10))?;
        expect_field(data, "items", &json!([company]))
    } else {
        expect_field(data, "page", &json!(1))?;
        expect_field(data, "page_size", &json!(100))
    }
}

fn create(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let before = match case.id.as_str() {
        "TC_329" | "TC_330" => Some(seed(session, admin, COMPANY_NO, LEGAL_NAME, ALIAS, "active", None)?),
        "TC_1986" => Some(seed(
            session,
            admin,
            "ERP-IT-COMPANY-OTHER",
            "其他集成公司",
            "Sample（Name）",
            "active",
            None,
        )?),
        _ => None,
    };
    let response = exercise(case, session, Some(admin), &[("new_company_no", COMPANY_NO)])?;
    match case.id.as_str() {
        "TC_328" => {
            ok(&response)?;
            let data = &response["data"];
            text(data, "id")?;
            expect_field(data, "party_no", &json!(COMPANY_NO))?;
            expect_field(data, "legal_name", &json!(LEGAL_NAME))?;
            expect_field(data, "aliases", &json!([ALIAS]))?;
            expect_field(data, "version", &json!(1))?;
            expect_field(data, "status", &json!("active"))?;
            ensure(lookup(session, admin, data)? == *data, "company detail differs from created company")
        },
        "TC_329" => {
            ok(&response)?;
            let original = before.as_ref().ok_or("missing original company")?;
            expect_field(&response, "data", original)?;
            ensure(by_number(session, admin)? == [original.clone()], "company replay changed the list")
        },
        "TC_330" | "TC_1986" => {
            failed(&response, "CONFLICT")?;
            let original = before.as_ref().ok_or("missing original company")?;
            ensure(lookup(session, admin, original)? == *original, "conflict changed the existing company")?;
            let expected = if case.id == "TC_330" { vec![original.clone()] } else { vec![] };
            ensure(by_number(session, admin)? == expected, "conflict wrote an unexpected company")
        },
        "TC_1984" => {
            ok(&response)?;
            expect_field(&response["data"], "legal_name", &json!("集成测试公司补充"))?;
            expect_field(&response["data"], "short_name", &Value::Null)?;
            expect_field(&response["data"], "aliases", &json!(["A-别名", "Z-别名"]))
        },
        "TC_331" | "TC_1987" | "TC_1992" => {
            let code = if case.id == "TC_1992" { "REQUEST_FIELD_INVALID" } else { "INVALID_REQUEST" };
            failed(&response, code)?;
            ensure(by_number(session, admin)?.is_empty(), "invalid company was created")
        },
        _ => unreachable!(),
    }
}

fn detail(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    if case.id == "TC_333" {
        let body = session.request(
            "POST",
            "/admin/parties",
            Some(admin),
            Some(&json!({
                "party_no": "ERP-IT-ORDINARY-PARTY",
                "legal_name": "集成测试普通主体",
                "change_reason": "新建测试主体",
            })),
            200,
        )?;
        let id = text(&body["data"], "id")?;
        let response = exercise(case, session, Some(admin), &[("ordinary_party_id", id)])?;
        return failed(&response, "NOT_FOUND");
    }

    let company = seed(session, admin, COMPANY_NO, LEGAL_NAME, ALIAS, "disabled", None)?;
    let vars = [("company_id", text(&company, "id")?)];
    if case.id == "TC_1989" {
        provision(session, admin, TEST_ACCOUNT, TEST_PASSWORD, &["company:list"], &[])?;
        let restricted = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
        let response = exercise(case, session, Some(&restricted), &vars)?;
        failed(&response, "PERMISSION_DENIED")?;
        expect_field(&response, "requiredPermission", &json!("company:detail"))?;
        return expect_field(&response, "data", &Value::Null);
    }
    let response = exercise(case, session, Some(admin), &vars)?;
    ok(&response)?;
    expect_field(&response, "data", &company)
}

fn update(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let credit = (case.id == "TC_1990").then_some("91350100M000100Y43");
    let original = seed(session, admin, COMPANY_NO, LEGAL_NAME, ALIAS, "active", credit)?;
    let id = text(&original, "id")?;
    let vars = [("company_id", id), ("company_no", COMPANY_NO), ("other_company_no", "ERP-IT-OTHER-COMPANY")];
    let previous = match case.id.as_str() {
        "TC_335" => exercise(case, session, Some(admin), &vars)?["data"].clone(),
        "TC_338" => session.request(
            "PUT",
            &format!("/admin/companies/{id}"),
            Some(admin),
            Some(&json!({
                "party_no": COMPANY_NO, "legal_name": "其他已写入公司名称", "short_name": "集成测试",
                "aliases": [ALIAS], "status": "active", "version": 1,
            })),
            200,
        )?["data"]
            .clone(),
        "TC_1991" => {
            seed(session, admin, "ERP-IT-COMPANY-OTHER", "其他集成公司", "Sample（Name）", "active", None)?;
            original.clone()
        },
        _ => original.clone(),
    };
    let response = exercise(case, session, Some(admin), &vars)?;
    match case.id.as_str() {
        "TC_334" | "TC_1990" => {
            ok(&response)?;
            let data = &response["data"];
            expect_field(data, "id", &json!(id))?;
            expect_field(data, "party_no", &json!(COMPANY_NO))?;
            expect_field(data, "version", &json!(2))?;
            if case.id == "TC_334" {
                expect_field(data, "legal_name", &json!("集成测试公司已变更"))?;
                expect_field(data, "status", &json!("disabled"))?;
            } else {
                expect_field(data, "unified_credit_code", &Value::Null)?;
            }
            ensure(lookup(session, admin, data)? == *data, "updated company differs from detail")
        },
        "TC_335" => {
            ok(&response)?;
            expect_field(&response, "data", &previous)?;
            expect_field(&previous, "version", &json!(2))?;
            ensure(lookup(session, admin, &original)? == previous, "company update replay wrote a revision")
        },
        "TC_336" | "TC_337" | "TC_338" | "TC_1991" => {
            let code = if case.expected_status == 409 { "CONFLICT" } else { "INVALID_REQUEST" };
            failed(&response, code)?;
            ensure(lookup(session, admin, &original)? == previous, "rejected update changed the company")
        },
        _ => unreachable!(),
    }
}
