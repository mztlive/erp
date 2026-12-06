use serde_json::{Value, json};

use super::{Admin, changed, empty, error, message_contains, number, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

const CATEGORIES: &str = "/admin/product-categories";
const BRANDS: &str = "/admin/product-brands";
const UNITS: &str = "/admin/unit-of-measures";
const UNIT: &str = "IT-UNIT";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    match case.id.as_str() {
        "TC_217" | "TC_229" | "TC_244" => {
            let response = admin.case(case, &[], &[])?;
            error(&response, "QUERY_INVALID", None)?;
            message_contains(&response, "查询")
        },
        "TC_219" | "TC_232" | "TC_234" | "TC_246" => {
            let field = match case.id.as_str() {
                "TC_234" => "request_id",
                "TC_246" => "unit_code",
                _ => "name",
            };
            error(&admin.case(case, &[], &[])?, "REQUEST_FIELD_INVALID", Some(field))
        },
        "TC_222" | "TC_225" | "TC_239" | "TC_248" => {
            let vars = [
                ("product_category_id", ABSENT_FIXTURE_ID),
                ("target_product_category_id", ABSENT_FIXTURE_ID),
                ("product_brand_id", ABSENT_FIXTURE_ID),
                ("unit_of_measure_id", ABSENT_FIXTURE_ID),
            ];
            error(&admin.case(case, &vars, &[])?, "REQUEST_FIELD_INVALID", Some("version"))
        },
        _ if case.url.starts_with(CATEGORIES) => verify_categories(case, &admin),
        _ => verify_catalog_records(case, &admin),
    }
}

fn category(admin: &Admin<'_>, code: &str, parent: Option<&str>) -> Result<Value> {
    admin.send("POST", CATEGORIES, &json!({
        "category_code": code, "name": format!("测试分类 {code}"), "product_kind": "PHYSICAL", "parent_category_id": parent,
    }))
}

fn category_list(admin: &Admin<'_>, data: &Value) -> Result<Value> {
    let code = text(data, "category_code")?;
    admin.get(&format!("{CATEGORIES}?category_code={code}&status=active"))
}

fn verify_categories(case: &Case, admin: &Admin<'_>) -> Result<()> {
    match case.id.as_str() {
        "TC_216" => {
            let item = category(admin, "IT-LIST-CATEGORY", None)?;
            let response = admin.case(case, &[], &[])?;
            let data = &response["data"];
            if !page(data, 1, 10)?.iter().any(|entry| entry["id"] == item["id"]) {
                return Err("category page omitted its fixture category".into());
            }
            expect_field(
                data,
                "total",
                &json!(admin.get(CATEGORIES)?["items"].as_array().ok_or("invalid category list")?.len()),
            )
        },
        "TC_218" => {
            let response = admin.case(case, &[], &[])?;
            let data = &response["data"];
            expect_field(data, "name", &json!("集成测试资料"))?;
            expect_field(data, "product_kind", &json!("PHYSICAL"))?;
            expect_field(data, "version", &json!(1))?;
            expect_field(one(&category_list(admin, data)?, 20)?, "id", &data["id"])
        },
        "TC_220" | "TC_221" | "TC_223" | "TC_224" | "TC_226" | "TC_227" => {
            verify_category_change(case, admin)
        },
        _ => Err(format!("unmapped category scenario {}", case.id).into()),
    }
}

fn verify_category_change(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let original = category(admin, "IT-CATEGORY", None)?;
    let id = text(&original, "id")?;
    let target = if case.id == "TC_223" { category(admin, "IT-TARGET", None)? } else { Value::Null };
    let child = if case.id == "TC_227" { category(admin, "IT-CHILD", Some(id))? } else { Value::Null };
    let vars = [
        ("product_category_id", id),
        ("category_with_children_id", id),
        ("target_product_category_id", target["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID)),
    ];
    let response = admin.case(case, &vars, &[("record_version", number(&original, "version")?)])?;
    let saved = category_list(admin, &original)?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_220" => {
            expect_field(data, "name", &json!("集成测试分类修订"))?;
            changed(&original, data)?;
            expect_field(one(&saved, 20)?, "name", &data["name"])?;
            expect_field(one(&saved, 20)?, "version", &data["version"])
        },
        "TC_221" | "TC_224" => {
            error(&response, if case.id == "TC_221" { "CONFLICT" } else { "BUSINESS_RULE_BLOCKED" }, None)?;
            let saved = one(&saved, 20)?;
            for field in ["name", "parent_category_id", "version"] {
                expect_field(saved, field, &original[field])?;
            }
            Ok(())
        },
        "TC_223" => {
            expect_field(data, "parent_category_id", &target["id"])?;
            expect_field(one(&saved, 20)?, "parent_category_id", &target["id"])?;
            expect_field(one(&category_list(admin, &target)?, 20)?, "parent_category_id", &Value::Null)
        },
        "TC_226" => {
            expect_field(&response, "data", &Value::Null)?;
            empty(&saved)
        },
        "TC_227" => {
            error(&response, "BUSINESS_RULE_BLOCKED", None)?;
            expect_field(one(&saved, 20)?, "id", &original["id"])?;
            expect_field(one(&category_list(admin, &child)?, 20)?, "parent_category_id", &original["id"])
        },
        _ => unreachable!(),
    }
}

fn verify_catalog_records(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let unit = case.url.starts_with(UNITS);
    let (base, code_field) = if unit { (UNITS, "unit_code") } else { (BRANDS, "brand_code") };
    let fixture = if unit {
        json!({"unit_code": UNIT, "name": "Fixture unit", "symbol": "件", "quantity_scale": 0})
    } else {
        json!({"brand_code": "IT-BRAND", "name": "Fixture brand"})
    };
    let read = |data: &Value| admin.get(&format!("{base}?{code_field}={}", text(data, code_field)?));
    match case.id.as_str() {
        "TC_228" | "TC_243" => {
            let created = admin.send("POST", base, &fixture)?;
            let response = admin.case(case, &[], &[])?;
            let data = &response["data"];
            if !page(data, 1, 10)?.iter().any(|item| item["id"] == created["id"]) {
                return Err("catalog page omitted its seeded record".into());
            }
            expect_field(data, "total", &admin.get(base)?["total"])
        },
        "TC_230" | "TC_245" => {
            let response = admin.case(case, &[("unit_code", UNIT)], &[])?;
            let data = &response["data"];
            text(data, "id")?;
            expect_field(data, "name", &json!("集成测试资料"))?;
            expect_field(data, "status", &json!("active"))?;
            expect_field(data, "version", &json!(1))?;
            if unit {
                expect_field(data, "unit_code", &json!(UNIT))?;
                expect_field(data, "symbol", &json!("件"))?;
                expect_field(data, "quantity_scale", &json!(0))?;
            }
            expect_field(one(&read(data)?, 20)?, "id", &data["id"])
        },
        "TC_231" | "TC_238" | "TC_242" | "TC_247" | "TC_249" => {
            let existing = admin.send("POST", base, &fixture)?;
            let id = text(&existing, "id")?;
            let vars =
                [("existing_brand_code", "IT-BRAND"), ("product_brand_id", id), ("unit_of_measure_id", id)];
            let response = admin.case(case, &vars, &[("record_version", number(&existing, "version")?)])?;
            let saved = read(&existing)?;
            let data = &response["data"];
            match case.id.as_str() {
                "TC_231" => {
                    error(&response, "CONFLICT", None)?;
                    let item = one(&saved, 20)?;
                    expect_field(item, "name", &existing["name"])?;
                    expect_field(item, "version", &existing["version"])
                },
                "TC_238" | "TC_247" => {
                    let name =
                        if unit { "集成测试计量单位修订" } else { "集成测试品牌修订" };
                    expect_field(data, "id", &existing["id"])?;
                    expect_field(data, "name", &json!(name))?;
                    expect_field(data, "status", &existing["status"])?;
                    changed(&existing, data)?;
                    let item = one(&saved, 20)?;
                    expect_field(item, "name", &data["name"])?;
                    expect_field(item, "version", &data["version"])
                },
                "TC_242" | "TC_249" => {
                    expect_field(&response, "data", &Value::Null)?;
                    empty(&saved)
                },
                _ => unreachable!(),
            }
        },
        _ => Err(format!("unmapped catalog scenario {}", case.id).into()),
    }
}
