use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, bind_template, expect_field};

const WAREHOUSE_CODE: &str = "IT-WAREHOUSE-01";
const OTHER_WAREHOUSE_CODE: &str = "IT-OTHER-02";
const DATE: &str = "2025-01-01";
const NEXT_DATE: &str = "2026-01-01";

pub fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, expected_contract)| RegisteredCase {
            module: "warehouse",
            id,
            expected_contract,
            handler: CaseHandler::Scenario(run),
        })
        .collect()
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let token = session.login_admin()?;
    let api = WarehouseApi { session, token: &token };
    match case.id.as_str() {
        "TC_1504" | "TC_1506" => {
            let body = api.exercise(case, &[])?;
            error(&body, "QUERY_INVALID")
        },
        "TC_3361" => {
            let body = api.exercise(case, &[])?;
            error(&body, "INVALID_REQUEST")?;
            let message = text(&body, "errorMessage")?;
            require(
                message.contains("第一页") || message.contains("首页"),
                "expected a first-page restart message",
            )
        },
        "TC_1508" | "TC_1509" | "TC_3363" => warehouse_create(case, &api),
        "TC_1512" | "TC_1514" => handler_options(case, &api),
        "TC_1516" | "TC_1517" | "TC_1518" | "TC_1519" | "TC_1520" | "TC_3365" | "TC_3366" => {
            policy(case, &api)
        },
        _ => warehouse_existing(case, &api),
    }
}

fn warehouse_create(case: &Case, api: &WarehouseApi<'_>) -> Result<()> {
    let handler = api.root_id()?;
    let inbound = if case.id == "TC_3363" {
        let no_permission = api.role("仓库无入库资格", &[])?;
        let account = "it-warehouse-unqualified";
        let id = api.account(account, &no_permission)?;
        api.session.login(account, api.session.admin_password())?;
        id
    } else {
        handler.clone()
    };
    let body = api.exercise(
        case,
        &[
            ("warehouse_code", WAREHOUSE_CODE),
            ("business_date", DATE),
            ("inbound_user_id", &inbound),
            ("unqualified_inbound_user_id", &inbound),
            ("outbound_user_id", &handler),
        ],
    )?;
    let found = api.warehouses()?;
    match case.id.as_str() {
        "TC_1508" => {
            let warehouse = &body["data"];
            expect_field(&body, "success", &json!(true))?;
            expect_field(warehouse, "warehouse_code", &json!(WAREHOUSE_CODE))?;
            expect_field(warehouse, "status", &json!("active"))?;
            expect_field(warehouse, "version", &json!(1))?;
            expect_field(warehouse, "inbound_handler_user_id", &json!(handler))?;
            expect_field(warehouse, "outbound_handler_user_id", &json!(handler))?;
            let id = text(warehouse, "id")?;
            let revisions = api.revisions(id)?;
            let [revision] = items(&revisions)?.as_slice() else {
                return Err("warehouse creation must persist an initial revision".into());
            };
            expect_field(revision, "warehouse_id", &json!(id))?;
            expect_field(revision, "revision_no", &json!(1))?;
            expect_field(revision, "name", &json!("集成测试仓库"))?;
            require(items(&found)?.iter().any(|row| row["id"] == id), "warehouse is missing from list")
        },
        "TC_1509" => {
            error(&body, "REQUEST_FIELD_INVALID")?;
            text(&body["fieldErrors"], "inbound_handler_user_id")?;
            expect_field(&found, "total", &json!(0))
        },
        "TC_3363" => {
            error(&body, "BUSINESS_RULE_BLOCKED")?;
            require(
                text(&body, "errorMessage")?.contains("入库"),
                "expected an inbound eligibility message",
            )?;
            expect_field(&found, "total", &json!(0))
        },
        _ => unreachable!(),
    }
}

fn warehouse_existing(case: &Case, api: &WarehouseApi<'_>) -> Result<()> {
    let handler = api.root_id()?;
    let warehouse = api.create_warehouse(WAREHOUSE_CODE, &handler)?;
    let id = text(&warehouse, "id")?;
    let options = [("warehouse_code", WAREHOUSE_CODE), ("warehouse_id", id)];
    match case.id.as_str() {
        "TC_1503" | "TC_1507" => {
            api.create_warehouse(OTHER_WAREHOUSE_CODE, &handler)?;
            let body = api.exercise(case, &options)?;
            expect_field(&body, "success", &json!(true))?;
            expect_page(&body["data"], id, if case.id == "TC_1503" { 20 } else { 10 })?;
            if case.id == "TC_1503" {
                text(&body["data"], "scope_version")?;
            }
            Ok(())
        },
        "TC_1505" | "TC_3362" => {
            let other = api.create_warehouse(OTHER_WAREHOUSE_CODE, &handler)?;
            let other_id = text(&other, "id")?;
            let token = if case.id == "TC_3362" {
                Some(api.warehouse_viewer(id)?)
            } else {
                // One extra warehouse confirms that selected only returns requested records.
                api.create_warehouse("IT-UNREQUESTED-03", &handler)?;
                None
            };
            let viewer = WarehouseApi { session: api.session, token: token.as_deref().unwrap_or(api.token) };
            let body = viewer.exercise(case, &[("warehouse_id", id), ("warehouse_other_id", other_id)])?;
            expect_field(&body, "success", &json!(true))?;
            let ids: Vec<_> = items(&body["data"])?.iter().map(|row| row["id"].as_str()).collect();
            if token.is_some() {
                require(ids == [Some(id)], "scoped lookup must return only the permitted warehouse")
            } else {
                require(
                    ids.len() == 2 && ids.contains(&Some(id)) && ids.contains(&Some(other_id)),
                    "selected lookup must return exactly the requested warehouses",
                )
            }
        },
        "TC_1510" | "TC_1511" => warehouse_revision(case, api, &warehouse, &handler),
        "TC_1513" | "TC_3364" => change_handlers(case, api, &warehouse, &handler),
        "TC_1515" => {
            let body = api.exercise(case, &options)?;
            expect_field(&body, "success", &json!(true))?;
            let data = &body["data"];
            expect_field(data, "total", &json!(1))?;
            expect_field(data, "page", &json!(1))?;
            expect_field(data, "page_size", &json!(10))?;
            let [revision] = items(data)?.as_slice() else {
                return Err("expected one warehouse revision".into());
            };
            expect_field(revision, "warehouse_id", &json!(id))?;
            expect_field(revision, "name", &json!("测试仓库原名"))?;
            require(
                revision.get("address").is_none() && revision.get("contact").is_none(),
                "revision list exposed plaintext address or contact",
            )
        },
        _ => unreachable!(),
    }
}

fn warehouse_revision(case: &Case, api: &WarehouseApi<'_>, warehouse: &Value, handler: &str) -> Result<()> {
    let id = text(warehouse, "id")?;
    let url = format!("/admin/warehouses/{id}");
    if case.id == "TC_1511" {
        api.put(
            &url,
            &json!({
                "name": "已接受修订",
                "region_code": "440106",
                "address": "测试路 2 号",
                "contact": "测试联系人",
                "effective_from": "2025-06-01",
                "change_reason": "为旧版本场景准备当前修订",
                "inbound_handler_user_id": handler,
                "outbound_handler_user_id": handler,
                "version": 1,
                "status": "active"
            }),
        )?;
    }
    let before = api.revisions(id)?;
    let body = api.exercise(
        case,
        &[
            ("warehouse_id", id),
            ("next_business_date", NEXT_DATE),
            ("inbound_user_id", handler),
            ("outbound_user_id", handler),
        ],
    )?;
    let after = api.revisions(id)?;
    if case.id == "TC_1511" {
        error(&body, "CONFLICT")?;
        return require(after == before, "stale update changed the persisted warehouse revisions");
    }
    expect_field(&body, "success", &json!(true))?;
    expect_field(&body["data"], "id", &json!(id))?;
    require(body["data"]["version"].as_u64().is_some_and(|v| v > 1), "warehouse version did not advance")?;
    let rows = items(&after)?;
    require(
        rows.len() == 2
            && rows.iter().any(|row| row["name"] == "修订后的测试仓库")
            && rows.iter().any(|row| row["name"] == "测试仓库原名"),
        "warehouse revisions must contain the new name and preserve the prior revision",
    )
}

fn change_handlers(case: &Case, api: &WarehouseApi<'_>, warehouse: &Value, root: &str) -> Result<()> {
    let id = text(warehouse, "id")?;
    let role = api.warehouse_role()?;
    let inbound = api.account("it-warehouse-inbound", &role)?;
    let outbound = api.account("it-warehouse-outbound", &role)?;
    let url = format!("/admin/warehouses/{id}/fulfillment-handlers");
    if case.id == "TC_3364" {
        api.put(
            &url,
            &json!({
                "version": 1, "inbound_handler_user_id": inbound, "outbound_handler_user_id": root,
            }),
        )?;
    }
    let before = api.warehouses()?;
    let body = api.exercise(
        case,
        &[("warehouse_id", id), ("inbound_user_id", &inbound), ("outbound_user_id", &outbound)],
    )?;
    let after = api.warehouses()?;
    if case.id == "TC_3364" {
        error(&body, "CONFLICT")?;
        return require(after["items"] == before["items"], "stale update altered stored handlers");
    }
    expect_field(&body, "success", &json!(true))?;
    let [row] = items(&after)?.as_slice() else { return Err("expected one warehouse".into()) };
    expect_field(row, "id", &json!(id))?;
    expect_field(row, "inbound_handler_user_id", &json!(inbound))?;
    expect_field(row, "outbound_handler_user_id", &json!(outbound))
}

fn handler_options(case: &Case, api: &WarehouseApi<'_>) -> Result<()> {
    let role = api.warehouse_role()?;
    let handler = api.account("it-warehouse-handler", &role)?;
    let unqualified_role = api.role("仓库候选人无资格角色", &[])?;
    let unqualified = api.account("it-warehouse-other", &unqualified_role)?;
    let body = api.exercise(case, &[])?;
    expect_field(&body, "success", &json!(true))?;
    let rows = body["data"].as_array().ok_or("warehouse handler candidates were not an array")?;
    let row = rows.iter().find(|r| r["user_id"] == handler).ok_or("qualified handler was omitted")?;
    expect_field(row, "inbound_eligible", &json!(true))?;
    expect_field(row, "outbound_eligible", &json!(true))?;
    require(rows.iter().all(|r| r["user_id"] != unqualified), "unqualified handler was included")
}

fn policy(case: &Case, api: &WarehouseApi<'_>) -> Result<()> {
    let warehouse = api.create_warehouse(WAREHOUSE_CODE, &api.root_id()?)?;
    let warehouse_id = text(&warehouse, "id")?;
    let sku = api.create_sku()?;
    let original = if matches!(case.id.as_str(), "TC_1517" | "TC_1518") {
        Value::Null
    } else {
        api.post("/admin/warehouse-sku-policies", &json!({
            "warehouse_id": warehouse_id, "sku_id": sku, "minimum_available_quantity": "10", "effective_from": DATE,
        }))?
    };
    if case.id == "TC_1516" {
        let other = api.create_warehouse(OTHER_WAREHOUSE_CODE, &api.root_id()?)?;
        api.post(
            "/admin/warehouse-sku-policies",
            &json!({
                "warehouse_id": text(&other, "id")?, "sku_id": sku, "minimum_available_quantity": "99",
                "effective_from": DATE,
            }),
        )?;
    }
    let original_id = original["id"].as_str().unwrap_or_default();
    let body = api.exercise(
        case,
        &[
            ("warehouse_id", warehouse_id),
            ("sku_id", &sku),
            ("business_date", DATE),
            ("warehouse_policy_id", original_id),
        ],
    )?;
    let persisted = api.get(&format!(
        "/admin/warehouse-sku-policies?warehouse_id={warehouse_id}&sku_id={sku}&page=1&page_size=10"
    ))?;
    let rows = items(&persisted)?;
    match case.id.as_str() {
        "TC_1516" => {
            expect_field(&body, "success", &json!(true))?;
            let rows = items(&body["data"])?;
            require(
                rows.len() == 1
                    && rows.iter().all(|row| row["warehouse_id"] == warehouse_id && row["sku_id"] == sku)
                    && rows.iter().any(|row| row["id"] == original_id),
                "policy query did not select the requested warehouse and SKU",
            )
        },
        "TC_1517" => {
            expect_field(&body, "success", &json!(true))?;
            let id = text(&body["data"], "id")?;
            let [row] = rows.as_slice() else { return Err("expected one persisted policy".into()) };
            expect_field(row, "id", &json!(id))?;
            expect_field(row, "minimum_available_quantity", &json!("10"))
        },
        "TC_1518" => {
            error(&body, "REQUEST_FIELD_INVALID")?;
            text(&body["fieldErrors"], "minimum_available_quantity")?;
            require(rows.is_empty(), "invalid threshold persisted a policy")
        },
        "TC_1519" | "TC_3366" => {
            expect_field(&body, "success", &json!(true))?;
            let [row] = rows.as_slice() else { return Err("expected one updated policy".into()) };
            expect_field(row, "id", &json!(original_id))?;
            if case.id == "TC_1519" {
                expect_field(row, "minimum_available_quantity", &json!("20"))?;
            } else {
                expect_field(row, "status", &json!("disabled"))?;
            }
            require(row["version"].as_u64().is_some_and(|v| v > 1), "policy version did not advance")
        },
        "TC_1520" => {
            expect_field(&body, "success", &json!(true))?;
            expect_field(&body, "data", &Value::Null)?;
            require(rows.is_empty(), "list still returned the deleted policy")
        },
        "TC_3365" => {
            error(&body, "BUSINESS_RULE_BLOCKED")?;
            let [row] = rows.as_slice() else { return Err("overlap created an additional policy".into()) };
            expect_field(row, "id", &json!(original_id))?;
            expect_field(row, "version", &original["version"])
        },
        _ => unreachable!(),
    }
}

pub(super) struct WarehouseApi<'a> {
    pub(super) session: &'a TestSession,
    pub(super) token: &'a str,
}

impl WarehouseApi<'_> {
    fn exercise(&self, case: &Case, vars: &[(&str, &str)]) -> Result<Value> {
        let path = bind_template(&case.url, vars)?;
        let payload: Option<Value> = if case.payload.is_empty() {
            None
        } else {
            Some(serde_json::from_str(&bind_template(&case.payload, vars)?)?)
        };
        self.session.request(&case.method, &path, Some(self.token), payload.as_ref(), case.expected_status)
    }

    fn get(&self, path: &str) -> Result<Value> {
        let body = self.session.request("GET", path, Some(self.token), None, 200)?;
        expect_field(&body, "success", &json!(true))?;
        Ok(body["data"].clone())
    }

    fn post(&self, path: &str, payload: &Value) -> Result<Value> {
        let body = self.session.request("POST", path, Some(self.token), Some(payload), 200)?;
        expect_field(&body, "success", &json!(true))?;
        Ok(body["data"].clone())
    }

    fn put(&self, path: &str, payload: &Value) -> Result<()> {
        let body = self.session.request("PUT", path, Some(self.token), Some(payload), 200)?;
        expect_field(&body, "success", &json!(true))
    }

    fn account_id(&self, account: &str) -> Result<String> {
        let accounts = self.get("/admin/admins")?;
        let row = accounts
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["account"] == account))
            .ok_or_else(|| format!("fixture account {account} was not listed"))?;
        Ok(text(row, "id")?.to_owned())
    }

    pub(super) fn root_id(&self) -> Result<String> {
        self.account_id("admin")
    }

    fn role(&self, name: &str, permissions: &[&str]) -> Result<String> {
        let role = self.post("/admin/roles", &json!({"name": name, "permissions": permissions}))?;
        Ok(role.as_str().ok_or("role creation did not return the new ID")?.to_owned())
    }

    fn warehouse_role(&self) -> Result<String> {
        let role_templates = self.get("/admin/role-templates")?;
        let version = role_templates["policy_version"].as_u64().ok_or("missing role policy version")?;
        self.post(
            "/admin/role-templates/generate",
            &json!({
                "template_ids": ["role-warehouse"], "expected_policy_version": version
            }),
        )?;
        Ok("role-warehouse".into())
    }

    fn account(&self, name: &str, role: &str) -> Result<String> {
        self.post(
            "/admin/admins",
            &json!({
                "account": name, "name": name, "password": self.session.admin_password(), "role_ids": [role],
            }),
        )?;
        self.account_id(name)
    }

    fn warehouse_viewer(&self, id: &str) -> Result<String> {
        let role = self.role("仓库目录局部可见", &["warehouse:list"])?;
        let login = "it-warehouse-scoped";
        let viewer = self.account(login, &role)?;
        let path = format!("/admin/person-data-scopes/{viewer}");
        let version = self.get(&path)?["policy_version"].as_u64().ok_or("missing viewer policy version")?;
        self.put(
            &path,
            &json!({
                "resource": "warehouse", "actions": ["list"], "expected_policy_version": version,
                "grants": [{"actions": ["list"], "terms": [{
                    "scope_type": "organization", "target_dimension": "warehouse",
                    "target_mode": "explicit", "scope_targets": [id]
                }]}],
            }),
        )?;
        self.session.login(login, self.session.admin_password())
    }

    pub(super) fn create_warehouse(&self, code: &str, handler: &str) -> Result<Value> {
        self.post("/admin/warehouses", &json!({
            "warehouse_code": code, "name": "测试仓库原名", "region_code": "440106",
            "address": "测试仓库私有地址", "contact": "测试仓库私有联系人", "effective_from": DATE,
            "change_reason": "仓库测试夹具", "inbound_handler_user_id": handler, "outbound_handler_user_id": handler
        }))
    }

    fn create_sku(&self) -> Result<String> {
        self.create_skus(&["仓库测试商品"])?.pop().ok_or_else(|| "fixture SKU was not created".into())
    }

    pub(super) fn create_skus(&self, names: &[&str]) -> Result<Vec<String>> {
        let account = self.root_id()?;
        let org = self.get("/admin/org-units")?;
        let created = self.post(
            "/admin/org-units/change",
            &json!({
                "expected_version": org["version"], "idempotency_key": "it-warehouse-org-create",
                "reason": "仓库商品归属夹具",
                "change": {"operation": "create_unit", "name": "仓库商品部门", "kind": "department"},
            }),
        )?;
        let department = created["after"]["units"]
            .as_array()
            .and_then(|units| units.iter().find(|unit| unit["name"] == "仓库商品部门"))
            .ok_or("fixture department was absent from the organization change receipt")?;
        self.post("/admin/org-units/change", &json!({
            "expected_version": created["after"]["version"], "idempotency_key": "it-warehouse-org-transfer",
            "reason": "仓库商品归属夹具",
            "change": {"operation": "transfer_member", "user_id": account, "org_unit_id": text(department, "id")?},
        }))?;
        let category = self.post(
            "/admin/product-categories",
            &json!({"name": "仓库测试类目", "product_kind": "PHYSICAL"}),
        )?;
        let brand = self.post("/admin/product-brands", &json!({"name": "仓库测试品牌"}))?;
        let unit = self.post(
            "/admin/unit-of-measures",
            &json!({
                "unit_code": "WH-EACH", "name": "仓库件", "symbol": "件", "quantity_scale": 0
            }),
        )?;
        names.iter().map(|name| self.create_product_sku(name, &category, &brand, &unit)).collect()
    }

    fn create_product_sku(
        &self,
        name: &str,
        category: &Value,
        brand: &Value,
        unit: &Value,
    ) -> Result<String> {
        let product = self.post(
            "/admin/products",
            &json!({
                "product_kind": "PHYSICAL", "name": name, "effective_from": DATE,
                "category_id": text(category, "id")?, "brand_id": text(brand, "id")?,
                "skus": [{"name":name, "base_unit_id": text(unit, "id")?}],
            }),
        )?;
        let data =
            self.get(&format!("/admin/products/{}/skus?page=1&page_size=10", text(&product, "id")?))?;
        let [sku] = items(&data)?.as_slice() else { return Err("fixture product has no single SKU".into()) };
        Ok(text(sku, "id")?.to_owned())
    }

    fn warehouses(&self) -> Result<Value> {
        self.get(&format!("/admin/warehouses?warehouse_code={WAREHOUSE_CODE}&page=1&page_size=10"))
    }

    fn revisions(&self, id: &str) -> Result<Value> {
        self.get(&format!("/admin/warehouse-revisions?warehouse_id={id}&page=1&page_size=10&sort_by=revision_no&sort_dir=asc"))
    }
}

fn expect_page(data: &Value, id: &str, page_size: u64) -> Result<()> {
    expect_field(data, "page", &json!(1))?;
    expect_field(data, "page_size", &json!(page_size))?;
    expect_field(data, "total", &json!(1))?;
    let [row] = items(data)?.as_slice() else { return Err("expected one matching warehouse".into()) };
    expect_field(row, "id", &json!(id))
}

fn items(value: &Value) -> Result<&Vec<Value>> {
    value["items"].as_array().ok_or_else(|| "response items was not an array".into())
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("missing {key} in fixture or response").into())
}

fn error(body: &Value, code: &str) -> Result<()> {
    expect_field(body, "success", &json!(false))?;
    expect_field(body, "code", &json!(code))
}

fn require(holds: bool, message: &str) -> Result<()> {
    if !holds {
        return Err(message.to_owned().into());
    }
    Ok(())
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_1503", "success=true，仅返回匹配且有权读取的 data.items，含 scope_version"),
    ("TC_1504", "success=false，code=QUERY_INVALID，返回查询参数格式错误"),
    ("TC_1505", "success=true，返回请求 ID 中当前有权读取的对象"),
    ("TC_1506", "success=false，code=QUERY_INVALID，缺少 ids"),
    ("TC_1507", "success=true，返回当前授权范围内匹配仓库与分页信息"),
    ("TC_1508", "success=true，入库和仓发账号具备对应执行资格。返回仓库信息、责任人员与首版资料"),
    ("TC_1509", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.inbound_handler_user_id 有字段提示"),
    ("TC_1510", "success=true，预置仓库版本 1。返回修改后的名称与递增版本，历史修订保留"),
    ("TC_1511", "success=false，code=CONFLICT，预置当前仓库版本大于 1。版本冲突且仓库名称保持原值"),
    ("TC_1512", "success=true，返回具备相应资格的启用账号列表"),
    ("TC_1513", "success=true，预置仓库版本 1 和合格新人员。回查两类经办人绑定"),
    ("TC_1514", "success=true，返回符合当前资格的候选账号及入库和仓发资格"),
    ("TC_1515", "success=true，返回该仓库的修订分页，地址和联系人明文不随修订列表返回"),
    ("TC_1516", "success=true，返回匹配仓库与 SKU 的预警策略"),
    ("TC_1517", "success=true，在指定仓库和 SKU 下无冲突生效区间。返回最低可用量阈值 10"),
    (
        "TC_1518",
        "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.minimum_available_quantity 有字段提示",
    ),
    ("TC_1519", "success=true，当前策略版本为 1。回查阈值为 20 且版本递增"),
    ("TC_1520", "success=true，data=null。后续策略列表不再返回软删除的记录"),
    ("TC_3361", "success=false，code=INVALID_REQUEST，请求第二页且没有 scope_version，提示重新从第一页开始"),
    (
        "TC_3362",
        "success=true，用仅可查看一个所选仓库的账号查询两个真实仓库，data.items 恰返回在范围内的一项",
    ),
    (
        "TC_3363",
        "success=false，code=BUSINESS_RULE_BLOCKED，目标账号存在且可登录，但缺入库完整执行权限，提示选择具资格人员",
    ),
    (
        "TC_3364",
        "success=false，code=CONFLICT，目标两名人员均合格但当前仓库版本大于 1，保留当前入库及仓发经办人",
    ),
    (
        "TC_3365",
        "success=false，code=BUSINESS_RULE_BLOCKED，预置已经启用的策略，其生效区间与新请求相交，列表仍只有既有策略",
    ),
    ("TC_3366", "success=true，预置版本 1 的活动策略，更新 status=disabled，返回停用状态且版本递增"),
];
