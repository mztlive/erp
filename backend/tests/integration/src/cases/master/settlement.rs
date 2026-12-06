use serde_json::{Value, json};

use super::{Admin, empty, error, message_contains, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

const DIRECTORY: &str = "/admin/settlement-parties";
const COMPANIES: &str = "/admin/companies";
const CODE: &str = "IT-SETTLEMENT-ONE";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    match case.id.as_str() {
        "TC_1263" => {
            let company = create_company(&admin, CODE, "active")?;
            create_company(&admin, "IT-OTHER-COMPANY", "active")?;
            let viewer = admin.with_permissions(&[])?;
            let response = viewer.case(case, &[("company_keyword", CODE)], &[])?;
            directory_metadata(&response["data"])?;
            check_item(one(&response["data"], 10)?, &company)
        },
        "TC_1264" | "TC_1266" | "TC_3076" => verify_version(case, &admin),
        "TC_1265" | "TC_3078" => {
            let response = admin.case(case, &[], &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            message_contains(&response, if case.id == "TC_1265" { "第一页" } else { "100" })
        },
        "TC_1268" | "TC_3079" => verify_selected(case, &admin),
        "TC_1269" => error(&admin.case(case, &[], &[])?, "QUERY_INVALID", None),
        "TC_3075" => {
            create_company(&admin, CODE, "active")?;
            let response = admin.case(case, &[("missing_company_keyword", "IT-NO-MATCHING-COMPANY")], &[])?;
            directory_metadata(&response["data"])?;
            empty(&response["data"])
        },
        "TC_3077" | "TC_3080" | "TC_3081" => {
            let company = create_company(&admin, CODE, "active")?;
            let response =
                admin.case(case, &[("company_keyword", CODE), ("company_id", text(&company, "id")?)], &[])?;
            if case.id == "TC_3077" {
                error(&response, "INVALID_REQUEST", None)?;
                message_contains(&response, "第一页")
            } else {
                error(&response, "QUERY_INVALID", None)
            }
        },
        _ => Err(format!("unmapped settlement directory scenario {}", case.id).into()),
    }
}

fn create_company(admin: &Admin<'_>, code: &str, status: &str) -> Result<Value> {
    admin.send(
        "POST",
        COMPANIES,
        &json!({"party_no": code, "legal_name": format!("{code} 测试公司"), "status": status}),
    )
}

fn directory_metadata(data: &Value) -> Result<()> {
    text(data, "scope_version")?;
    text(data, "as_of")?;
    Ok(())
}

fn check_item(item: &Value, company: &Value) -> Result<()> {
    if *item
        != json!({"id": company["id"], "code": company["party_no"], "name": company["legal_name"], "status": company["status"]})
    {
        return Err(format!("directory item differs from the company's lightweight view: {item}").into());
    }
    Ok(())
}

fn verify_version(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let company = create_company(admin, CODE, "active")?;
    create_company(admin, "IT-SETTLEMENT-TWO", "active")?;
    let first_path = if case.id == "TC_3076" {
        format!("{DIRECTORY}?q={CODE}&page=1&page_size=10")
    } else {
        format!("{DIRECTORY}?page=1&page_size=1")
    };
    let first = admin.get(&first_path)?;
    directory_metadata(&first)?;
    let scope = text(&first, "scope_version")?;
    if case.id == "TC_1266" {
        let path = format!("{COMPANIES}/{}", text(&company, "id")?);
        admin.send("PUT", &path, &json!({
            "party_no": company["party_no"], "legal_name": "更新目录版本的公司", "status": "active", "version": company["version"],
        }))?;
    }
    let response = admin.case(
        case,
        &[
            ("settlement_scope_version", scope),
            ("stale_settlement_scope_version", scope),
            ("different_company_keyword", "IT-SETTLEMENT-TWO"),
        ],
        &[],
    )?;
    if case.id == "TC_1264" {
        let first_items = page(&first, 1, 1)?;
        let data = &response["data"];
        let second_items = page(data, 2, 1)?;
        let full = admin.get(&format!("{DIRECTORY}?page=1&page_size=10"))?;
        let all = page(&full, 1, 10)?;
        if all.get(..1) != Some(first_items) || all.get(1..2) != Some(second_items) {
            return Err("settlement directory pages differ from the complete list order".into());
        }
        expect_field(data, "scope_version", &first["scope_version"])?;
        expect_field(data, "total", &first["total"])
    } else {
        error(&response, "DATA_SCOPE_CHANGED", None)?;
        message_contains(&response, "第一页")
    }
}

fn verify_selected(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let company = create_company(admin, CODE, "active")?;
    let second = create_company(admin, "IT-SETTLEMENT-TWO", "disabled")?;
    let second_id = text(&second, "id")?;
    let ordinary = if case.id == "TC_3079" {
        admin.request("DELETE", &format!("/admin/parties/{second_id}"), None, 200)?;
        super::parties::create_party(admin, "IT-ORDINARY-PARTY")?
    } else {
        Value::Null
    };
    let vars = [
        ("company_id", text(&company, "id")?),
        ("disabled_company_id", second_id),
        ("missing_company_id", ABSENT_FIXTURE_ID),
        ("ordinary_party_id", ordinary["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID)),
        ("deleted_company_id", second_id),
    ];
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    directory_metadata(data)?;
    if case.id == "TC_3079" {
        return check_item(one(data, 100)?, &company);
    }
    expect_field(data, "total", &json!(2))?;
    let items = page(data, 1, 100)?;
    for company in [&company, &second] {
        let item =
            items.iter().find(|item| item["id"] == company["id"]).ok_or("selected company was omitted")?;
        check_item(item, company)?;
    }
    Ok(())
}
