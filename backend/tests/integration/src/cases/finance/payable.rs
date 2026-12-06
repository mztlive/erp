use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, RegisteredCase, expect_field};

use super::{data, doc_request, expected_error, field_error, nonempty, scenario};

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(id, contract)| scenario("payable", id, contract, validate_payable)).collect()
}

fn validate_payable(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let vars = [
        ("payable_account_id", ABSENT_FIXTURE_ID),
        ("payment_work_item_id", ABSENT_FIXTURE_ID),
        ("task_version", "1"),
        ("bank_account_id", ABSENT_FIXTURE_ID),
        ("purchase_order_id", ABSENT_FIXTURE_ID),
        ("purchase_order_revision_id", ABSENT_FIXTURE_ID),
        ("supplier_id", ABSENT_FIXTURE_ID),
        ("invoice_no", "ERP-IT-EMPTY-ALLOCATIONS"),
        ("idempotency_key", "erp-it-empty-invoice-allocations"),
    ];
    let response = doc_request(session, case, &admin, &vars)?;
    match case.id.as_str() {
        "TC_735" | "TC_741" => {
            expected_error(&response, "CONFLICT")?;
            let expected = if case.id == "TC_735" {
                "旧采购应付直付入口已停止"
            } else {
                "从已批准付款申请登记付款"
            };
            if !nonempty(&response, "errorMessage")?.contains(expected) {
                return Err(format!(
                    "expected legacy payment migration guidance {expected:?}, got {response}"
                )
                .into());
            }
            expect_field(&response, "data", &Value::Null)?;
            let payments = data(session, &admin, "GET", "/admin/supplier-payments", None)?;
            expect_field(&payments, "total", &json!(0))
        },
        "TC_748" => {
            expected_error(&response, "NOT_FOUND")?;
            expect_field(&response, "data", &Value::Null)
        },
        "TC_749" => {
            expected_error(&response, "INVALID_REQUEST")?;
            let source_sequence = nonempty(&response["fieldErrors"], "source_sequence")?;
            if !source_sequence.contains("从 1 开始") {
                return Err(
                    format!("expected the source sequence to start at 1, got {source_sequence}").into()
                );
            }
            let accounts = data(session, &admin, "GET", "/admin/payable-accounts", None)?;
            expect_field(&accounts, "total", &json!(0))
        },
        "TC_750" => {
            expected_error(&response, "INVALID_REQUEST")?;
            field_error(&response, "allocations")?;
            let invoices = data(session, &admin, "GET", "/admin/invoices?invoice_direction=purchase", None)?;
            expect_field(&invoices, "total", &json!(0))
        },
        _ => Err(format!("unrecognized payable validation test {}", case.id).into()),
    }
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_735", "code=CONFLICT，errorMessage 提示旧采购应付直付入口已停止，data=null"),
    ("TC_741", "code=CONFLICT，errorMessage 提示从已批准付款申请登记付款，无付款及回单写入"),
    ("TC_748", "success=false，code=NOT_FOUND，data=null"),
    (
        "TC_749",
        "success=false，code=INVALID_REQUEST，fieldErrors.source_sequence 指明来源内序号必须从 1 开始",
    ),
    ("TC_750", "success=false，code=INVALID_REQUEST，fieldErrors.allocations 提示至少一条分配，无发票登记"),
];
