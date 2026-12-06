use std::time::Duration;

use serde_json::{Value, json};

use super::{Admin, changed, empty, error, message_contains, number, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

pub(super) const CATEGORY: &str = "/admin/product-categories";
pub(super) const BRAND: &str = "/admin/product-brands";
pub(super) const UNIT: &str = "/admin/unit-of-measures";
pub(super) const ATTRIBUTE: &str = "/admin/sku-attributes";
const VALUES: &str = "/admin/sku-attribute-values";
const SEEDED_CODE: &str = "IT-DICTIONARY";
const SECOND_CODE: &str = "IT-SECOND-DICTIONARY";
const MISSING: &str = "IT-MISSING-DICTIONARY";

#[derive(Clone, Copy)]
enum Kind {
    Category,
    Brand,
    Unit,
    Attribute,
    Value,
}

impl Kind {
    fn from_path(path: &str) -> Self {
        let resource = path.trim_start_matches("/admin/").split(['/', '?']).next();
        match resource {
            Some("product-categories") => Self::Category,
            Some("product-brands") => Self::Brand,
            Some("unit-of-measures") => Self::Unit,
            Some("sku-attributes") => Self::Attribute,
            Some("sku-attribute-values") => Self::Value,
            _ => unreachable!("unexpected dictionary route {path}"),
        }
    }

    fn path(self) -> &'static str {
        match self {
            Self::Category => CATEGORY,
            Self::Brand => BRAND,
            Self::Unit => UNIT,
            Self::Attribute => ATTRIBUTE,
            Self::Value => VALUES,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Category => "category_code",
            Self::Brand => "brand_code",
            Self::Unit => "unit_code",
            Self::Attribute => "attribute_code",
            Self::Value => "value_code",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Value => "display_value",
            _ => "name",
        }
    }

    fn id_label(self) -> &'static str {
        match self {
            Self::Category => "product_category_id",
            Self::Brand => "product_brand_id",
            Self::Unit => "unit_of_measure_id",
            Self::Attribute => "sku_attribute_id",
            Self::Value => "sku_attribute_value_id",
        }
    }

    fn extra(self, parent: Option<&str>) -> Value {
        match self {
            Self::Category => json!({"product_kind": "PHYSICAL", "parent_category_id": parent}),
            Self::Unit => json!({"symbol": "件", "quantity_scale": 0}),
            Self::Attribute => json!({"value_type": "enum"}),
            Self::Value => json!({"attribute_id": parent, "sort_order": 1}),
            Self::Brand => json!({}),
        }
    }

    fn create(self, admin: &Admin<'_>, code: &str, status: &str, parent: Option<&str>) -> Result<Value> {
        let mut payload = self.extra(parent);
        payload[self.code()] = json!(code);
        payload[self.name()] = json!(format!("字典测试 {code}"));
        payload["status"] = json!(status);
        admin.send("POST", self.path(), &payload)
    }

    fn list_for(self, admin: &Admin<'_>, code: &str) -> Result<Value> {
        admin.get(&format!("{}?{}={code}", self.path(), self.code()))
    }
}

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    let number_id = case.id.trim_start_matches("TC_").parse::<u16>()?;
    let kind = Kind::from_path(&case.url);
    if (1901..=1904).contains(&number_id) {
        return category_tree(case, &admin, number_id);
    }
    match number_id {
        250 | 257 => verify_list(case, &admin, kind, number_id, 10),
        252 | 259 => verify_creation(case, &admin, kind),
        254..=256 | 261..=263 => verify_mutation(case, &admin, kind),
        260 => {
            error(
                &admin.case(case, &[("value_code", SEEDED_CODE)], &[])?,
                "REQUEST_FIELD_INVALID",
                Some("attribute_id"),
            )?;
            empty(&kind.list_for(&admin, SEEDED_CODE)?)
        },
        1857 | 1863 | 1872 | 1881 | 1890 => {
            let parent = seed_parent(&admin, kind)?;
            kind.create(&admin, SEEDED_CODE, "active", parent["id"].as_str())?;
            let response = admin.case(case, &[("unmatched_dictionary_code", MISSING)], &[])?;
            page(&response["data"], 1, 10)?;
            empty(&response["data"])
        },
        1858 | 1864 | 1873 | 1882 | 1891 => verify_list(case, &admin, kind, number_id, 20),
        1859 | 1865 | 1874 | 1883 | 1892 => verify_list(case, &admin, kind, number_id, 100),
        1860 | 1861 | 1866 | 1867 | 1875 | 1876 | 1884 | 1885 | 1893 | 1894 => {
            let response = admin.case(case, &[], &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            message_contains(&response, if case.url.contains("sort_dir") { "排序方向" } else { "排序" })
        },
        1862 | 1868 | 1877 | 1886 | 1895 => {
            let parent = seed_parent(&admin, kind)?;
            let disabled = kind.create(&admin, SEEDED_CODE, "disabled", parent["id"].as_str())?;
            kind.create(&admin, SECOND_CODE, "active", parent["id"].as_str())?;
            kind.create(&admin, "IT-OTHER-DISABLED", "disabled", parent["id"].as_str())?;
            let response = admin.case(case, &[("disabled_dictionary_code", SEEDED_CODE)], &[])?;
            let item = one(&response["data"], 10)?;
            expect_field(item, "id", &disabled["id"])?;
            expect_field(item, kind.code(), &json!(SEEDED_CODE))?;
            expect_field(item, "status", &json!("disabled"))
        },
        1869 | 1871 | 1878 | 1880 | 1887 | 1889 | 1896 | 1898 => verify_mutation(case, &admin, kind),
        1870 | 1879 | 1888 | 1897 => {
            let missing = format!("missing_{}", kind.id_label());
            let response = admin.case(case, &[(missing.as_str(), ABSENT_FIXTURE_ID)], &[])?;
            error(&response, "NOT_FOUND", None)?;
            expect_field(&response, "data", &Value::Null)
        },
        1899 | 1900 => {
            let initial = kind.create(&admin, SEEDED_CODE, "active", None)?;
            let response = admin.case(
                case,
                &[("existing_unit_code", SEEDED_CODE), ("existing_attribute_code", SEEDED_CODE)],
                &[],
            )?;
            error(&response, "CONFLICT", None)?;
            assert_record(one(&kind.list_for(&admin, SEEDED_CODE)?, 20)?, &initial, kind)
        },
        _ => Err(format!("unmapped dictionary test {}", case.id).into()),
    }
}

fn seed_parent(admin: &Admin<'_>, kind: Kind) -> Result<Value> {
    if matches!(kind, Kind::Value) {
        Kind::Attribute.create(admin, "IT-PARENT-ATTRIBUTE", "active", None)
    } else {
        Ok(Value::Null)
    }
}

fn verify_list(case: &Case, admin: &Admin<'_>, kind: Kind, number_id: u16, size: u64) -> Result<()> {
    let parent = seed_parent(admin, kind)?;
    let earlier = kind.create(admin, SEEDED_CODE, "active", parent["id"].as_str())?;
    let later = if size == 20 {
        // List order uses second-resolution creation timestamps.
        std::thread::sleep(Duration::from_secs(1));
        Some(kind.create(admin, SECOND_CODE, "active", parent["id"].as_str())?)
    } else {
        None
    };
    let response = admin.case(case, &[], &[])?;
    let data = &response["data"];
    let items = page(data, 1, size)?;
    let position = |row: &Value| items.iter().position(|item| item["id"] == row["id"]);
    let before =
        position(&earlier).ok_or_else(|| format!("case {number_id} omitted its seeded dictionary record"))?;
    if let Some(later) = &later {
        let after = position(later).ok_or("default dictionary page omitted its newest record")?;
        if after >= before {
            return Err("default dictionary ordering did not show the newer entry first".into());
        }
    }
    let default_total = admin.get(kind.path())?;
    expect_field(data, "total", &default_total["total"])
}

fn verify_creation(case: &Case, admin: &Admin<'_>, kind: Kind) -> Result<()> {
    let parent = seed_parent(admin, kind)?;
    let vars = [
        ("attribute_code", SEEDED_CODE),
        ("value_code", SEEDED_CODE),
        ("sku_attribute_id", parent["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID)),
    ];
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    expect_field(data, kind.code(), &json!(SEEDED_CODE))?;
    expect_field(data, "version", &json!(1))?;
    match kind {
        Kind::Attribute => {
            expect_field(data, "name", &json!("集成测试资料"))?;
            expect_field(data, "value_type", &json!("enum"))?;
        },
        Kind::Value => {
            expect_field(data, "attribute_id", &parent["id"])?;
            expect_field(data, "display_value", &json!("集成测试规格"))?;
        },
        _ => unreachable!(),
    }
    assert_record(one(&kind.list_for(admin, SEEDED_CODE)?, 20)?, data, kind)
}

fn verify_mutation(case: &Case, admin: &Admin<'_>, kind: Kind) -> Result<()> {
    let parent = seed_parent(admin, kind)?;
    let before = kind.create(admin, SEEDED_CODE, "active", parent["id"].as_str())?;
    let id = text(&before, "id")?;
    let version = number(&before, "version")?;
    let path = format!("{}/{id}", kind.path());
    let latest = if case.expected_status == 409 {
        let mut payload = json!({"version": version});
        payload[kind.name()] = json!("Updated before stale request");
        let latest = admin.send("PUT", &path, &payload)?;
        changed(&before, &latest)?;
        latest
    } else {
        before.clone()
    };
    let response = admin.case(
        case,
        &[(kind.id_label(), id)],
        &[("record_version", version), ("stale_version", version)],
    )?;
    let saved = kind.list_for(admin, SEEDED_CODE)?;
    if case.method == "DELETE" {
        expect_field(&response, "data", &Value::Null)?;
        return empty(&saved);
    }
    let saved = one(&saved, 20)?;
    if case.expected_status >= 400 {
        if case.expected_status == 409 {
            error(&response, "CONFLICT", None)?;
        } else {
            error(&response, "REQUEST_FIELD_INVALID", Some("version"))?;
        }
        return assert_record(saved, &latest, kind);
    }
    let data = &response["data"];
    changed(&before, data)?;
    let submitted: Value = serde_json::from_str(&case.payload)?;
    expect_field(data, kind.name(), &submitted[kind.name()])?;
    expect_field(data, "status", submitted.get("status").unwrap_or(&before["status"]))?;
    assert_record(saved, data, kind)
}

fn assert_record(result: &Value, expected: &Value, kind: Kind) -> Result<()> {
    for field in ["id", kind.code(), kind.name(), "status", "version"] {
        expect_field(result, field, &expected[field])?;
    }
    Ok(())
}

fn category_tree(case: &Case, admin: &Admin<'_>, id: u16) -> Result<()> {
    let kind = Kind::Category;
    let root = kind.create(admin, "IT-CATEGORY-ROOT", "active", None)?;
    let root_id = text(&root, "id")?;
    let root_children = format!("{CATEGORY}?parent_category_id={root_id}");
    let child = if id == 1901 {
        Value::Null
    } else {
        kind.create(admin, "IT-CATEGORY-CHILD", "active", Some(root_id))?
    };
    let child_id = child["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID);
    let grandchild = if id == 1904 {
        kind.create(admin, "IT-CATEGORY-GRANDCHILD", "active", Some(child_id))?
    } else {
        Value::Null
    };
    let target = if id == 1904 { root_id } else { child_id };
    let version = if id == 1904 { number(&root, "version")? } else { child["version"].as_u64().unwrap_or(1) };
    let vars = [
        ("parent_product_category_id", root_id),
        ("product_category_id", target),
        ("missing_product_category_id", ABSENT_FIXTURE_ID),
        ("descendant_product_category_id", grandchild["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID)),
    ];
    let response = admin.case(case, &vars, &[("record_version", version)])?;
    let children = admin.get(&root_children)?;
    match id {
        1901 => {
            expect_field(&response["data"], "parent_category_id", &root["id"])?;
            expect_field(one(&children, 20)?, "id", &response["data"]["id"])
        },
        1902 => {
            expect_field(&response["data"], "parent_category_id", &Value::Null)?;
            expect_field(
                one(&kind.list_for(admin, "IT-CATEGORY-CHILD")?, 20)?,
                "parent_category_id",
                &Value::Null,
            )?;
            empty(&children)
        },
        1903 | 1904 => {
            error(&response, if id == 1903 { "NOT_FOUND" } else { "BUSINESS_RULE_BLOCKED" }, None)?;
            assert_record(one(&children, 20)?, &child, kind)?;
            if id == 1904 {
                expect_field(
                    one(&kind.list_for(admin, "IT-CATEGORY-ROOT")?, 20)?,
                    "parent_category_id",
                    &Value::Null,
                )?;
                expect_field(
                    one(&kind.list_for(admin, "IT-CATEGORY-GRANDCHILD")?, 20)?,
                    "parent_category_id",
                    &child["id"],
                )?;
            }
            Ok(())
        },
        _ => unreachable!(),
    }
}
