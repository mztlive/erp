use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, RegisteredCase, expect_field};

use super::{
    account_id, array, assign_home_department, data, doc_request, expected_error, field_error, nonempty,
    provision_account, scenario,
};

const RULES: &str = "/admin/procurement-responsibility-rules";
const BUYER: &[&str] = &["purchase_order:create"];
const INQUIRY_OWNER: &[&str] =
    &["procurement_inquiry:detail", "procurement_inquiry:save_feedback", "procurement_inquiry:publish"];

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, contract)| scenario("procurement_responsibility", id, contract, procurement_rule))
        .collect()
}

fn procurement_rule(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    match case.id.as_str() {
        "TC_779" | "TC_780" | "TC_792" => {
            let response = doc_request(session, case, &admin, &[])?;
            return match case.id.as_str() {
                "TC_779" => {
                    expected_error(&response, "INVALID_REQUEST")?;
                    field_error(&response, "page")
                },
                "TC_780" => expected_error(&response, "QUERY_INVALID"),
                _ => {
                    expected_error(&response, "INVALID_REQUEST")?;
                    field_error(&response, "lines")
                },
            };
        },
        "TC_2628" => {
            provision_account(
                session,
                &admin,
                "procurement-manage-only",
                &["procurement_responsibility:manage"],
            )?;
            let actor = session.login("procurement-manage-only", session.admin_password())?;
            let response = doc_request(session, case, &actor, &[])?;
            expected_error(&response, "PERMISSION_DENIED")?;
            expect_field(&response, "requiredPermission", &json!("procurement_responsibility:list"))?;
            return expect_field(&response, "data", &Value::Null);
        },
        _ => {},
    }

    let fixtures = Fixtures::new(session, &admin, case)?;
    if case.url.starts_with("/admin/procurement-responsibility/resolve") {
        return resolve_case(case, session, &admin, &fixtures);
    }
    let mut before = Vec::new();
    let mut target = Value::Null;
    if matches!(
        case.id.as_str(),
        "TC_778" | "TC_782" | "TC_787" | "TC_788" | "TC_2631" | "TC_2638" | "TC_2639"
    ) {
        target = create_rule(session, &admin, &fixtures.sku_rule("active"))?;
        if case.id == "TC_788" {
            let mut update = fixtures.sku_rule("active");
            update["version"] = json!(1);
            update["owner_user_ids"] = json!([fixtures.buyer_two, fixtures.buyer_one]);
            let id = nonempty(&target, "id")?;
            target = data(session, &admin, "PUT", &format!("{RULES}/{id}"), Some(&update))?;
            expect_field(&target, "version", &json!(2))?;
        }
        before.push(target.clone());
        if case.id == "TC_2638" {
            target = create_rule(session, &admin, &fixtures.sku_rule("disabled"))?;
            before.push(target.clone());
        }
    }

    let mut vars = fixtures.vars();
    vars.push(("responsibility_rule_id", target["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID)));
    let actor = if case.id == "TC_2629" {
        provision_account(session, &admin, "procurement-list-only", &["procurement_responsibility:list"])?;
        session.login("procurement-list-only", session.admin_password())?
    } else {
        admin.clone()
    };
    let response = doc_request(session, case, &actor, &vars)?;
    let rule = &response["data"];
    match case.id.as_str() {
        "TC_778" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(rule, "items", &json!([target]))?;
            expect_field(rule, "total", &json!(1))?;
            expect_field(rule, "page", &json!(1))?;
            expect_field(rule, "page_size", &json!(10))?;
            return verify_sku_rule(&target, &fixtures, "active", 1);
        },
        "TC_781" | "TC_2631" => {
            expect_field(&response, "success", &json!(true))?;
            let status = if case.id == "TC_781" { "active" } else { "disabled" };
            verify_sku_rule(rule, &fixtures, status, 1)?;
            if !target.is_null() && rule["id"] == target["id"] {
                return Err("a new disabled rule replaced the existing active rule".into());
            }
            before.push(rule.clone());
        },
        "TC_782" | "TC_788" | "TC_2638" => expected_error(&response, "CONFLICT")?,
        "TC_783" | "TC_2634" | "TC_2635" => {
            expected_error(&response, "INVALID_REQUEST")?;
            if case.id == "TC_783" {
                field_error(&response, "owner_user_ids")?;
            }
            if case.id == "TC_2634" {
                let message = nonempty(&response, "errorMessage")?;
                if !message.contains("不存在") && !message.contains("删除") {
                    return Err(format!("error does not describe the missing category: {message}").into());
                }
            }
        },
        "TC_784" | "TC_2632" => {
            expected_error(&response, "REQUEST_FIELD_INVALID")?;
            if case.id == "TC_784" {
                field_error(&response, "strategy")?;
            }
        },
        "TC_785" | "TC_786" | "TC_2633" | "TC_2637" => {
            expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
            let message = nonempty(&response, "errorMessage")?;
            let phrase = match case.id.as_str() {
                "TC_785" => "选择器",
                "TC_786" => "采购",
                "TC_2633" => "重复",
                _ => "主属组织",
            };
            if !message.contains(phrase) {
                return Err(format!("error does not describe {phrase}: {message}").into());
            }
        },
        "TC_787" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(rule, "id", &target["id"])?;
            verify_sku_rule(rule, &fixtures, "disabled", 2)?;
            before[0] = rule.clone();
        },
        "TC_789" => expected_error(&response, "NOT_FOUND")?,
        "TC_2629" => {
            expected_error(&response, "PERMISSION_DENIED")?;
            expect_field(&response, "requiredPermission", &json!("procurement_responsibility:manage"))?;
            expect_audit(session, &admin, "create", None)?;
        },
        "TC_2630" | "TC_2639" => {
            expect_field(&response, "success", &json!(true))?;
            let id = nonempty(rule, "id")?;
            expect_field(rule, "rule_type", &json!("CATEGORY"))?;
            expect_field(rule, "sku_id", &Value::Null)?;
            expect_field(rule, "category_id", &json!(fixtures.category))?;
            expect_field(rule, "category_name", &json!("采购责任商品分类"))?;
            expect_field(rule, "priority", &json!(2))?;
            expect_field(rule, "owner_names", &json!(["procurement-buyer-1"]))?;
            expect_field(rule, "owner_user_ids", &json!([fixtures.buyer_one]))?;
            if case.id == "TC_2639" {
                expect_field(rule, "id", &target["id"])?;
                expect_audit(session, &admin, "update", Some(&id))?;
                before[0] = rule.clone();
            } else {
                expect_audit(session, &admin, "create", Some(&id))?;
                before.push(rule.clone());
            }
        },
        "TC_2636" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(rule, "rule_type", &json!("INQUIRY"))?;
            expect_field(rule, "priority", &json!(0))?;
            expect_field(rule, "sku_id", &Value::Null)?;
            expect_field(rule, "category_id", &Value::Null)?;
            expect_field(rule, "product_kind", &Value::Null)?;
            expect_field(rule, "owner_user_ids", &json!([fixtures.inquiry_owner]))?;
            before.push(rule.clone());
        },
        _ => return Err(format!("unrecognized procurement responsibility test {}", case.id).into()),
    }

    let stored = data(session, &admin, "GET", RULES, None)?;
    let stored = array(&stored["items"], "stored procurement rules")?;
    if stored.len() != before.len() || !before.iter().all(|rule| stored.contains(rule)) {
        return Err(format!("expected stored procurement rules {before:?}, got {stored:?}").into());
    }
    Ok(())
}

fn resolve_case(case: &Case, session: &TestSession, admin: &str, fixtures: &Fixtures) -> Result<()> {
    let mut expected = Value::Null;
    match case.id.as_str() {
        "TC_790" | "TC_791" | "TC_2640" | "TC_2645" | "TC_2646" => {
            expected = create_rule(session, admin, &fixtures.sku_rule("active"))?;
        },
        "TC_2641" => {
            create_rule(session, admin, &fixtures.sku_rule("disabled"))?;
            create_rule(session, admin, &fixtures.category_rule(&fixtures.ancestor_category))?;
            expected = create_rule(session, admin, &fixtures.category_rule(&fixtures.parent_category))?;
        },
        "TC_2642" => {
            create_rule(session, admin, &fixtures.default_rule())?;
            let mut rule = fixtures.default_rule();
            rule["rule_type"] = json!("PRODUCT_KIND");
            rule["product_kind"] = json!("PHYSICAL");
            expected = create_rule(session, admin, &rule)?;
        },
        "TC_2643" => expected = create_rule(session, admin, &fixtures.default_rule())?,
        _ => {},
    }
    if case.id == "TC_2640" {
        create_rule(session, admin, &fixtures.category_rule(&fixtures.category))?;
        create_rule(session, admin, &fixtures.default_rule())?;
        let mut product_kind = fixtures.default_rule();
        product_kind["rule_type"] = json!("PRODUCT_KIND");
        product_kind["product_kind"] = json!("PHYSICAL");
        create_rule(session, admin, &product_kind)?;
    }
    if case.id == "TC_2645" {
        let mut second_rule = fixtures.sku_rule("active");
        second_rule["sku_id"] = json!(fixtures.other_sku);
        create_rule(session, admin, &second_rule)?;
        let inquiry = json!({
            "rule_type":"INQUIRY", "owner_user_ids":[fixtures.inquiry_owner],
            "strategy":"ROUND_ROBIN", "status":"active",
        });
        expected = create_rule(session, admin, &inquiry)?;
    }

    let response = doc_request(session, case, admin, &fixtures.vars())?;
    if matches!(case.id.as_str(), "TC_2647" | "TC_2648") {
        expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
        expect_field(&response, "data", &Value::Null)?;
        if case.id == "TC_2648" && !nonempty(&response, "errorMessage")?.contains("行键不能为空") {
            return Err(format!("response did not report a blank line key: {response}").into());
        }
        return Ok(());
    }
    expect_field(&response, "success", &json!(true))?;
    let lines = array(&response["data"]["lines"], "resolution lines")?;
    let count = if matches!(case.id.as_str(), "TC_791" | "TC_2645") { 2 } else { 1 };
    if lines.len() != count {
        return Err(format!("expected {count} resolution lines, got {lines:?}").into());
    }
    for (index, line) in lines.iter().enumerate() {
        expect_field(line, "line_key", &json!(format!("row-{}", index + 1)))?;
        if (case.id == "TC_791" && index == 1) || case.id == "TC_2644" {
            expect_field(line, "resolved", &json!(false))?;
            expect_field(line, "owner_user_id", &Value::Null)?;
            nonempty(line, "error")?;
        } else {
            expect_field(line, "resolved", &json!(true))?;
            expect_field(line, "rule_id", &expected["id"])?;
            expect_field(line, "rule_type", &expected["rule_type"])?;
            expect_field(line, "owner_user_id", &expected["owner_user_ids"][0])?;
            expect_field(line, "error", &Value::Null)?;
        }
    }
    if case.id == "TC_2646" {
        let replay = doc_request(session, case, admin, &fixtures.vars())?;
        expect_field(&replay, "data", &response["data"])?;
    }
    Ok(())
}

fn create_rule(session: &TestSession, admin: &str, rule: &Value) -> Result<Value> {
    data(session, admin, "POST", RULES, Some(rule))
}

fn verify_sku_rule(rule: &Value, fixtures: &Fixtures, status: &str, version: u64) -> Result<()> {
    nonempty(rule, "id")?;
    expect_field(rule, "sku_id", &json!(fixtures.sku))?;
    expect_field(rule, "owner_user_ids", &json!([fixtures.buyer_one, fixtures.buyer_two]))?;
    expect_field(rule, "strategy", &json!("ROUND_ROBIN"))?;
    expect_field(rule, "status", &json!(status))?;
    expect_field(rule, "version", &json!(version))
}

fn expect_audit(session: &TestSession, admin: &str, action: &str, id: Option<&str>) -> Result<()> {
    let events = data(
        session,
        admin,
        "GET",
        &format!("/admin/audit-logs?action=procurement_responsibility_rule.{action}&success=true"),
        None,
    )?;
    let events = array(&events["items"], "procurement responsibility audit records")?;
    let found = id.map_or(events.is_empty(), |id| events.iter().any(|event| event["resource_id"] == id));
    if !found {
        return Err(format!("unexpected success audit entries for {action} on {id:?}: {events:?}").into());
    }
    Ok(())
}

struct Fixtures {
    sku: String,
    other_sku: String,
    category: String,
    parent_category: String,
    ancestor_category: String,
    buyer_one: String,
    buyer_two: String,
    disabled_buyer: String,
    unqualified_buyer: String,
    inquiry_owner: String,
}

impl Fixtures {
    fn new(session: &TestSession, admin: &str, case: &Case) -> Result<Self> {
        let buyer_one = provision_account(session, admin, "procurement-buyer-1", BUYER)?;
        let buyer_two = provision_account(session, admin, "procurement-buyer-2", BUYER)?;
        let mut fixtures = Self {
            sku: String::new(),
            other_sku: String::new(),
            category: String::new(),
            parent_category: String::new(),
            ancestor_category: String::new(),
            buyer_one,
            buyer_two,
            disabled_buyer: String::new(),
            unqualified_buyer: String::new(),
            inquiry_owner: String::new(),
        };
        if case.id == "TC_786" {
            fixtures.unqualified_buyer =
                provision_account(session, admin, "procurement-unqualified", &["work_item:manage"])?;
        }
        if case.id == "TC_2635" {
            fixtures.disabled_buyer = provision_account(session, admin, "procurement-disabled", BUYER)?;
            data(
                session,
                admin,
                "PUT",
                &format!("/admin/admins/{}", fixtures.disabled_buyer),
                Some(&json!({"status":"suspended"})),
            )?;
        }
        if matches!(case.id.as_str(), "TC_2636" | "TC_2637" | "TC_2645") {
            fixtures.inquiry_owner = provision_account(session, admin, "procurement-inquiry", INQUIRY_OWNER)?;
            if case.id != "TC_2637" {
                assign_home_department(session, admin, &fixtures.inquiry_owner)?;
            }
        }
        if case.id == "TC_2641" {
            fixtures.ancestor_category = create_category(session, admin, "采购责任祖分类", None)?;
            fixtures.parent_category =
                create_category(session, admin, "采购责任父分类", Some(&fixtures.ancestor_category))?;
        }
        if case.payload.contains("${catalog_category_id}")
            || case.id == "TC_2640"
            || case.payload.contains("${catalog_sku_id}")
            || case.url.contains("rule_type=SKU")
        {
            let parent = Some(fixtures.parent_category.as_str()).filter(|id| !id.is_empty());
            fixtures.category = create_category(session, admin, "采购责任商品分类", parent)?;
        }
        if case.payload.contains("${catalog_sku_id}") || matches!(case.id.as_str(), "TC_778" | "TC_2639") {
            if fixtures.category.is_empty() {
                fixtures.category = create_category(session, admin, "采购责任商品分类", None)?;
            }
            let admin_id = account_id(session, admin, "admin")?;
            assign_home_department(session, admin, &admin_id)?;
            let brand =
                data(session, admin, "POST", "/admin/product-brands", Some(&json!({"name":"采购责任品牌"})))?;
            let unit = data(
                session,
                admin,
                "POST",
                "/admin/unit-of-measures",
                Some(&json!({
                    "unit_code":"PRUNIT", "name":"采购责任单位", "symbol":"件", "quantity_scale":0,
                })),
            )?;
            let brand = nonempty(&brand, "id")?;
            let unit = nonempty(&unit, "id")?;
            fixtures.sku = create_sku(session, admin, &fixtures.category, &brand, &unit, "采购责任测试商品")?;
            if case.payload.contains("${other_catalog_sku_id}") {
                fixtures.other_sku =
                    create_sku(session, admin, &fixtures.category, &brand, &unit, "采购责任另一测试商品")?;
            }
        }
        Ok(fixtures)
    }

    fn vars(&self) -> Vec<(&str, &str)> {
        vec![
            ("catalog_sku_id", &self.sku),
            ("catalog_category_id", &self.category),
            ("buyer_user_id", &self.buyer_one),
            ("other_buyer_user_id", &self.buyer_two),
            ("unqualified_buyer_user_id", &self.unqualified_buyer),
            ("missing_responsibility_rule_id", ABSENT_FIXTURE_ID),
            ("missing_catalog_sku_id", ABSENT_FIXTURE_ID),
            ("missing_category_id", ABSENT_FIXTURE_ID),
            ("disabled_buyer_user_id", &self.disabled_buyer),
            ("inquiry_owner_id", &self.inquiry_owner),
            ("other_catalog_sku_id", &self.other_sku),
        ]
    }

    fn sku_rule(&self, status: &str) -> Value {
        json!({"rule_type":"SKU","sku_id":self.sku,"owner_user_ids":[self.buyer_one,self.buyer_two],"strategy":"ROUND_ROBIN","status":status})
    }

    fn category_rule(&self, category: &str) -> Value {
        json!({"rule_type":"CATEGORY","category_id":category,"owner_user_ids":[self.buyer_one],"strategy":"ROUND_ROBIN","status":"active"})
    }

    fn default_rule(&self) -> Value {
        json!({"rule_type":"DEFAULT_DISPATCHER","owner_user_ids":[self.buyer_one],"strategy":"ROUND_ROBIN","status":"active"})
    }
}

fn create_category(session: &TestSession, admin: &str, name: &str, parent: Option<&str>) -> Result<String> {
    let category = data(
        session,
        admin,
        "POST",
        "/admin/product-categories",
        Some(&json!({
            "name":name,"product_kind":"PHYSICAL","parent_category_id":parent,
        })),
    )?;
    nonempty(&category, "id")
}

fn create_sku(
    session: &TestSession,
    admin: &str,
    category: &str,
    brand: &str,
    unit: &str,
    name: &str,
) -> Result<String> {
    let product = data(
        session,
        admin,
        "POST",
        "/admin/products",
        Some(&json!({
            "name":name, "product_kind":"PHYSICAL", "category_id":category, "brand_id":brand,
            "effective_from":"2024-01-01", "skus":[{"name":name, "base_unit_id":unit}],
        })),
    )?;
    let product = nonempty(&product, "id")?;
    let skus = data(session, admin, "GET", &format!("/admin/skus?product_id={product}&page_size=10"), None)?;
    let skus = array(&skus["items"], "fixture SKU search")?;
    let [sku] = skus else {
        return Err(format!("expected one fixture SKU, got {skus:?}").into());
    };
    nonempty(sku, "id")
}

const CONTRACTS: &[(&str, &str)] = &[
    (
        "TC_778",
        "success=true，data 包含 items、total、page、page_size，规则均匹配筛选条件，匹配条目带 sku_id、owner_user_ids、strategy 和 version",
    ),
    ("TC_779", "success=false，code=INVALID_REQUEST，fieldErrors 包含 page"),
    ("TC_780", "success=false，code=QUERY_INVALID"),
    (
        "TC_781",
        "success=true，SKU 存在且无同选择器启用规则，两位负责人启用并具有采购单创建权限，data 含新规则 id、SKU、负责人顺序、strategy=ROUND_ROBIN、version=1",
    ),
    ("TC_782", "success=false，code=CONFLICT，存在相同 SKU 的启用规则，拒绝重复写入"),
    ("TC_783", "success=false，code=INVALID_REQUEST，fieldErrors 包含 owner_user_ids"),
    ("TC_784", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 strategy"),
    ("TC_785", "success=false，code=BUSINESS_RULE_BLOCKED，提示 SKU 选择器不符合规则类型"),
    (
        "TC_786",
        "success=false，code=BUSINESS_RULE_BLOCKED，该成员为可登录后台账号但无采购单创建权限，规则未写入",
    ),
    (
        "TC_787",
        "success=true，先准备该 SKU 的启用规则且 version=1，data.id 保持一致，status=disabled，version 递增",
    ),
    (
        "TC_788",
        "success=false，code=CONFLICT，将启用规则夹具的当前版本设为 2，所有引用与负责人有效，回查目标规则没有被请求覆盖",
    ),
    ("TC_789", "success=false，code=NOT_FOUND，选择器和负责人存在且有效，提示规则不存在"),
    (
        "TC_790",
        "success=true，准备匹配 SKU 的启用规则及合格负责人，data.lines[0] 含 line_key=row-1、resolved=true、owner_user_id、rule_id、rule_type=SKU，error=null",
    ),
    (
        "TC_791",
        "success=true，返回与输入同序两行，有匹配规则的首行 resolved=true，第二行 resolved=false、owner_user_id=null 且 error 非空",
    ),
    ("TC_792", "success=false，code=INVALID_REQUEST，fieldErrors 包含 lines"),
    (
        "TC_2628",
        "success=false，code=PERMISSION_DENIED，使用缺少 procurement_responsibility:list 的有效后台账号，requiredPermission=procurement_responsibility:list，操作者只持有该规则的 manage 权限，无列表数据",
    ),
    (
        "TC_2629",
        "success=false，code=PERMISSION_DENIED，使用缺少 procurement_responsibility:manage 的有效后台账号，requiredPermission=procurement_responsibility:manage，使用持有该规则 list 权限的后台账号，无新规则及成功审计",
    ),
    (
        "TC_2630",
        "success=true，分类存在且负责人启用并可创建采购单，该分类暂无启用规则，data.category_id、category_name 正确，priority=2，owner_names 顺序对应 owner_user_ids，审计有创建成功记录",
    ),
    (
        "TC_2631",
        "success=true，已有相同 SKU 的启用规则，返回不同规则 ID，status=disabled，启用规则仍是原记录",
    ),
    ("TC_2632", "success=false，code=REQUEST_FIELD_INVALID，DTO 拒绝未知旧字段，未创建规则"),
    ("TC_2633", "success=false，code=BUSINESS_RULE_BLOCKED，规范化后出现同一个负责人，整批拒绝且不创建规则"),
    ("TC_2634", "success=false，code=INVALID_REQUEST，提示关联目录不存在或已删除，未创建规则"),
    ("TC_2635", "success=false，code=INVALID_REQUEST，前一成员有建单资格，后一账号已停用，整个池不写入"),
    (
        "TC_2636",
        "success=true，预置成员满足询价工作项执行资格并有启用的主属组织，data.rule_type=INQUIRY、priority=0，选择器全为空，返回负责人池",
    ),
    (
        "TC_2637",
        "success=false，code=BUSINESS_RULE_BLOCKED，预置有询价任务执行资格的启用账号且无主属组织，提示负责人缺少有效主属组织，规则未创建",
    ),
    (
        "TC_2638",
        "success=false，code=CONFLICT，预置同 SKU 的一条启用规则及目标停用规则，目标版本1，启用请求被拒，目标状态和版本保持原值",
    ),
    (
        "TC_2639",
        "success=true，目标为版本1的 SKU 规则，新分类及负责人有效且暂无同选择器启用规则，data.id 不变，rule_type=CATEGORY、sku_id=null、category_id 对应新分类，成功审计有更新事件",
    ),
    ("TC_2640", "success=true，预置同 SKU 同时命中所有层级，对该行只返回启用的 SKU 规则及其负责人"),
    (
        "TC_2641",
        "success=true，预置停用的同 SKU 规则，当前分类无启用规则，直属父分类和更远祖分类均有启用规则，返回直属父分类的 CATEGORY 规则",
    ),
    (
        "TC_2642",
        "success=true，预置商品类型规则和默认调度规则，没有有效 SKU 或分类规则，返回 PRODUCT_KIND 规则",
    ),
    ("TC_2643", "success=true，预置只有 DEFAULT_DISPATCHER 启用且负责人合格，结果命中默认调度规则"),
    (
        "TC_2644",
        "success=true，SKU 和分类链有效，所有匹配规则均停用或缺失，data.lines[0].resolved=false、rule_id=null、error 非空，外层请求仍成功",
    ),
    (
        "TC_2645",
        "success=true，两 SKU 有效且各有普通采购规则，预置合格的单人 INQUIRY 池，两行均返回该规则和相同询价负责人，保持输入顺序",
    ),
    (
        "TC_2646",
        "success=true，预置同一启用双人规则且无并发派单，首次预览后再次发送相同请求，两次 owner_user_id、rule_id 相同",
    ),
    ("TC_2647", "success=false，code=BUSINESS_RULE_BLOCKED，行键裁剪后重复，响应没有部分解析结果"),
    (
        "TC_2648",
        "success=false，code=BUSINESS_RULE_BLOCKED，行键虽满足原始长度限制但裁剪为空，提示采购责任解析行键不能为空",
    ),
];
