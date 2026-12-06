//! Customer refund and receipt-reversal scenarios using real posted receipts.

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::commerce::fixtures::SalesFixture;
use super::finance::receipt_fixtures::ReceiptFixture;
use super::operations_input::{data, exercise, failure, render};

const REFUNDS: &str = "/admin/customer-refunds";
const REVERSALS: &str = "/admin/receipt-reversals";
const REFUND_NO: &str = "IT-FROM-RECEIPT-REFUND";
const REVERSAL_NO: &str = "IT-FROM-RECEIPT-REVERSAL";
const REASON: &str = "款项核对后调整";

pub fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, expected_contract)| RegisteredCase {
            module: "returns",
            id,
            expected_contract,
            handler: CaseHandler::Scenario(run),
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Kind {
    Refund,
    Reversal,
}

impl Kind {
    fn path(self) -> &'static str {
        match self {
            Self::Refund => REFUNDS,
            Self::Reversal => REVERSALS,
        }
    }

    fn document(self) -> &'static str {
        match self {
            Self::Refund => "customer_refund",
            Self::Reversal => "receipt_reversal",
        }
    }

    fn number_field(self) -> &'static str {
        match self {
            Self::Refund => "refund_no",
            Self::Reversal => "reversal_no",
        }
    }

    fn number(self) -> &'static str {
        match self {
            Self::Refund => REFUND_NO,
            Self::Reversal => REVERSAL_NO,
        }
    }

    fn receipt_field(self) -> &'static str {
        match self {
            Self::Refund => "original_receipt_id",
            Self::Reversal => "original_customer_receipt_id",
        }
    }
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let kind = if case.url.starts_with(REFUNDS) { Kind::Refund } else { Kind::Reversal };
    let sales =
        SalesFixture::new(session).map_err(|e| format!("CSV_BLOCKED sales fixture for receipt: {e}"))?;
    let sale = sales
        .create_effective("IT-RECEIPT-RETURN-SALE", 1)
        .map_err(|e| format!("CSV_BLOCKED effective sale required for receipt: {e}"))?;
    let receipts = ReceiptFixture::for_sale(session, &sales.base.token, &sale)
        .map_err(|e| format!("CSV_BLOCKED receipt fixture setup: {e}"))?;
    let receipt = receipts
        .posted("IT-RETURN-PAID", "10.00", "it-return-receipt")
        .map_err(|e| format!("CSV_BLOCKED posted original receipt prerequisite: {e}"))?;
    let (reviewer, _) = sales.base.provision(
        "it-reverse-reviewer",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "customer_refund:detail",
            "receipt_reversal:detail",
            "receivable_account:detail",
        ],
    )?;
    sales.base.publish_approval(kind.document(), &reviewer)?;
    let fixture = ReturnFixture {
        sales: &sales,
        receipt_id: text(&receipt, "id")?,
        customer_id: &receipts.customer_id,
        reviewer: &reviewer,
        kind,
    };
    let fields = fixture.fields();
    if matches!(case.id.as_str(), "TC_998" | "TC_1000" | "TC_1016" | "TC_1018") {
        let body = exercise(case, session, fixture.token(), &fields)?;
        expect_field(&body, "success", &json!(true))?;
        let actual = &body["data"];
        let mode = if case.url.ends_with("/commit") { "IN_APPROVAL" } else { "draft" };
        fixture.same_source(actual, mode)?;
        expect_field(actual, "amount", &json!("1.00"))?;
        let read = fixture.detail(text(actual, "id")?)?;
        fixture.same_source(&read, mode)?;
        if mode == "draft" {
            expect_field(&read, kind.number_field(), &json!(kind.number()))?;
        }
        return Ok(());
    }
    let draft = fixture.draft()?;
    let id = text(&draft, "id")?;
    let mut fields = fields.to_vec();
    fields.extend([("customer_refund_id", id), ("receipt_reversal_id", id)]);

    match case.id.as_str() {
        "TC_996" => {
            let body = exercise(case, session, fixture.token(), &fields)?;
            expect_field(&body, "success", &json!(true))?;
            let page = &body["data"];
            expect_field(page, "total", &json!(1))?;
            let row = only(page, "items")?;
            expect_field(row, "id", &json!(id))?;
            expect_field(row, "customer_id", &json!(fixture.customer_id))?;
            let other = sales.base.request(
                "POST",
                "/admin/customer-profiles",
                Some(&json!({
                    "idempotency_key":"it-refund-other-customer",
                    "legal_name":"退款结果对照客户","default_payment_term_id":"POSTPAY_NET15",
                    "effective_from":"2024-01-01","change_reason":"退款列表筛选夹具",
                })),
            )?;
            let empty = fixture.get(&format!("{REFUNDS}?customer_id={}", text(&other, "customer_id")?))?;
            expect_field(&empty, "items", &json!([]))
        },
        "TC_1002" | "TC_1020" => {
            let response = exercise(case, session, fixture.token(), &fields)?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(id))?;
            fixture.same_source(&response["data"], "draft")
        },
        "TC_1003" | "TC_1021" => {
            let response = output(case, &fixture, &fields, "expected_version", &draft["version"])?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(id))?;
            fixture.same_source(&fixture.detail(id)?, "IN_APPROVAL")
        },
        "TC_1005" | "TC_1023" => {
            let submitted = fixture.send(
                "POST",
                &format!("{}/{id}/submit", kind.path()),
                &json!({
                    "expected_version":draft["version"],"idempotency_key":"it-start-payment-return"
                }),
            )?;
            let open = fixture.approval_instance(id)?;
            expect_field(&open, "status", &json!("RUNNING"))?;
            let response = output(case, &fixture, &fields, "expected_version", &submitted["version"])?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(id))?;
            fixture.same_source(&fixture.detail(id)?, "draft")?;
            let approval =
                fixture.get(&format!("/admin/approval-instances/{}", text(&open, "instance_id")?))?;
            expect_field(&approval, "status", &json!("CANCELLED"))
        },
        "TC_1034" | "TC_1038" => {
            let response = output(case, &fixture, &fields, "version", &draft["version"])?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(id))?;
            let saved = fixture.detail(id)?;
            fixture.same_source(&saved, "draft")?;
            expect_field(&saved, "reason_text", &json!("更新办理依据"))?;
            expect_field(&saved, "amount", &json!("1.00"))?;
            if saved["version"] == draft["version"] {
                return Err("draft edit did not advance its version".into());
            }
            Ok(())
        },
        "TC_2791" | "TC_2792" => {
            let before = if case.id == "TC_2791" {
                fixture.send(
                    "PUT",
                    &format!("{}/{id}", kind.path()),
                    &json!({
                        "version":draft["version"],"amount":"2.00","reason_text":"先提交的退款理由"
                    }),
                )?;
                fixture.detail(id)?
            } else {
                fixture.detail(id)?
            };
            let response = exercise(case, session, fixture.token(), &fields)?;
            failure(&response, if case.id == "TC_2791" { "CONFLICT" } else { "INVALID_REQUEST" })?;
            let after = fixture.detail(id)?;
            for key in ["version", "amount", "reason_text", "status"] {
                expect_field(&after, key, &before[key])?;
            }
            Ok(())
        },
        _ => unreachable!(),
    }
}

struct ReturnFixture<'a, 's> {
    sales: &'a SalesFixture<'s>,
    receipt_id: &'a str,
    customer_id: &'a str,
    reviewer: &'a str,
    kind: Kind,
}

impl ReturnFixture<'_, '_> {
    fn token(&self) -> &str {
        &self.sales.base.token
    }

    fn fields(&self) -> [(&str, &str); 7] {
        [
            ("customer_receipt_id", self.receipt_id),
            ("customer_id", self.customer_id),
            ("refund_no", REFUND_NO),
            ("reversal_no", REVERSAL_NO),
            ("finance_operator_id", &self.sales.base.account),
            ("finance_reviewer_id", self.reviewer),
            ("idempotency_key", "it-payment-return-request"),
        ]
    }

    fn send(&self, method: &str, path: &str, payload: &Value) -> Result<Value> {
        self.sales.base.request(method, path, Some(payload))
    }

    fn get(&self, path: &str) -> Result<Value> {
        data(self.sales.base.session, self.token(), path)
    }

    fn draft(&self) -> Result<Value> {
        let mut payload = json!({
            "reason_text":REASON,"amount":"2.00","handled_by":self.sales.base.account,
            "reviewed_by":self.reviewer,"occurred_at":1795132800_u64,
        });
        payload[self.kind.number_field()] = json!(self.kind.number());
        payload[self.kind.receipt_field()] = json!(self.receipt_id);
        if matches!(self.kind, Kind::Refund) {
            payload["customer_id"] = json!(self.customer_id);
        }
        self.send("POST", self.kind.path(), &payload)
            .map_err(|e| format!("CSV_BLOCKED draft prerequisite failed: {e}").into())
    }

    fn detail(&self, id: &str) -> Result<Value> {
        self.get(&format!("{}/{id}", self.kind.path()))
    }

    fn same_source(&self, view: &Value, status: &str) -> Result<()> {
        expect_field(view, self.kind.receipt_field(), &json!(self.receipt_id))?;
        expect_field(view, "status", &json!(status))
    }

    fn approval_instance(&self, id: &str) -> Result<Value> {
        let response = self.get(&format!(
            "/admin/approval-instances?view=started&document_type={}&q={}&limit=20",
            self.kind.document(),
            self.kind.number()
        ))?;
        let row = only(&response, "items")?;
        expect_field(row, "document_id", &json!(id))?;
        Ok(row.clone())
    }
}

fn output(
    case: &Case,
    fixture: &ReturnFixture<'_, '_>,
    fields: &[(&str, &str)],
    version_key: &str,
    version: &Value,
) -> Result<Value> {
    let path = render(&case.url, fields)?;
    let mut payload: Value = serde_json::from_str(&render(&case.payload, fields)?)?;
    payload[version_key] = version.clone();
    fixture.sales.base.session.request(
        &case.method,
        &path,
        Some(fixture.token()),
        Some(&payload),
        case.expected_status,
    )
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("missing nonempty {key}: {value}").into())
}

fn only<'a>(value: &'a Value, key: &str) -> Result<&'a Value> {
    match value[key].as_array().map(Vec::as_slice) {
        Some([row]) => Ok(row),
        _ => Err(format!("expected one {key} row: {value}").into()),
    }
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_996", "success=true，data.items 仅含该客户的可见客户退款"),
    (
        "TC_998",
        "success=true，以已过账原回款且可退余额至少 1.00 的样本执行，data 返回关联原回款的退款和办理状态",
    ),
    ("TC_1000", "success=true，以具备退款来源、经办与复核样本执行，data 返回新退款单号和金额"),
    ("TC_1002", "success=true，data 返回指定退款及原回款关系"),
    (
        "TC_1003",
        "success=true，以当前版本及可退余额足够的退款草稿执行，data 返回办理后的同一退款。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_1005",
        "success=true，以可撤回的审批中退款执行，data 为原退款，回查审批撤回。数值版本取对应测试数据的当前值",
    ),
    ("TC_1016", "success=true，以已过账且可冲销的原回款执行，data 返回新冲正单及原回款 ID"),
    ("TC_1018", "success=true，以具备冲销余额的原回款执行，data 返回原回款对应冲正记录和办理状态"),
    ("TC_1020", "success=true，data 返回指定冲正单及原回款关联"),
    (
        "TC_1021",
        "success=true，以当前版本和可冲销余额足够的草稿执行，data 为原冲正单和办理状态。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_1023",
        "success=true，以可撤回的审批中冲正单执行，data 返回同一冲正单，回查审批撤回。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_1034",
        "success=true，以版本匹配且可修改的草稿执行，data 返回更新后的退款和原因。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_1038",
        "success=true，以版本正确的可修改冲正草稿执行，data 返回更新后的原因。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_2791",
        "当前草稿为版本 2，使用合法更改携带版本 1。success=false，code=CONFLICT，原退款金额、原因和版本保持",
    ),
    (
        "TC_2792",
        "使用可编辑的回款冲正草稿和正确版本。success=false，code=INVALID_REQUEST，原金额和审批状态保持",
    ),
];
