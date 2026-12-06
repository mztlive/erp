use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, expect_field};

use super::{create_supplier, data, doc_request, expected_error, field_error, nonempty, scenario};

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, contract)| scenario("supplier_settlement", id, contract, validate_settlement))
        .collect()
}

fn validate_settlement(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    if case.id == "TC_1484" {
        let response = doc_request(session, case, &admin, &[])?;
        expected_error(&response, "QUERY_INVALID")?;
        nonempty(&response, "errorMessage")?;
        return Ok(());
    }
    let supplier = create_supplier(session, &admin, "settlement")?;
    let vars = [
        ("operation_id", "erp-it-settlement-request"),
        ("operation_key", "erp-it-settlement-key"),
        ("supplier_id", &supplier),
        ("settlement_period_start", "2026-11-01"),
        ("settlement_period_end", "2026-11-30"),
    ];
    let response = doc_request(session, case, &admin, &vars)?;
    match case.id.as_str() {
        "TC_1486" => {
            expected_error(&response, "REQUEST_FIELD_INVALID")?;
            field_error(&response, "action")?;
            let statements = data(
                session,
                &admin,
                "GET",
                &format!("/admin/supplier-settlement-statements?supplier_id={supplier}"),
                None,
            )?;
            expect_field(&statements, "items", &json!([]))
        },
        "TC_1491" => expected_error(&response, "QUERY_INVALID"),
        "TC_3339" => {
            expected_error(&response, "NOT_FOUND")?;
            expect_field(&response, "data", &Value::Null)
        },
        "TC_3335" | "TC_3336" | "TC_3337" => {
            expected_error(
                &response,
                if case.id == "TC_3337" { "BUSINESS_RULE_BLOCKED" } else { "INVALID_REQUEST" },
            )?;
            let message = nonempty(&response, "errorMessage")?;
            let phrase = match case.id.as_str() {
                "TC_3335" => "新建",
                "TC_3336" => "结束",
                _ => "来源",
            };
            if !message.contains(phrase) {
                return Err(format!("expected settlement error mentioning {phrase}: {message}").into());
            }
            let statements = data(
                session,
                &admin,
                "GET",
                &format!("/admin/supplier-settlement-statements?supplier_id={supplier}"),
                None,
            )?;
            expect_field(&statements, "items", &json!([]))
        },
        _ => Err(format!("unrecognized supplier settlement test {}", case.id).into()),
    }
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_1484", "success=false，code=QUERY_INVALID，提示查询参数错误"),
    ("TC_1486", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.action 有字段提示"),
    ("TC_1491", "success=false，code=QUERY_INVALID，缺少期间参数"),
    ("TC_3339", "success=false，code=NOT_FOUND，使用已授权供应商和从未录入来源的结算期间"),
    ("TC_3335", "success=false，code=INVALID_REQUEST，类型合法但动作是 REFRESH，提示通过新建入口办理草稿"),
    ("TC_3336", "success=false，code=INVALID_REQUEST，日期格式有效但先后顺序颠倒，未生成结算单"),
    (
        "TC_3337",
        "success=false，code=BUSINESS_RULE_BLOCKED，预置有权操作的供应商但指定期间没有完整对账来源，提示先补充来源",
    ),
];
