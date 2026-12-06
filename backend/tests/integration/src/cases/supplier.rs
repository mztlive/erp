//! Live supplier-directory, connector and portal acceptance cases.

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, bind_template, expect_field};

mod assets;
mod callback_catalog;
mod catalog_adoption;
mod connection_jobs;
mod connections;
mod fulfillment;
mod integration_ops;
mod jd_vop;
mod offerings;
mod portal;
mod portal_workflow;
mod profiles;
mod purchase_execution;

const SUPPLIER_NUMBER: &str = "IT-SUPPLIER-01";
const COMPANY_NAME: &str = "供应商集成测试签约公司";
const SUPPLIER_NAME: &str = "供应商集成测试档案";
const BUSINESS_DATE: &str = "2025-01-01";

pub(super) struct SupplierSettlementFixture {
    pub supplier_id: String,
    pub connection_id: String,
    pub detail: Value,
}

pub(super) fn fulfilled_for_settlement(session: &TestSession) -> Result<SupplierSettlementFixture> {
    fulfillment::fulfilled_for_settlement(session)
}

pub(super) fn integration_tasks_for_work_items(session: &TestSession) -> Result<[Value; 2]> {
    integration_ops::two_tasks(session)
}

pub(super) use integration_ops::{IntegrationRecovery, integration_recovery};

pub(super) struct AdoptedCatalogSource {
    pub connection_id: String,
    pub catalog_id: String,
    pub product_id: String,
    pub sku_id: String,
}

pub(super) fn real_adoption_source(session: &TestSession) -> Result<AdoptedCatalogSource> {
    catalog_adoption::real_adoption_source(session)
}

pub(super) fn refresh_adopted_catalog_source(session: &TestSession, connection_id: &str) -> Result<()> {
    callback_catalog::refresh_adopted_catalog_source(session, connection_id)
}

pub(super) fn adoption_batch_for_personal_tasks(
    session: &TestSession,
    completed: bool,
) -> Result<(String, String)> {
    catalog_adoption::adoption_batch_for_personal_tasks(session, completed)
}

pub(super) use purchase_execution::{
    ApiPurchaseSource, ApprovedApiPurchase, api_purchase_source, approved_api_purchase,
    configure_api_geocode, tick_api_purchase,
};

pub(super) fn active_connection_for_finance(session: &TestSession) -> Result<(String, String)> {
    let (_, supplier_id, connection_id) = callback_catalog::configured_source(session, "catalog")?;
    Ok((supplier_id, connection_id))
}

struct SupplierSetup {
    admin: String,
    maintainer_id: String,
    company_id: String,
    org_id: String,
}

impl SupplierSetup {
    fn new(session: &TestSession) -> Result<Self> {
        Self::new_with_company(session, "IT-SUPPLIER-COMPANY", COMPANY_NAME)
    }

    fn new_with_company(session: &TestSession, party_no: &str, company_name: &str) -> Result<Self> {
        let admin = session.login_admin()?;
        let maintainer_id = account_id(session, &admin, "admin")?;
        let tree = session.request("GET", "/admin/org-units", Some(&admin), None, 200)?;
        let department = organization_change(
            session,
            &admin,
            &tree["data"]["version"],
            "supplier-test-department",
            json!({"operation":"create_unit","name":"供应商测试部门","kind":"department"}),
        )?;
        let created_unit = array(&department["after"], "units")?
            .iter()
            .find(|unit| unit["name"] == "供应商测试部门")
            .ok_or("supplier fixture department not found in organization receipt")?;
        let org_id = string(created_unit, "id")?.to_owned();
        organization_change(
            session,
            &admin,
            &department["after"]["version"],
            "supplier-test-maintainer-membership",
            json!({"operation":"transfer_member","user_id":maintainer_id,"org_unit_id":org_id}),
        )?;
        let company = session.request(
            "POST",
            "/admin/companies",
            Some(&admin),
            Some(&json!({"party_no":party_no,"legal_name":company_name,"status":"active"})),
            200,
        )?;
        let company_id = string(&company["data"], "id")?.to_owned();
        Ok(Self { admin, maintainer_id, company_id, org_id })
    }

    fn supplier_profile(&self, key: &str) -> Value {
        json!({
            "idempotency_key":key,"party_no":"IT-SUPPLIER-PARTY","supplier_no":SUPPLIER_NUMBER,
            "legal_name":SUPPLIER_NAME,"settlement_mode":"monthly","reconciliation_cycle":"monthly",
            "payment_term_snapshot":"PERIOD_MONTH_15","invoice_type":"vat_special","invoice_tax_rate":"0.13",
            "signing_entity_party_id":self.company_id,"payment_entity_party_id":self.company_id,
            "maintainer_user_id":self.maintainer_id,"capability_codes":[],"qualifications":[],
            "effective_from":BUSINESS_DATE,"change_reason":"集成测试建档"
        })
    }

    fn create_supplier(&self, session: &TestSession, profile: &Value) -> Result<Value> {
        self.send(session, "POST", "/admin/supplier-profiles", Some(profile), 200)
    }

    fn make_supplier(&self, session: &TestSession) -> Result<Value> {
        self.create_supplier(session, &self.supplier_profile("supplier-profile-fixture"))
    }

    fn send(
        &self,
        session: &TestSession,
        method: &str,
        path: &str,
        body: Option<&Value>,
        status: u16,
    ) -> Result<Value> {
        session.request(method, path, Some(&self.admin), body, status)
    }

    fn vars(&self) -> [(&str, &str); 8] {
        [
            ("party_no", "IT-SUPPLIER-PARTY"),
            ("supplier_no", SUPPLIER_NUMBER),
            ("supplier_legal_name", SUPPLIER_NAME),
            ("signing_party_id", &self.company_id),
            ("payer_party_id", &self.company_id),
            ("maintainer_user_id", &self.maintainer_id),
            ("signing_company_name", COMPANY_NAME),
            ("business_date", BUSINESS_DATE),
        ]
    }
}

fn organization_change(
    session: &TestSession,
    admin: &str,
    version: &Value,
    key: &str,
    change: Value,
) -> Result<Value> {
    let receipt = session.request(
        "POST",
        "/admin/org-units/change",
        Some(admin),
        Some(&json!({"expected_version":version,"idempotency_key":key,"reason":"配置供应商测试组织","change":change})),
        200,
    )?;
    Ok(receipt["data"].clone())
}

fn account_id(session: &TestSession, admin: &str, account: &str) -> Result<String> {
    let accounts = session.request("GET", "/admin/admins", Some(admin), None, 200)?;
    let actor = accounts["data"]
        .as_array()
        .and_then(|items| items.iter().find(|entry| entry["account"] == account))
        .ok_or_else(|| format!("fixture account {account} was not returned"))?;
    Ok(string(actor, "id")?.to_owned())
}

/// Provision a physical supplier and manual offering for an already prepared purchasing SKU.
pub(crate) fn purchase_offering(
    session: &TestSession,
    admin: &str,
    maintainer: &str,
    sku_id: &str,
    gross: &str,
    tax: &str,
) -> Result<Value> {
    let company = session.request(
        "POST",
        "/admin/companies",
        Some(admin),
        Some(&json!({"party_no":"IT-PURCHASE-SUPPLIER-COMPANY","legal_name":COMPANY_NAME,"status":"active"})),
        200,
    )?;
    let fixture = SupplierSetup {
        admin: admin.into(),
        maintainer_id: maintainer.into(),
        company_id: string(&company["data"], "id")?.into(),
        org_id: String::new(),
    };
    let mut profile = fixture.supplier_profile("physical-supplier-fixture");
    profile["capability_codes"] = json!(["physical"]);
    profile["capability_owners"] = json!([{"capability_code":"physical","owner_user_id":maintainer}]);
    profile["bank_account"] = json!({"bank_name":"集成测试银行","account_number":"99900001234"});
    let supplier = fixture.create_supplier(session, &profile)?;
    let supplier_id = string(&supplier["data"], "supplier_id")?;
    let response = fixture.send(
        session,
        "POST",
        "/admin/supplier-offerings",
        Some(&json!({
            "sku_id":sku_id,"supplier_id":supplier_id,"supplier_sku_code":"IT-PURCHASE-OFFERING",
            "source_type":"MANUAL","terms":{"dropship_supply_price_gross":gross,"bulk_supply_price_gross":gross,
                "input_tax_rate":tax,"bulk_minimum_order_quantity":"1","valid_from":BUSINESS_DATE},
            "availability_status":"AVAILABLE","available_quantity":"120","change_reason":"创建采购供给夹具",
            "idempotency_key":"it-purchase-offering-create"
        })),
        200,
    )?;
    Ok(json!({"supplier_id":supplier_id,"offering":response["data"]}))
}

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("expected nonempty field {key}, got {value}").into())
}

fn array<'a>(value: &'a Value, key: &str) -> Result<&'a [Value]> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("expected array field {key}, got {value}").into())
}

fn check(condition: bool, message: &str) -> Result<()> {
    if condition { Ok(()) } else { Err(message.to_owned().into()) }
}

fn response(case: &Case, session: &TestSession, token: Option<&str>, vars: &[(&str, &str)]) -> Result<Value> {
    let path = bind_template(&case.url, vars)?;
    let payload = if case.payload.is_empty() {
        None
    } else {
        Some(serde_json::from_str(&bind_template(&case.payload, vars)?)?)
    };
    let response = session.request(&case.method, &path, token, payload.as_ref(), case.expected_status)?;
    expect_field(&response, "success", &json!(case.expected_status < 400))?;
    Ok(response)
}

fn error(response: &Value, code: &str, field: Option<&str>) -> Result<()> {
    expect_field(response, "success", &json!(false))?;
    expect_field(response, "code", &json!(code))?;
    if let Some(field) = field {
        let errors = &response["fieldErrors"];
        check(errors.get(field).is_some(), &format!("expected field error for {field}, got {errors}"))?;
    }
    Ok(())
}

pub(super) fn create_portal_fixture(session: &TestSession, account: &str, password: &str) -> Result<Value> {
    let fixture = SupplierSetup::new(session)?;
    let supplier = fixture.make_supplier(session)?;
    fixture.send(
        session,
        "POST",
        "/admin/supplier-portal/accounts",
        Some(&json!({
            "supplier_id": string(&supplier["data"], "supplier_id")?,
            "account": account,
            "name": "集成测试供应商账号",
            "password": password,
            "role": "maintainer",
            "idempotency_key": "fixture-supplier-portal-account",
        })),
        200,
    )
}

pub fn cases() -> Vec<RegisteredCase> {
    [
        ("TC_1284", "supplier", "success=true，返回持久化导入任务及其 ID。同一请求重放返回原任务", profiles::import as crate::spec::ScenarioFn),
        ("TC_1285", "supplier", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.request_id 有字段提示", profiles::import as crate::spec::ScenarioFn),
        ("TC_1286", "supplier", "success=true，使用原提交人的身份及已有失败行的终态任务。data.rows 和 data.results 对应待修正行", profiles::import as crate::spec::ScenarioFn),
        ("TC_1287", "supplier", "success=true，data 为逐行结果数组，第 2 行生成 supplier_id 和 supplier_no", profiles::import as crate::spec::ScenarioFn),
        ("TC_1288", "supplier", "success=true，data[0].row_number=2 且 status=failed，提示模板列不完整", profiles::import as crate::spec::ScenarioFn),
        ("TC_1289", "supplier", "success=true，data.supplier_no 与请求一致，返回 supplier_id、revision_id 和 supplier_version", profiles::creation as crate::spec::ScenarioFn),
        ("TC_1290", "supplier", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.legal_name 有字段提示", profiles::creation as crate::spec::ScenarioFn),
        ("TC_1291", "supplier", "success=true，以同一账号重放相同请求。返回原 supplier_id 与 revision_id，档案数量保持一次", profiles::creation as crate::spec::ScenarioFn),
        ("TC_1292", "supplier", "success=true，上传测试营业执照 PDF。命令资质和文件字段使用相同的临时附件引用，档案与资质文件绑定", assets::supplier_assets as crate::spec::ScenarioFn),
        ("TC_1293", "supplier", "success=false，code=INVALID_REQUEST，提示缺少操作信息", assets::supplier_assets as crate::spec::ScenarioFn),
        ("TC_1294", "supplier", "success=true，预置主体和供应商版本均为 1。data.supplier_id 保持相同，资料、版本及修订回执更新", profiles::update as crate::spec::ScenarioFn),
        ("TC_1295", "supplier", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.expected_supplier_version 有字段提示", profiles::update as crate::spec::ScenarioFn),
        ("TC_1296", "supplier", "success=true，预置主体和供应商版本均为 1。新资质引用本次 PDF 且可从详情回读", assets::supplier_assets as crate::spec::ScenarioFn),
        ("TC_1297", "supplier", "success=false，code=INVALID_REQUEST，提示缺少操作信息", assets::supplier_assets as crate::spec::ScenarioFn),
        ("TC_1298", "supplier", "success=true，使用原账号。data.supplier_id 和 revision_id 与创建或修订的回执一致", profiles::directory as crate::spec::ScenarioFn),
        ("TC_1299", "supplier", "success=true，data=null，档案数量保持不变", profiles::directory as crate::spec::ScenarioFn),
        ("TC_1300", "supplier", "success=true，使用有揭示权限的账号和同一账号从详情取得的测试令牌。返回令牌绑定字段的测试原值", profiles::reveal as crate::spec::ScenarioFn),
        ("TC_1301", "supplier", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.reveal_token 有字段提示", profiles::simple_validation as crate::spec::ScenarioFn),
        ("TC_1302", "supplier", "success=true，分页仅返回符合维护人及供应商编号条件的授权记录", profiles::directory as crate::spec::ScenarioFn),
        ("TC_1303", "supplier", "success=false，code=QUERY_INVALID，返回查询参数错误", profiles::directory as crate::spec::ScenarioFn),
        ("TC_1304", "supplier", "success=true，返回该供应商、当前商务结算版本及共用主体信息", profiles::directory as crate::spec::ScenarioFn),
        ("TC_1305", "supplier", "success=true，使用可停用的独立测试档案。data=null，后续查询能观察到软删除", profiles::directory as crate::spec::ScenarioFn),
        ("TC_1306", "supplier", "success=true，预置版本 1。回执包含目标维护人，查询档案确认交接生效", profiles::handover as crate::spec::ScenarioFn),
        ("TC_1307", "supplier", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.target_user_id 有字段提示", profiles::directory as crate::spec::ScenarioFn),
        ("TC_1308", "supplier", "success=true，data 为符合交接资格的启用账号数组", profiles::handover as crate::spec::ScenarioFn),
        ("TC_1309", "supplier", "success=true，预置版本 1 的有效能力，目标账号符合资格。回执指向目标能力负责人", profiles::handover as crate::spec::ScenarioFn),
        ("TC_1310", "supplier", "success=true，在已授权范围内无与关键字匹配的供应商，返回空页", profiles::directory as crate::spec::ScenarioFn),
        ("TC_3109", "supplier", "success=false，code=INVALID_REQUEST，提示每次导入应为 1–500 行，供应商档案无新增", profiles::import as crate::spec::ScenarioFn),
        ("TC_3110", "supplier", "success=true，用模板合法且编号唯一的 500 行，data 数组恰有 500 项，逐项有原行号。原始 JSON 正文含 rows 数组", profiles::import as crate::spec::ScenarioFn),
        ("TC_3111", "supplier", "success=false，code=INVALID_REQUEST，使用同一合法模板构造 501 行，提示批次超过上限且未执行任一行。原始 JSON 正文含 rows 数组", profiles::import as crate::spec::ScenarioFn),
        ("TC_3112", "supplier", "success=true，预置模板引用公司和有建档资格的操作人，第 2 行取得 supplier_id，第 3 行 status=failed，有效行可回读", profiles::import as crate::spec::ScenarioFn),
        ("TC_3113", "supplier", "success=false，code=INVALID_REQUEST，提示创建时不能提交清空意图，供应商编号无对应记录", profiles::creation as crate::spec::ScenarioFn),
        ("TC_3114", "supplier", "success=false，code=INVALID_REQUEST，没有 physical 能力负责人时提示选择供给能力负责人", profiles::creation as crate::spec::ScenarioFn),
        ("TC_3115", "supplier", "success=false，code=CONFLICT，先完成 TC_1289，再使用相同账号及幂等键更改法定名称，原建档回执仍指向原资料", profiles::creation as crate::spec::ScenarioFn),
        ("TC_3116", "supplier", "success=false，code=INVALID_REQUEST，预置供应商锁版本为 1 且可修订，提示补齐主体资料版本", profiles::update as crate::spec::ScenarioFn),
        ("TC_3117", "supplier", "success=false，code=CONFLICT，预置新的供应商锁版本大于 1，回读仍是当前已提交修订", profiles::update as crate::spec::ScenarioFn),
        ("TC_3118", "supplier", "success=false，code=CONFLICT，预置供应商版本 1、关联主体版本大于 1，供应商和主体均保留最新版本", profiles::historical_party_version as crate::spec::ScenarioFn),
        ("TC_3119", "supplier", "success=false，code=INVALID_REQUEST，有上传权限的账号提交两个 command 部件，提示重复提交操作信息", assets::supplier_assets as crate::spec::ScenarioFn),
        ("TC_3120", "supplier", "success=false，code=INVALID_REQUEST，用合法签发但已超过有效期的测试凭证，提示重新申请查看，data=null", profiles::reveal_denied as crate::spec::ScenarioFn),
        ("TC_3121", "supplier", "success=false，code=PERMISSION_DENIED，具备供应商详情权限但缺揭示权限的后台账号提交合法测试凭证，data=null", profiles::reveal_denied as crate::spec::ScenarioFn),
        ("TC_3122", "supplier", "success=false，code=QUERY_INVALID，查询参数 org_unit_ids 不在 SupplierListParams 允许列表内", profiles::directory as crate::spec::ScenarioFn),
        ("TC_3123", "supplier", "success=false，code=CONFLICT，当前供应商锁版本大于 1，保留当前维护人", profiles::handover as crate::spec::ScenarioFn),
        ("TC_3124", "supplier", "success=false，code=NOT_FOUND，用后台有权维护的供应商及另一测试供应商的真实能力编号，目标能力不属于当前供应商", profiles::handover as crate::spec::ScenarioFn),
        ("TC_1311", "supplier_api", "success=true，使用已配置的隔离测试连接、UUID 操作号及未来有效期。返回授权状态及版本，原令牌值不随响应返回", jd_vop::authorization as crate::spec::ScenarioFn),
        ("TC_1312", "supplier_api", "success=false，code=JD_VOP_TOKEN_INPUT_INVALID，返回固定令牌资料错误且不披露字段路径或原令牌值", connections::registry as crate::spec::ScenarioFn),
        ("TC_1313", "supplier_api", "success=true，预置原授权操作的 UUID。返回当前授权状态和原操作结果，账号凭证不随响应返回", jd_vop::authorization as crate::spec::ScenarioFn),
        ("TC_1314", "supplier_api", "success=true，使用测试 UUID 及匹配的账号和连接绑定，模拟京东授权成功。回执提供授权状态，测试私钥和密码不随响应返回", jd_vop::authorization as crate::spec::ScenarioFn),
        ("TC_1315", "supplier_api", "success=false，code=INVALID_REQUEST，返回固定安全错误提示", connections::registry as crate::spec::ScenarioFn),
        ("TC_1322", "supplier_api", "success=true，data 返回当前操作者可见的采纳批次列表", connections::registry as crate::spec::ScenarioFn),
        ("TC_1331", "supplier_api", "success=false，code=INVALID_REQUEST，提示需要选择商品", connections::registry as crate::spec::ScenarioFn),
        ("TC_1335", "supplier_api", "success=false，code=QUERY_INVALID，查询参数需要 kind", connections::invalid_query as crate::spec::ScenarioFn),
        ("TC_1337", "supplier_api", "success=false，code=QUERY_INVALID，提示查询参数错误", connections::invalid_query as crate::spec::ScenarioFn),
        ("TC_1339", "supplier_api", "success=true，data 包含 dangaoshushu 和 jd_vop 类型的展示选项", connections::connector_types as crate::spec::ScenarioFn),
        ("TC_1340", "supplier_api", "success=true，分页仅包含指定供应商在授权范围内的连接", connections::registry as crate::spec::ScenarioFn),
        ("TC_1341", "supplier_api", "success=true，返回供应商、连接代码及协议，新建连接初始状态为 disabled，后续启用走独立治理命令", connections::registry as crate::spec::ScenarioFn),
        ("TC_1342", "supplier_api", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.connector_type 有字段提示", connections::registry as crate::spec::ScenarioFn),
        ("TC_1343", "supplier_api", "success=true，返回连接状态、能力及可执行操作。密钥明文不随响应返回", connections::registry as crate::spec::ScenarioFn),
        ("TC_1345", "supplier_api", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.action 有字段提示", connections::invalid_body as crate::spec::ScenarioFn),
        ("TC_1349", "supplier_api", "success=true，返回 data.items、total、同步范围及任务信息", connections::registry as crate::spec::ScenarioFn),
        ("TC_1350", "supplier_api", "success=false，code=QUERY_INVALID，提示查询参数错误", connections::invalid_query as crate::spec::ScenarioFn),
        ("TC_1351", "supplier_api", "success=false，code=JD_VOP_TOKEN_INPUT_INVALID，有效 UUID、令牌格式正确，但有效期已过去。已有授权状态保持原值", jd_vop::authorization as crate::spec::ScenarioFn),
        ("TC_1316", "supplier_api", "success=true，返回批次的已选目录项身份及排除信息", catalog_adoption::prepared_batch as crate::spec::ScenarioFn),
        ("TC_1323", "supplier_api", "success=true，返回该批次当前草稿、原选品和可用操作", catalog_adoption::prepared_batch as crate::spec::ScenarioFn),
        ("TC_1332", "supplier_api", "success=true，预置版本 1 的预览，expected_match 取匹配接口结果。返回被确认的目录行结果及正式供给标识", catalog_adoption::catalog_selection as crate::spec::ScenarioFn),
        ("TC_3142", "supplier_api", "success=false，code=CONFLICT，批次当前版本大于 1 且无其他运行中工作，保留已存定价规则", catalog_adoption::prepared_batch as crate::spec::ScenarioFn),
        ("TC_3143", "supplier_api", "success=true，批次已包含请求所列成员，操作号从未提交，data.status=NOT_ACCEPTED，正式供给无新增", catalog_adoption::prepared_batch as crate::spec::ScenarioFn),
        ("TC_1317", "supplier_api", "success=true，返回批次及其预置准备任务的状态和进度", catalog_adoption::batch_queue as crate::spec::ScenarioFn),
        ("TC_1319", "supplier_api", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.action 有字段提示", catalog_adoption::batch_queue as crate::spec::ScenarioFn),
        ("TC_1321", "supplier_api", "success=true，预置同连接目录项。固定选品范围并返回批次，重放原操作号返回同批次", catalog_adoption::batch_queue as crate::spec::ScenarioFn),
        ("TC_1326", "supplier_api", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.rules.rule.value 有字段提示", catalog_adoption::batch_queue as crate::spec::ScenarioFn),
        ("TC_1330", "supplier_api", "success=true，返回可核对的冻结预览及选中目录项", catalog_adoption::catalog_selection as crate::spec::ScenarioFn),
        ("TC_1333", "supplier_api", "success=true，返回预览冻结目录项的当前匹配建议，未产生正式采纳写入", catalog_adoption::catalog_selection as crate::spec::ScenarioFn),
        ("TC_1334", "supplier_api", "success=true，预置可选配置事实。返回别名、版本及短时引用，响应 Cache-Control 包含 no-store", catalog_adoption::reference_tickets as crate::spec::ScenarioFn),
        ("TC_1338", "supplier_api", "success=true，预置允许签发引用的连接与配置。返回安全的配置引用票据", catalog_adoption::reference_tickets as crate::spec::ScenarioFn),
        ("TC_1352", "supplier_api", "success=false，code=INVALID_REQUEST，提示选择不重复的来源规格，无新批次产生", catalog_adoption::batch_queue as crate::spec::ScenarioFn),
        ("TC_3153", "supplier_api", "success=true，预置当前版本 1 和对应业务资料引用，返回操作回执并可从连接详情读到已绑定状态", connections::business_profile as crate::spec::ScenarioFn),
        ("TC_3154", "supplier_api", "success=true，使用 reference-options 返回的未过期票据，回执含 connection_version，详情只公开引用状态", catalog_adoption::reference_tickets as crate::spec::ScenarioFn),
        ("TC_3155", "supplier_api", "success=true，使用原连接的有效密钥绑定票据，回执和详情均遮蔽密钥", catalog_adoption::reference_tickets as crate::spec::ScenarioFn),
        ("TC_1344", "supplier_api", "success=true，连接版本为 1 且具有可用的模拟测试端点。返回该治理命令结果或排队任务", connection_jobs::health as crate::spec::ScenarioFn),
        ("TC_1346", "supplier_api", "success=true，使用归属于该连接的任务。返回任务状态、进度和结果摘要", connection_jobs::health as crate::spec::ScenarioFn),
        ("TC_3157", "supplier_api", "success=false，code=BUSINESS_RULE_BLOCKED，版本 1 的停用连接配置具备下单能力，模拟鉴权失败，回读连接状态仍为 disabled", connection_jobs::lifecycle as crate::spec::ScenarioFn),
        ("TC_3158", "supplier_api", "success=true，使用有停用资格的后台账号及版本 1 的已启用连接，回读状态为 disabled，记录停用操作", connection_jobs::lifecycle as crate::spec::ScenarioFn),
        ("TC_3159", "supplier_api", "success=true，版本 1 的连接具备同步能力和模拟目录网关，data.job_id 可查询后台任务", connection_jobs::lifecycle as crate::spec::ScenarioFn),
        ("TC_3160", "supplier_api", "success=true，原账号用相同完整请求及幂等键重放 TC_1344，data.job_id 和 operation_id 与原回执一致", connection_jobs::health as crate::spec::ScenarioFn),
        ("TC_3161", "supplier_api", "success=false，code=CONFLICT，同一账号和操作号已提交连通性检查，保留原任务编号", connection_jobs::health as crate::spec::ScenarioFn),
        ("TC_1347", "supplier_api", "success=true，预置有正式 SKU 及供给关联的目录项。返回来源规格、公司基础单位、关联版本与核对标记", callback_catalog::identity_review as crate::spec::ScenarioFn),
        ("TC_3151", "supplier_api", "success=false，code=INVALID_REQUEST，其余版本和快照精确匹配，确认单位改为另一真实单位，提示核对操作不得更换单位", callback_catalog::identity_review as crate::spec::ScenarioFn),
        ("TC_1318", "supplier_api", "success=true，预置可重试准备失败。回执反映原批次恢复处理，批次身份不变", catalog_adoption::batch_worker as crate::spec::ScenarioFn),
        ("TC_1325", "supplier_api", "success=true，预置草稿版本 1。保存定价规则并返回更新后的批次版本", catalog_adoption::batch_worker as crate::spec::ScenarioFn),
        ("TC_1327", "supplier_api", "success=true，预置版本 1 的批次及完整选品资料。返回预览版本与就绪或待处理行", catalog_adoption::batch_worker as crate::spec::ScenarioFn),
        ("TC_1336", "supplier_api", "success=true，使用测试连接与模拟上游，返回所请求页面的数据", connection_jobs::read_upstream_catalog as crate::spec::ScenarioFn),
        ("TC_3144", "supplier_api", "success=false，code=INVALID_REQUEST，提交 ID 存在但不在当前预览批次的目录行中，提示原确认项不属于本批范围", catalog_adoption::batch_worker as crate::spec::ScenarioFn),
        ("TC_3156", "supplier_api", "success=true，版本 1 的停用连接已配置下单能力，模拟鉴权成功后连接状态为 active，模拟下单次数为零", connection_jobs::lifecycle as crate::spec::ScenarioFn),
        ("TC_1320", "supplier_api", "success=true，预置同账号同版本同选品范围的原确认回执。返回原提交状态与行结果", catalog_adoption::confirmed_batch as crate::spec::ScenarioFn),
        ("TC_1328", "supplier_api", "success=true，使用批次核对后的就绪目录项及匹配的版本。返回本次确认结果，重复操作不再生成供给", catalog_adoption::confirmed_batch as crate::spec::ScenarioFn),
        ("TC_1329", "supplier_api", "success=true，预置已有回执的批次。返回根据原有结果核对后的批次视图", catalog_adoption::confirmed_batch as crate::spec::ScenarioFn),
        ("TC_1348", "supplier_api", "success=true，预置目录项与其供给版本均为 1，精确复用读取到的 SKU 修订和公司单位。核对标记清除且关联保持不变", callback_catalog::updated_identity as crate::spec::ScenarioFn),
        ("TC_3152", "supplier_api", "success=false，code=CONFLICT，保持目录项版本匹配、公司供给版本大于 1，返回变更提示，原待核对标志仍有效", callback_catalog::updated_identity as crate::spec::ScenarioFn),
        ("TC_1324", "supplier_api", "success=true，预置可重试的已失败工作。返回原批次更新后的工作状态", catalog_adoption::batch_worker as crate::spec::ScenarioFn),
        ("TC_3140", "supplier_api", "success=false，code=JD_VOP_AUTH_INPUT_INVALID，operation_id 不是 UUID，返回脱敏授权输入错误", connections::registry as crate::spec::ScenarioFn),
        ("TC_3141", "supplier_api", "success=false，code=JD_VOP_AUTH_UNAVAILABLE，预置有授权资格及匹配的京东连接，但授权端口未配置，响应不包含提交的测试凭据", connections::registry as crate::spec::ScenarioFn),
        ("TC_3145", "supplier_api", "success=false，code=INVALID_REQUEST，item_ids 和 filter 同时出现时提示只能选择一种范围，未创建预览", connections::registry as crate::spec::ScenarioFn),
        ("TC_3146", "supplier_api", "success=false，code=INVALID_REQUEST，请求主动指定启用状态时拒绝建立连接", connections::registry as crate::spec::ScenarioFn),
        ("TC_3147", "supplier_api", "success=false，code=INVALID_REQUEST，连接创建时不能直接提交技术引用，供应商连接清单无新记录", connections::registry as crate::spec::ScenarioFn),
        ("TC_3148", "supplier_api", "success=false，code=NOT_FOUND，有效建连权限账号使用不存在的供应商 ID，返回 API 供应商不存在", connections::registry as crate::spec::ScenarioFn),
        ("TC_3149", "supplier_api", "success=false，code=INVALID_REQUEST，RUN_HEALTH_CHECK 省略检查类型而其它字段有效，返回命令形态错误", connections::registry as crate::spec::ScenarioFn),
        ("TC_3150", "supplier_api", "success=false，code=BUSINESS_RULE_BLOCKED，已具备动作许可且连接版本正确，关闭测试环境的供应商连接检查端口，返回未配置提醒且无外部检查发生", connections::registry as crate::spec::ScenarioFn),
        ("TC_1353", "supplier_callbacks", "使用已绑定的蛋糕叔叔连接，预置有有效采集授权和既有目录、关联供给采购报价 10.00 元、公司销售参考价 30.00 元，暂停目录消费者。有效价格通知 data 指向同一商品及规格，正文提示 11.00 元。返回协议 code=200、message=success；一份 received 收件已持久化，采购价和销售价仍为 10.00、30.00。模拟上游补查结算价 12.00 元，放行消费者并轮询至 applied；目录及采购报价均为 12.00，销售参考价仍为 30.00", callback_catalog::price as crate::spec::ScenarioFn),
        ("TC_1354", "supplier_callbacks", "在签名有效期内原样重放。返回相同协议确认，持久化收件凭据只有一份", fulfillment::callback_intake as crate::spec::ScenarioFn),
        ("TC_1355", "supplier_callbacks", "路径协议枚举无效，Axum Path 返回 400", connections::callback as crate::spec::ScenarioFn),
        ("TC_1356", "supplier_callbacks", "提交长度超过 256 KiB 的普通测试正文，正文提取阶段拒绝且无收件事件", connections::callback as crate::spec::ScenarioFn),
        ("TC_1357", "supplier_callbacks", "关闭供应商回调连接器装配。success=false，code=NOT_FOUND，提示供应商回调未配置，不产生收件事件", connections::callback as crate::spec::ScenarioFn),
        ("TC_3192", "supplier_callbacks", "success=false，code=UNAUTHENTICATED，使用测试适配器准备的无效签名通知，响应为错误信封且收件表无对应回执", fulfillment::callback_intake as crate::spec::ScenarioFn),
        ("TC_3193", "supplier_callbacks", "success=false，code=INVALID_REQUEST，连接和适配器均已启用，正文缺少 timestamp，收件表无对应回执", fulfillment::callback_intake as crate::spec::ScenarioFn),
        ("TC_3194", "supplier_callbacks", "success=false，code=NOT_FOUND，已装配回调连接器，连接记录查询返回不存在，未产生回执", fulfillment::callback_intake as crate::spec::ScenarioFn),
        ("TC_3195", "supplier_callbacks", "success=false，code=INTERNAL_ERROR，在回执写入边界注入明确内部存储错误，确认未收到供应商协议应答，再移除故障并重放原通知，验收返回协议确认且只创建一份回执", callback_catalog::failed_receipt_store as crate::spec::ScenarioFn),
        ("TC_3474", "supplier_callbacks", "预置有效采集授权，目标商品在该连接已有两个规格，其他商品另有规格。暂停目录消费者，以商品 id 发有效通知并获协议确认。上游为两个规格提供新的可识别来源属性，放行并轮询至 applied；两个目标规格各保存补查后的来源属性，其他商品不变", callback_catalog::product_attributes as crate::spec::ScenarioFn),
        ("TC_3475", "supplier_callbacks", "预置有效采集授权，目标商品已有关联可供的 API 供给。暂停目录消费者，以 type=product 及商品 id 发有效通知，协议确认后仍可供。上游对目标规格明确返回不可供，放行并轮询至 applied；目录和关联供给均反映本次不可供事实，人工关系状态与公司销售参考价不变", callback_catalog::availability_or_regions as crate::spec::ScenarioFn),
        ("TC_3476", "supplier_callbacks", "预置有效采集授权，目标商品有既有来源地区及人工配送模板。暂停目录消费者，以 type=product 及商品 id 发有效通知；协议确认后地区不变。模拟上游为该商品返回完整且可映射的新城市集合，放行并轮询至 applied；目标规格 source_service_regions 与新集合的标准编码一致，人工配送模板及其版本不变", callback_catalog::availability_or_regions as crate::spec::ScenarioFn),
        ("TC_3472", "supplier_callbacks", "蛋糕叔叔连接有供应商直发的生效采购、已创建未发货的活动订单、1 件明细的待发货草稿及跟踪记录。暂停订单消费者，用 out_order_no 指向原我方单号发有效通知；协议确认后仅新增 received 回执。上游按同一单号返回可核实的原外部订单及已发货事实，证据完整覆盖唯一明细 1 件。放行跟踪并轮询至 applied，原单 ERP 发货量为 1，原报文重投后仍为 1", purchase_execution::real_order_callback as crate::spec::ScenarioFn),
        ("TC_3473", "supplier_callbacks", "采购变更已退役原执行，通知仅含其原我方单号。接收得到协议确认，放行订单跟踪并轮询到 ignored_retired。原证据仍可查，无新发货事实，退役执行未被重新唤醒", purchase_execution::real_order_callback as crate::spec::ScenarioFn),
        ("TC_3470", "supplier_callbacks", "沿 TC_1353 配置隔离连接和报价，暂停消费者收件，协议确认后在价格补查处返回临时故障。放行一轮后回执仍 received，有失败原因和下次处理时间，旧报价未变。恢复上游报价 12.00，推进时钟至重试时刻并轮询到 applied；同一收件完成，正式采购价只更新一次", callback_catalog::price as crate::spec::ScenarioFn),
        ("TC_3471", "supplier_callbacks", "先完成 TC_1353，采购价为 12.00。以有效时间窗内另一份较早生成的不同报文提示 9.00 元并晚于首份送达，上游当前报价为 13.00。暂停消费者时收件确认后报价仍为 12.00；放行后按本次收件 ID 轮询至 applied，采购报价为 13.00，销售参考价始终为 30.00", callback_catalog::price as crate::spec::ScenarioFn),
        ("TC_1381", "supplier_fulfillment", "success=true，返回指定供应商当前授权订单及分页信息", fulfillment::ordinary as crate::spec::ScenarioFn),
        ("TC_1382", "supplier_fulfillment", "success=false，code=QUERY_INVALID，提示查询参数格式错误", connections::invalid_query as crate::spec::ScenarioFn),
        ("TC_1383", "supplier_fulfillment", "普通供应商旧网关测试夹具，连接已启用且具备下单能力，固定同连接的有效供给修订并绑定可用跟进人，网关对 PLACE 返回已知外部单号。data.external_order_no 等于该号，回读只有一行数量 1 的明细和一次成功派发。相同操作者原键原载荷重试返回同一订单 ID 与外部单号，网关累计收到一次 PLACE", fulfillment::ordinary as crate::spec::ScenarioFn),
        ("TC_1384", "supplier_fulfillment", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.split_no 有字段提示", connections::invalid_body as crate::spec::ScenarioFn),
        ("TC_1385", "supplier_fulfillment", "success=true，预置版本 1 的订单、允许调查的原动作及可控连接响应。返回原动作调查结果", fulfillment::investigation as crate::spec::ScenarioFn),
        ("TC_1387", "supplier_fulfillment", "success=true，预置与原动作匹配的可验证终态结果及开放待办。任务完成并返回订单终态", fulfillment::verified_task_completion as crate::spec::ScenarioFn),
        ("TC_1395", "supplier_fulfillment", "success=true，预置 11.30 未支付应付、来源退款动作及一致的成本分配。退款结果及冲减仅产生一次", fulfillment::refund_with_original_cost as crate::spec::ScenarioFn),
        ("TC_1397", "supplier_fulfillment", "success=true，预置等待地址的执行版本 1。使用候选接口签发的匹配末级地址票据，返回确认地址与执行版本", purchase_execution::jd_supplier_address as crate::spec::ScenarioFn),
        ("TC_1399", "supplier_fulfillment", "success=true，预置要求供应商地区核验的执行记录和模拟地址服务。data.candidates 为省级候选，含对应票据", purchase_execution::jd_supplier_address as crate::spec::ScenarioFn),
        ("TC_3227", "supplier_fulfillment", "success=true，同一执行记录、操作号和载荷首次成功后二次提交，返回已有执行结果且事务只记录一次新地址", purchase_execution::jd_supplier_address as crate::spec::ScenarioFn),
        ("TC_1386", "supplier_fulfillment", "success=true，预置匹配订单、开放待办及当前任务版本。返回该任务主体的调查结果", fulfillment::investigation as crate::spec::ScenarioFn),
        ("TC_1390", "supplier_fulfillment", "success=true，预置允许退款的订单与余额。返回带原明细的退款动作，同 request_id 重放保留结果", fulfillment::after_sales_replay as crate::spec::ScenarioFn),
        ("TC_1392", "supplier_fulfillment", "success=true，预置允许登记拒单的订单。data 反映原状态、新状态和外部事件号，重复事件不追加历史", fulfillment::after_sales_replay as crate::spec::ScenarioFn),
        ("TC_1393", "supplier_fulfillment", "success=true，预置版本 1 的订单与开放异常任务。data.follow_up_user_id 为目标跟进人，返回实际转交任务 ID", fulfillment::follow_up_handover as crate::spec::ScenarioFn),
        ("TC_1394", "supplier_fulfillment", "success=true，返回符合跟进资格和授权范围的候选账号", fulfillment::follow_up_handover as crate::spec::ScenarioFn),
        ("TC_3469", "supplier_fulfillment", "使用 TC_1383 的有效业务前置，普通履约网关改为未配置，操作人有有效内部组织。返回本地订单视图，external_order_no 为空；回读 PLACE 失败、关联入站消息失败及待办理异常任务，供应商收件为零。此响应不能计为外部下单成功", fulfillment::unconfigured_order as crate::spec::ScenarioFn),
        ("TC_1396", "supplier_fulfillment", "success=true，使用已有 API 执行记录。data 含执行版本、阶段和配送候选信息", purchase_execution::read_order_setup as crate::spec::ScenarioFn),
        ("TC_1401", "supplier_fulfillment", "预置已发送创建且等待查原结果的 API 执行；从执行资料取当前版本，以 JSON 整数提交。success=true。暂停后台执行器单独观察本次请求，仅唤醒原执行；创建与查询的外部调用计数均未增加", purchase_execution::recover_order_response as crate::spec::ScenarioFn),
        ("TC_1402", "supplier_fulfillment", "success=false，code=CONFLICT，预置可查询原结果但当前版本大于 1 的记录。原执行调度不变", purchase_execution::recover_order_response as crate::spec::ScenarioFn),
        ("TC_3468", "supplier_fulfillment", "用已批准采购驱动蛋糕叔叔正式执行：模拟创建请求已在上游落单，但响应丢失。保持执行器暂停，按 TC_3158 关闭自动下单，取执行的当前版本（JSON 整数）唤醒查证。收到 200 后分轮放行执行器，按同一我方单号首次查为暂不可见，仍待查且无第二次创建；下轮返回原外部单号及匹配金额，轮询到原订单关联该号，全程仅一次外部创建", purchase_execution::recover_order_response as crate::spec::ScenarioFn),
        ("TC_1388", "supplier_fulfillment", "success=true，返回订单、下单明细及当前动作或跟踪信息", fulfillment::ordinary as crate::spec::ScenarioFn),
        ("TC_1389", "supplier_fulfillment", "success=true，预置允许取消的订单和一条可撤销明细。返回 data.action、data.lines、data.order", fulfillment::ordinary as crate::spec::ScenarioFn),
        ("TC_1391", "supplier_fulfillment", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.lines 有字段提示", connections::invalid_body as crate::spec::ScenarioFn),
        ("TC_1398", "supplier_fulfillment", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.expected_version 有字段提示", connections::invalid_body as crate::spec::ScenarioFn),
        ("TC_1400", "supplier_fulfillment", "success=false，code=QUERY_INVALID，提示查询参数错误", connections::invalid_query as crate::spec::ScenarioFn),
        ("TC_1403", "supplier_fulfillment", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.action 有字段提示", connections::invalid_body as crate::spec::ScenarioFn),
        ("TC_3223", "supplier_fulfillment", "success=false，code=INVALID_REQUEST，长度校验提示至少一行履约明细，未创建订单", fulfillment::ordinary as crate::spec::ScenarioFn),
        ("TC_3224", "supplier_fulfillment", "success=false，code=BUSINESS_RULE_BLOCKED，走普通供应商取消路径，目标子单状态可取消，但动作行取自另一测试子单，订单无本次取消动作", fulfillment::ordinary as crate::spec::ScenarioFn),
        ("TC_3225", "supplier_fulfillment", "success=false，code=INVALID_REQUEST，各字段类型合法但 lines 为空，提示至少一行动作明细", fulfillment::ordinary as crate::spec::ScenarioFn),
        ("TC_3226", "supplier_fulfillment", "success=false，code=INVALID_REQUEST，同一输入同时提交地址票据和 choice_index，在执行变更前作请求校验", fulfillment::mutually_exclusive_execution_setup as crate::spec::ScenarioFn),
        ("TC_3228", "supplier_fulfillment", "success=false，code=NOT_FOUND，预置仅有普通供应商履约订单、无自动执行记录或 API 执行装配，返回尚未配置执行资料", fulfillment::ordinary as crate::spec::ScenarioFn),
        ("TC_3467", "supplier_fulfillment", "先完成 TC_1383，使用同一账号和同一 fulfillment_order_no，仅把数量从 1 改为 2。预期冲突；回读原单仍为 1 件且关联同一外部单号，网关累计只收到一次 PLACE，未创建第二笔子单", fulfillment::ordinary as crate::spec::ScenarioFn),
        ("TC_1404", "supplier_offering", "success=true，data 为该供应商配送模板数组，包含代发及集采规则", offerings::delivery as crate::spec::ScenarioFn),
        ("TC_1405", "supplier_offering", "success=true，返回模板版本与默认标记，广东集采例外为包邮", offerings::delivery as crate::spec::ScenarioFn),
        ("TC_1406", "supplier_offering", "success=false，code=INVALID_REQUEST，提示地区代码无效", offerings::delivery as crate::spec::ScenarioFn),
        ("TC_1407", "supplier_offering", "success=true，预置模板版本 1。保存后名称及版本变化", offerings::delivery as crate::spec::ScenarioFn),
        ("TC_1408", "supplier_offering", "success=true，预置版本 1 且未被绑定的非默认模板。data=null，列表不再返回该模板", offerings::delivery as crate::spec::ScenarioFn),
        ("TC_1409", "supplier_offering", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.expected_version 有字段提示", offerings::delivery as crate::spec::ScenarioFn),
        ("TC_1410", "supplier_offering", "success=true，同一供应商的供给重复出现时仅更新一次，data.updated_count=1", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1411", "supplier_offering", "success=false，code=INVALID_REQUEST，提示选择供给", offerings::delivery as crate::spec::ScenarioFn),
        ("TC_1412", "supplier_offering", "success=true，返回该供给及当前条款、可供与配送信息", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1413", "supplier_offering", "success=true，预置两个修订版本。最多返回 20 条且修订号小于 2", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1414", "supplier_offering", "success=false，code=QUERY_INVALID，提示查询参数错误", connections::invalid_query as crate::spec::ScenarioFn),
        ("TC_1415", "supplier_offering", "success=true，返回指定供应商的可供记录及分页信息", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1416", "supplier_offering", "success=false，code=QUERY_INVALID，提示查询参数错误", connections::invalid_query as crate::spec::ScenarioFn),
        ("TC_1417", "supplier_offering", "success=true，data 为满足维护资格的有效账号数组", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1418", "supplier_offering", "success=true，当前供给修订号为 1 时 data.rows[0].status=READY。回读历史条款保留原有修订数", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1419", "supplier_offering", "success=true，预置版本 1 的可供投影。data.rows 返回 line-1 的结果，回查记录的可供量为 90", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1420", "supplier_offering", "success=true，预置具备相应供给能力的供应商和 SKU。返回首版商业条款和可供投影", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1421", "supplier_offering", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.terms 有字段提示", connections::invalid_body as crate::spec::ScenarioFn),
        ("TC_1422", "supplier_offering", "success=true，预置当前修订号 1。返回下一修订，历史保留原条款", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1423", "supplier_offering", "success=true，预置可供投影版本 1。回查可供数量为 90，投影版本递增", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1424", "supplier_offering", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.availability_status 有字段提示", connections::invalid_body as crate::spec::ScenarioFn),
        ("TC_1425", "supplier_offering", "success=true，预置关联的开放核对任务且冻结版本一致。返回完成结果并保留安全暂停", offerings::complete_historical_supply_pause as crate::spec::ScenarioFn),
        ("TC_1426", "supplier_offering", "success=true，以版本为 1 的授权供给和合格接收人为前置。返回更新后的维护责任", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1427", "supplier_offering", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.rows 有字段提示", connections::invalid_body as crate::spec::ScenarioFn),
        ("TC_3245", "supplier_offering", "success=false，code=INVALID_REQUEST，合法命令缺少 expected_version，提示须提供当前模板版本", offerings::delivery as crate::spec::ScenarioFn),
        ("TC_3246", "supplier_offering", "success=true，供给当前显式绑定了非默认模板，以 template_id=null 提交，data.updated_count=1，详情配送模板来源为供应商默认", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_3247", "supplier_offering", "success=false，code=INVALID_REQUEST，两行行号和命令键不同但供给 ID 相同，整批拒绝", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_3248", "supplier_offering", "success=true，预置两项手工供给实际可供版本均为 1，data.rows[0].status=READY 且第二行 INVALID，回查两条供给仍为原可供版本", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_3249", "supplier_offering", "success=true，同一账号重放 TC_1419 完整批次，data.rows[0].status=SUCCEEDED，供给可供版本与首次成功相同", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_3250", "supplier_offering", "success=false，code=CONFLICT，当前修订号大于 1 时拒绝修改，当前修订保留", offerings::manage_offerings as crate::spec::ScenarioFn),
        ("TC_1428", "supplier_portal", "success=true，返回 data.token 及 data.profile 中当前供应商和岗位", portal::login as crate::spec::ScenarioFn),
        ("TC_1429", "supplier_portal", "success=false，code=UNAUTHENTICATED，提示账号或密码错误，响应无令牌", portal::login as crate::spec::ScenarioFn),
        ("TC_1430", "supplier_portal", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.password 有必填提示", portal::login as crate::spec::ScenarioFn),
        ("TC_1431", "supplier_portal", "success=true，携带门户 JWT。返回更新账号版本，旧 JWT 访问会话返回 401，新密码可重新登录", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1432", "supplier_portal", "success=false，code=UNAUTHENTICATED，携带门户 JWT。返回凭证错误并保留原登录状态", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1433", "supplier_portal", "success=true，携带门户 JWT。返回当前会话的账号和供应商信息", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1435", "supplier_portal", "success=true，门户 JWT 绑定的供应商供给分页", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1436", "supplier_portal", "success=true，门户 JWT 有效且供给归属本供应商。返回当前条款和可供信息", portal_workflow::availability as crate::spec::ScenarioFn),
        ("TC_1437", "supplier_portal", "success=true，返回本供应商该供给的各商业修订版本", portal_workflow::availability as crate::spec::ScenarioFn),
        ("TC_1438", "supplier_portal", "success=true，目录只包含授权给该供应商且当前有效的 SKU", portal_workflow::grants as crate::spec::ScenarioFn),
        ("TC_1439", "supplier_portal", "success=true，data 为可用字典候选数组，提供 id、version、code、name", portal::dictionary as crate::spec::ScenarioFn),
        ("TC_1440", "supplier_portal", "路径中的字典类型无法反序列化，Axum Path 返回 400", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1442", "supplier_portal", "success=false，code=QUERY_INVALID，缺少 original_category_path", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1443", "supplier_portal", "success=true，返回本供应商申请分页", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1441", "supplier_portal", "success=true，返回本供应商的历史建议和当前目标版本，草稿保持原值", portal_workflow::category_mapping_history as crate::spec::ScenarioFn),
        ("TC_1444", "supplier_portal", "success=true，返回该申请的门户详情、当前状态及可见历史", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_1445", "supplier_portal", "success=true，返回本供应商当前商务结算和付款条件", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1446", "supplier_portal", "success=true，预置可供版本 1。可供数量变为 20，响应不更新商业条款", portal_workflow::availability as crate::spec::ScenarioFn),
        ("TC_1447", "supplier_portal", "success=false，code=PERMISSION_DENIED，使用只读角色门户凭证。原可供数量保持不变", portal_workflow::availability as crate::spec::ScenarioFn),
        ("TC_1448", "supplier_portal", "success=true，提供版本和修订号均为 1 的自有供给。返回条款变更申请草稿", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_1449", "supplier_portal", "success=true，预置版本 1 的同类草稿。返回更新后的原稿及申请版本", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_1450", "supplier_portal", "success=true，预置版本 1 的完整草稿和有资格的采购负责人。返回已提交状态和原稿，后台创建审核工作项", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_1451", "supplier_portal", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.expected_version 有必填提示", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_1452", "supplier_portal", "同一供应商按 TC_1450 提交新草稿并保留开放的审核待办。以当前申请版本（JSON 整数）撤回。success=true，申请状态为 WITHDRAWN，冻结提交历史保留，关联审核待办关闭", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_1453", "supplier_portal", "success=true，返回带原始字典和 SKU 信息的新品草稿，正式商品尚无新增", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1454", "supplier_portal", "success=true，预置供应商版本 1 和对应现行商务版本。返回新合作条款草稿，正式商务条款待审核", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1455", "supplier_portal", "success=true，预置可供版本 1。data.valid=true 且 row-1 状态为 valid，数据库可供数量保持原值", portal_workflow::availability as crate::spec::ScenarioFn),
        ("TC_1456", "supplier_portal", "success=true，返回门户导入导出任务和稳定 ID，Cache-Control=private, no-store", portal_workflow::data_tasks as crate::spec::ScenarioFn),
        ("TC_1457", "supplier_portal", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.kind 有必填提示", portal_workflow::data_tasks as crate::spec::ScenarioFn),
        ("TC_1458", "supplier_portal", "success=true，返回本人任务分页，Cache-Control=private, no-store", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_1459", "supplier_portal", "success=true，返回原任务 ID、状态及进度，Cache-Control=private, no-store", portal_workflow::data_tasks as crate::spec::ScenarioFn),
        ("TC_1460", "supplier_portal", "success=true，预置可读取上下文的任务。返回受控业务引用与续办信息，Cache-Control=private, no-store", portal_workflow::data_tasks as crate::spec::ScenarioFn),
        ("TC_1461", "supplier_portal", "success=true，预置有待核实行的任务与已产生的原回执。data 含 file_name、content_type、content_base64、metadata，原业务命令不重发", portal_workflow::recover_original_transfer as crate::spec::ScenarioFn),
        ("TC_1462", "supplier_portal", "success=true，data 含 file_name、content_type、content_base64、metadata，Cache-Control=private, no-store", portal_workflow::data_tasks as crate::spec::ScenarioFn),
        ("TC_1463", "supplier_portal", "success=true，版本 1 的新品草稿上传实际内容可校验的静态 PDF，返回文件身份及申请新版本", assets::portal_assets as crate::spec::ScenarioFn),
        ("TC_1464", "supplier_portal", "success=false，code=QUERY_INVALID，缺少 expected_version", assets::portal_assets as crate::spec::ScenarioFn),
        ("TC_1465", "supplier_portal", "返回原始 PDF 文件字节，检查 Content-Type、禁止缓存与 X-Content-Type-Options: nosniff", assets::portal_assets as crate::spec::ScenarioFn),
        ("TC_1466", "supplier_portal", "success=false，code=INVALID_REQUEST，提示通过对应申请或商品下载", assets::portal_assets as crate::spec::ScenarioFn),
        ("TC_1467", "supplier_portal", "success=false，code=UNAUTHENTICATED，Authorization 使用普通后台 JWT。提示重新登录供应商门户", portal_workflow::session_scope as crate::spec::ScenarioFn),
        ("TC_3267", "supplier_portal", "success=false，code=UNAUTHENTICATED，先用有效门户账号取得 JWT，管理员停用绑定后调用，提示重新登录", portal_workflow::session_scope as crate::spec::ScenarioFn),
        ("TC_3268", "supplier_portal", "success=false，code=UNAUTHENTICATED，先取得门户 JWT，再停用该供应商且保留绑定，读取会话要求重新登录", portal_workflow::session_scope as crate::spec::ScenarioFn),
        ("TC_3269", "supplier_portal", "success=false，code=NOT_FOUND，分别读取另一个供应商的既有申请及不存在的申请，均返回同一公开错误并且 data=null", portal_workflow::other_supplier_application as crate::spec::ScenarioFn),
        ("TC_3273", "supplier_portal", "success=false，code=PERMISSION_DENIED，同一供应商的 API 同步来源供给可查看，写入要求回来源系统更新", callback_catalog::portal_api_readonly as crate::spec::ScenarioFn),
        ("TC_3270", "supplier_portal", "success=true，在同供应商有草稿和已提交数据时，status=pending 与 status=SUBMITTED 返回相同的已提交申请集合", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_3271", "supplier_portal", "success=false，code=INVALID_REQUEST，每页最大 100 条，按业务校验返回错误", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_3272", "supplier_portal", "success=false，code=INVALID_REQUEST，提示申请状态无效", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_3274", "supplier_portal", "success=false，code=CONFLICT，同一供应商、可手工维护供给的当前可供版本大于 1，返回版本冲突并保留现有可供事实", portal_workflow::availability as crate::spec::ScenarioFn),
        ("TC_3275", "supplier_portal", "success=true，预置可供版本 1，回读正式可供状态为 UNAVAILABLE，审计记录显示变更前后状态", portal_workflow::availability as crate::spec::ScenarioFn),
        ("TC_3276", "supplier_portal", "success=false，code=REQUEST_FIELD_INVALID，携带未允许的 terms 触发 JSON 字段拒绝，原条款和可供记录保留", portal_workflow::availability as crate::spec::ScenarioFn),
        ("TC_3277", "supplier_portal", "用同供应商的有效条款草稿按 TC_1450 提交，使用本次提交后的当前申请版本（JSON 整数）和可用条款修改草稿。success=false，code=CONFLICT，errorMessage 提示待确认或已生效申请不可修改；回读申请状态、版本和冻结原稿均未变化", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_3278", "supplier_portal", "success=false，code=CONFLICT，预置 DRAFT 草稿且当前版本大于 1，提示申请版本变化，未新增采购任务", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_3279", "supplier_portal", "success=false，code=CONFLICT，使用版本 1 的 DRAFT 条款申请，保留草稿且无撤回事件", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_3280", "supplier_portal", "success=false，code=INVALID_REQUEST，提示每批包含 1 至 100 条数据", portal::session_cases as crate::spec::ScenarioFn),
        ("TC_3281", "supplier_portal", "success=false，code=INVALID_REQUEST，行标识不同但操作号相同，整批拒绝且供给可供版本保留", portal_workflow::availability as crate::spec::ScenarioFn),
        ("TC_3282", "supplier_portal", "success=false，code=INVALID_REQUEST，可供批量携带 phase=prepare 时整批拒绝", portal_workflow::availability as crate::spec::ScenarioFn),
        ("TC_3283", "supplier_portal", "success=false，code=PERMISSION_DENIED，使用门户 JWT 提交 sales_orders，提示门户仅支持本供应商批量任务", portal_workflow::data_tasks as crate::spec::ScenarioFn),
        ("TC_3284", "supplier_portal", "success=false，code=INVALID_REQUEST，有上传资格且版本匹配的新品草稿，表单只有文本项，提示需要文件", assets::portal_assets as crate::spec::ScenarioFn),
        ("TC_3285", "supplier_portal", "success=false，code=INVALID_REQUEST，有权修改的新品草稿，文件名和类型声明为 PDF 但字节为纯文本，拒绝并且申请无新增附件", assets::portal_assets as crate::spec::ScenarioFn),
        ("TC_3286", "supplier_portal", "success=true，成功上传后由同一账号用相同文件、版本和幂等键重放，data 文件 ID 与首次一致，草稿文件关联只出现一次", assets::portal_assets as crate::spec::ScenarioFn),
        ("TC_3287", "supplier_portal", "success=false，code=INVALID_REQUEST，请求同时含申请和供给来源，提示从单一来源下载，响应为 JSON 错误", assets::portal_assets as crate::spec::ScenarioFn),
        ("TC_3288", "supplier_portal", "success=false，code=NOT_FOUND，使用自己的有效新品申请和其他申请的测试附件，data=null", assets::portal_assets as crate::spec::ScenarioFn),
        ("TC_1468", "supplier_portal_admin", "success=true，返回该供应商具名门户账号和账号、绑定双版本。响应不含密码", portal::accounts as crate::spec::ScenarioFn),
        ("TC_1469", "supplier_portal_admin", "success=false，code=QUERY_INVALID，supplier_id 为必填查询参数", portal::required_supplier as crate::spec::ScenarioFn),
        ("TC_1470", "supplier_portal_admin", "success=true，返回 data.account_id、role=maintainer、active=true 及双版本。该账号可登录门户", portal::accounts as crate::spec::ScenarioFn),
        ("TC_1471", "supplier_portal_admin", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.role 有字段提示", portal::accounts as crate::spec::ScenarioFn),
        ("TC_1472", "supplier_portal_admin", "success=true，预置账号与绑定版本均为 1。data.active=false，原会话重验失效", portal::accounts as crate::spec::ScenarioFn),
        ("TC_1473", "supplier_portal_admin", "success=true，返回该供应商的 SKU 定向开放记录和当前版本", portal::accounts as crate::spec::ScenarioFn),
        ("TC_1474", "supplier_portal_admin", "success=true，预置启用 SKU 和供应商。返回生效授权，供应商门户目录可查看该 SKU", portal_workflow::grants as crate::spec::ScenarioFn),
        ("TC_1475", "supplier_portal_admin", "success=true，返回当前后台用户有权查看的该供应商申请分页", portal::accounts as crate::spec::ScenarioFn),
        ("TC_1476", "supplier_portal_admin", "success=true，返回申请的原始提报、已冻结事实、当前任务及授权范围内的详情", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_1478", "supplier_portal_admin", "success=true，返回该供给关联的授权影响投影及分页信息", portal_workflow::admin_read_models as crate::spec::ScenarioFn),
        ("TC_1479", "supplier_portal_admin", "使用当前具备专项审核资格的账号和原稿的有效 PDF 附件。响应体为文件字节且禁止缓存与嗅探", assets::admin_review_asset as crate::spec::ScenarioFn),
        ("TC_1481", "supplier_portal_admin", "success=true，预置已有待审新品申请。返回可读候选及核对所需冻结版本", portal_workflow::admin_read_models as crate::spec::ScenarioFn),
        ("TC_3320", "supplier_portal_admin", "success=false，code=BUSINESS_RULE_BLOCKED，现有供应商有效，目标 SKU 已停用，提示停用资料不能开放报价", portal_workflow::admin_read_models as crate::spec::ScenarioFn),
        ("TC_3321", "supplier_portal_admin", "success=false，code=NOT_FOUND，使用具有专项查询权限但该供给/申请不在对象范围的后台账号，返回无权查看通用结果", portal_workflow::admin_read_models as crate::spec::ScenarioFn),
        ("TC_1477", "supplier_portal_admin", "按 TC_1450 提交条款申请后，由待办当前指定的采购审核人读取当前申请和开放待办，按 JSON 整数提交两者版本。success=true，申请状态为 RETURNED，保留提交快照并记录退回说明，审核待办关闭，未生成正式供给条款修订", portal_workflow::application as crate::spec::ScenarioFn),
        ("TC_1480", "supplier_portal_admin", "success=true，data 返回具备审核和字典读取权限的单位候选", portal::dictionary as crate::spec::ScenarioFn),
        ("TC_3316", "supplier_portal_admin", "success=false，code=INVALID_REQUEST，供应商范围有效，提示状态筛选应为启用或停用", portal::accounts as crate::spec::ScenarioFn),
        ("TC_3317", "supplier_portal_admin", "success=true，使用同一账号、资料与幂等键重放，返回原 account_id，列表只有一份对应绑定", portal::accounts as crate::spec::ScenarioFn),
        ("TC_3318", "supplier_portal_admin", "success=false，code=CONFLICT，账号处于版本 1 但绑定版本大于 1，返回冲突，无岗位或启停变更", portal_workflow::independent_binding_version as crate::spec::ScenarioFn),
        ("TC_3319", "supplier_portal_admin", "success=true，预置现有启用授权版本 1，撤销后同一供应商门户目录不再交付该报价对象", portal_workflow::grants as crate::spec::ScenarioFn),
        ("TC_3322", "supplier_portal_admin", "success=true，预置提交后申请版本 2、待办版本 1、现有供给冻结版本及原提交人资格有效，审核人有供给修订权限。返回已生效申请、正式供给新修订和任务结果", portal_workflow::application as crate::spec::ScenarioFn),
    ]
    .into_iter()
    .map(|(id, module, expected_contract, handler)| RegisteredCase { id, module, expected_contract, handler: CaseHandler::Scenario(handler) })
    .chain(integration_ops::cases())
    .collect()
}
