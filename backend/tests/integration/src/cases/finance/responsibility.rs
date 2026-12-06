use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, RegisteredCase, expect_field};

use super::{
    array, create_supplier, data, doc_request, expected_error, field_error, nonempty, provision_account,
    scenario,
};

const RULES: &str = "/admin/finance-responsibility-rules";
const PAYER_PERMISSIONS: &[&str] = &["purchase_payment_request:detail", "purchase_payment_request:pay"];
const INVOICE_PERMISSIONS: &[&str] = &[
    "receivable_account:list",
    "receivable_account:detail",
    "invoice:list",
    "invoice:detail",
    "invoice:create",
    "invoice:post",
    "sales_invoice_request:list",
    "sales_invoice_request:detail",
];

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, contract)| scenario("finance_responsibility", id, contract, finance_rule))
        .collect()
}

fn finance_rule(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    match case.id.as_str() {
        "TC_512" | "TC_519" => {
            provision_account(session, &admin, "unqualified-finance", &["work_item:manage"])?;
            let viewer = session.login("unqualified-finance", session.admin_password())?;
            let response = doc_request(session, case, &viewer, &[])?;
            expected_error(&response, "PERMISSION_DENIED")?;
            return expect_field(&response, "data", &Value::Null);
        },
        "TC_514" => {
            let response = doc_request(session, case, &admin, &[])?;
            expected_error(&response, "INVALID_REQUEST")?;
            return field_error(&response, "owner_user_ids");
        },
        _ => {},
    }

    let payer_one = provision_account(session, &admin, "finance-payer-1", PAYER_PERMISSIONS)?;
    let payer_two = provision_account(session, &admin, "finance-payer-2", PAYER_PERMISSIONS)?;
    let payers = json!([payer_one, payer_two]);
    let mut vars = vec![
        ("payer_one_user_id", payer_one.as_str()),
        ("payer_two_user_id", payer_two.as_str()),
        ("missing_finance_rule_id", ABSENT_FIXTURE_ID),
    ];

    let default_rule = json!({
        "operation": "SUPPLIER_PAYMENT", "scope": "DEFAULT",
        "owner_user_ids": payers, "strategy": "ROUND_ROBIN", "status": "active",
    });
    let mut expected_rules = Vec::new();
    let mut original = Value::Null;
    if matches!(
        case.id.as_str(),
        "TC_511" | "TC_516" | "TC_517" | "TC_2212" | "TC_2218" | "TC_2219" | "TC_2220"
    ) {
        let mut setup = default_rule;
        if case.id == "TC_2220" {
            setup["status"] = json!("disabled");
        }
        original = data(session, &admin, "POST", RULES, Some(&setup))?;
        expect_field(&original, "version", &json!(1))?;
        if case.id == "TC_517" {
            let id = nonempty(&original, "id")?;
            setup["version"] = json!(1);
            setup["owner_user_ids"] = json!([payer_two, payer_one]);
            original = data(session, &admin, "PUT", &format!("{RULES}/{id}"), Some(&setup))?;
            expect_field(&original, "version", &json!(2))?;
        }
        expected_rules.push(original.clone());
    }
    let rule_id = original["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID);
    vars.push(("finance_rule_id", rule_id));

    if matches!(case.id.as_str(), "TC_2219" | "TC_2220") {
        data(
            session,
            &admin,
            "PUT",
            &format!("/admin/admins/{payer_one}"),
            Some(&json!({"status":"suspended"})),
        )?;
    }

    let supplier_id = if matches!(case.id.as_str(), "TC_2212" | "TC_2214" | "TC_2215") {
        let supplier = create_supplier(session, &admin, "rules")?;
        if case.id == "TC_2215" {
            data(session, &admin, "DELETE", &format!("/admin/suppliers/{supplier}"), None)?;
        }
        supplier
    } else {
        String::new()
    };
    vars.push(("supplier_id", &supplier_id));

    let invoice_owner = if matches!(case.id.as_str(), "TC_518" | "TC_2217") {
        provision_account(session, &admin, "finance-invoice", INVOICE_PERMISSIONS)?
    } else {
        String::new()
    };
    vars.push(("invoice_only_user_id", &invoice_owner));

    let response = doc_request(session, case, &admin, &vars)?;
    let payload = &response["data"];
    match case.id.as_str() {
        "TC_511" => {
            expect_field(&response, "success", &json!(true))?;
            return expect_field(&response, "data", &json!([original]));
        },
        "TC_513" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(payload, "owner_user_ids", &payers)?;
            expect_field(payload, "strategy", &json!("ROUND_ROBIN"))?;
            expect_field(payload, "status", &json!("active"))?;
            expected_rules.push(payload.clone());
        },
        "TC_515" => {
            expected_error(&response, "REQUEST_FIELD_INVALID")?;
            field_error(&response, "strategy")?;
        },
        "TC_516" | "TC_2219" => {
            let (owners, status) = if case.id == "TC_516" {
                (json!([payer_two, payer_one]), "active")
            } else {
                (payers, "disabled")
            };
            expect_field(&response, "success", &json!(true))?;
            expect_field(payload, "id", &json!(rule_id))?;
            expect_field(payload, "version", &json!(2))?;
            expect_field(payload, "owner_user_ids", &owners)?;
            expect_field(payload, "status", &json!(status))?;
            expected_rules[0] = payload.clone();
        },
        "TC_517" | "TC_2218" => expected_error(&response, "CONFLICT")?,
        "TC_518" => {
            expect_field(&response, "success", &json!(true))?;
            let options = array(payload, "finance owner options")?;
            for (id, payment, invoice) in
                [(&payer_one, true, false), (&payer_two, true, false), (&invoice_owner, false, true)]
            {
                let option = options
                    .iter()
                    .find(|option| option["user_id"] == *id)
                    .ok_or_else(|| format!("owner option missing for {id}"))?;
                expect_field(option, "supplier_payment_eligible", &json!(payment))?;
                expect_field(option, "sales_invoice_eligible", &json!(invoice))?;
            }
            return Ok(());
        },
        "TC_2212" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(payload, "scope", &json!("COUNTERPARTY"))?;
            expect_field(payload, "counterparty_id", &json!(supplier_id))?;
            expected_rules.push(payload.clone());
        },
        "TC_2213" | "TC_2214" | "TC_2215" | "TC_2216" => {
            expected_error(&response, "INVALID_REQUEST")?;
            let message = nonempty(&response, "errorMessage")?;
            let phrase = match case.id.as_str() {
                "TC_2213" => "选择",
                "TC_2214" => "往来方",
                "TC_2215" => "供应商",
                _ => "重复",
            };
            if !message.contains(phrase) {
                return Err(format!("error does not describe {phrase}: {message}").into());
            }
            if case.id == "TC_2215" && !message.contains("选择") {
                return Err(
                    format!("error does not direct the operator to choose a supplier: {message}").into()
                );
            }
        },
        "TC_2217" | "TC_2220" => {
            expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
            let message = nonempty(&response, "errorMessage")?;
            if case.id == "TC_2217" && !message.contains("付款") {
                return Err(format!("error does not describe payment eligibility: {message}").into());
            }
        },
        "TC_2221" => {
            expected_error(&response, "NOT_FOUND")?;
            expect_field(&response, "data", &Value::Null)?;
        },
        _ => return Err(format!("unrecognized finance responsibility test {}", case.id).into()),
    }

    let rules = data(session, &admin, "GET", RULES, None)?;
    let rules = array(&rules, "finance responsibility rules")?;
    if rules.len() != expected_rules.len() || !expected_rules.iter().all(|expected| rules.contains(expected))
    {
        return Err(format!("expected stored rules {expected_rules:?}, got {rules:?}").into());
    }
    Ok(())
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_511", "success=true，status=200，data 为现有规则数组，规则包含操作、作用范围、负责人池、策略及版本"),
    ("TC_512", "code=PERMISSION_DENIED，data=null"),
    (
        "TC_513",
        "success=true，status=200，前置为此操作无冲突规则且负责人均具备付款资格，data.owner_user_ids 保留配置顺序，strategy=ROUND_ROBIN，status=active",
    ),
    ("TC_514", "code=INVALID_REQUEST，fieldErrors.owner_user_ids 非空"),
    ("TC_515", "code=REQUEST_FIELD_INVALID，fieldErrors.strategy 非空"),
    ("TC_516", "success=true，status=200，前置为该规则版本 1 且人员有资格，返回新版本及更新后的负责人顺序"),
    ("TC_517", "前置为该规则版本大于 1，code=CONFLICT，原有规则保持原值"),
    (
        "TC_518",
        "success=true，status=200，返回有效候选账号，每项含 user_id、supplier_payment_eligible、sales_invoice_eligible，覆盖付款和开票资格可不同的账号",
    ),
    ("TC_519", "code=PERMISSION_DENIED，data=null"),
    (
        "TC_2212",
        "前置为供应商启用、负责人均有资格且已配置默认规则，data.scope=COUNTERPARTY，counterparty_id 匹配，两层级规则均独立保留",
    ),
    ("TC_2213", "code=INVALID_REQUEST，提示选择对应往来方，规则未保存"),
    ("TC_2214", "code=INVALID_REQUEST，提示默认规则不允许指定往来方"),
    ("TC_2215", "前置为 supplier_id 对应已停用的真实供应商，code=INVALID_REQUEST，提示选择有效供应商"),
    ("TC_2216", "code=INVALID_REQUEST，提示负责人重复，无规则写入"),
    ("TC_2217", "前置为该账号有效且只有销项开票资格，code=BUSINESS_RULE_BLOCKED，提示缺少付款办理资格"),
    ("TC_2218", "前置为已存在相同操作和范围的启用默认规则，code=CONFLICT，只保留原启用规则"),
    (
        "TC_2219",
        "前置为版本 1 的已启用规则原有负责人失效，回传不变的操作、范围、往来方和原有人员池，新的状态为 disabled 且版本增加",
    ),
    (
        "TC_2220",
        "前置为当前版本为 1 的停用规则且至少有一名原配置负责人失效，code=BUSINESS_RULE_BLOCKED，规则仍为 disabled",
    ),
    ("TC_2221", "前置为有规则更新权限，code=NOT_FOUND，data=null"),
];
