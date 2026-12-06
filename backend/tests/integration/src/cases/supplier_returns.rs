use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::commerce::fixtures::{CommerceFixture, SalesFixture};
use super::finance::payment_execution::Payment;
use super::finance::physical_purchase::PhysicalSourcing;
use super::finance::purchase_fixtures::{decision_body, open_approval_task};
use super::fulfillment::receipts::ReceiptPurchase;
use super::operations_input::{check_message, data, exercise, failure, render};
use super::purchase_returns::prepare_returnable_stock;

const REFUNDS: &str = "/admin/supplier-refunds";
const REVERSALS: &str = "/admin/payment-reversals";
const DECISIONS: &str = "/admin/approval-decisions";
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
struct Document {
    path: &'static str,
    kind: &'static str,
    original: &'static str,
    number: &'static str,
}

const REFUND: Document =
    Document { path: REFUNDS, kind: "supplier_refund", original: "original_payment_id", number: "refund_no" };
const REVERSAL: Document = Document {
    path: REVERSALS,
    kind: "payment_reversal",
    original: "original_supplier_payment_id",
    number: "reversal_no",
};

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let document = if case.url.starts_with(REFUNDS) { REFUND } else { REVERSAL };
    let separation = matches!(case.id.as_str(), "TC_3458" | "TC_3459" | "TC_3460");
    let amount = if separation { "10.00" } else { "1.00" };
    let sales = SalesFixture::new(session)
        .map_err(|error| format!("CSV_BLOCKED supplier-payment sales fixture: {error}"))?;
    let sale = sales.create_effective("IT-SUPPLIER-REFUND-SALE", 1).map_err(|error| {
        format!("CSV_BLOCKED effective sales prerequisite for approved purchase payment: {error}")
    })?;
    let client = &sales.base;
    let (payment, committed) = if case.id == "TC_1009" {
        paid_and_returned_purchase(&sales, &sale).map_err(|error| {
            format!("CSV_BLOCKED posted supplier payment and confirmed purchase return prerequisite: {error}")
        })?
    } else {
        let payment = Payment::approved(session, &client.token, &sale, amount, None).map_err(|error| {
            format!("CSV_BLOCKED approved supplier payment request prerequisite: {error}")
        })?;
        let committed = payment.post(&payment.command()).map_err(|error| {
            format!("CSV_BLOCKED allocated, posted supplier payment prerequisite: {error}")
        })?;
        (payment, committed)
    };
    let posted =
        client.request("GET", &format!("/admin/supplier-payments/{}", text(&committed, "id")?), None)?;
    let (reviewer_id, reviewer) = client.provision(
        "it-supplier-funds-review",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:list",
            "work_item:detail",
            "supplier_payment:detail",
            "supplier_refund:detail",
            "payment_reversal:detail",
            "payable_account:detail",
        ],
    )?;
    let final_approver = if case.id == "TC_3458" { &client.account } else { &reviewer_id };
    client.publish_approval(document.kind, final_approver)?;
    let fixture = PaidReturn { client, payment: &payment, posted, reviewer_id, reviewer, document };
    let fields = fixture.fields()?;
    if separation || matches!(case.id.as_str(), "TC_2793" | "TC_2794") {
        return approval_flow(case, &fixture, &fields);
    }
    if matches!(case.id.as_str(), "TC_1007" | "TC_1009" | "TC_1025" | "TC_1027") {
        let response = exercise(case, session, &client.token, &fields)?;
        expect_field(&response, "success", &json!(true))?;
        let view = &response["data"];
        let status = if case.url.ends_with("/commit") { "IN_APPROVAL" } else { "draft" };
        fixture.check(view, status)?;
        let saved = fixture.detail(text(view, "id")?)?;
        fixture.check(&saved, status)?;
        if case.id == "TC_1009" {
            expect_field(&saved, "source_purchase_order_id", &json!(payment.purchase_id))?;
            expect_field(&saved, "settlement_method", &json!("CASH_REFUND"))?;
        }
        return fixture.unchanged_payment();
    }

    let draft = fixture
        .draft()
        .map_err(|error| format!("CSV_BLOCKED existing supplier reversal/refund draft: {error}"))?;
    let id = text(&draft, "id")?;
    let mut fields = fields.to_vec();
    fields.extend([("supplier_refund_id", id), ("payment_reversal_id", id)]);
    if matches!(case.id.as_str(), "TC_1011" | "TC_1029") {
        let response = exercise(case, session, &client.token, &fields)?;
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response["data"], "id", &json!(id))?;
        return fixture.check(&response["data"], "draft");
    }

    let cancel = matches!(case.id.as_str(), "TC_1014" | "TC_1032");
    let instance = if cancel {
        fixture.submit(&draft)?;
        let detail = fixture.detail(id)?;
        let instance = &detail["approval"]["instance"];
        expect_field(instance, "status", &json!("RUNNING"))?;
        Some(text(instance, "id")?.to_owned())
    } else {
        None
    };
    let before = fixture.detail(id)?;
    let path = render(&case.url, &fields)?;
    let mut payload: Value = serde_json::from_str(&render(&case.payload, &fields)?)?;
    let key = if case.method == "PUT" { "version" } else { "expected_version" };
    payload[key] = before["version"].clone();
    let response =
        session.request(&case.method, &path, Some(&client.token), Some(&payload), case.expected_status)?;
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response["data"], "id", &json!(id))?;
    let after = fixture.detail(id)?;
    let status = if matches!(case.id.as_str(), "TC_1012" | "TC_1030") { "IN_APPROVAL" } else { "draft" };
    fixture.check(&after, status)?;
    if let Some(instance) = instance {
        let approval =
            fixture.client.request("GET", &format!("/admin/approval-instances/{instance}"), None)?;
        expect_field(&approval, "status", &json!("CANCELLED"))?;
    } else if case.method == "PUT" {
        expect_field(&after, "reason_text", &payload["reason_text"])?;
        if before["version"] == after["version"] {
            return Err("the draft modification did not advance its version".into());
        }
    } else {
        open_approval_task(session, &fixture.reviewer, document.kind, id)?;
    }
    fixture.unchanged_payment()
}

pub(super) fn paid_and_returned_purchase<'a>(
    sales: &'a SalesFixture<'a>,
    sale: &Value,
) -> Result<(Payment<'a>, Value)> {
    let source = PhysicalSourcing::for_sale(sales, sale)?;
    let pending = source.pending("it-source-refundable-purchase")?;
    pending.approve(&pending.decision("it-approve-refundable-purchase")?)?;
    let approved = pending.verify_approved("106.00")?;
    let payment = Payment::approved_for_purchase(
        &pending,
        &approved,
        "106.00",
        &["purchase_order:detail", "supplier_payment:list", "supplier_refund:submit"],
    )?;
    let committed = payment.post(&payment.command())?;
    let purchase = ReceiptPurchase {
        session: sales.base.session,
        base: sales.base.clone(),
        id: pending.purchase_id,
        line: text(&approved.order["lines"][0], "line_id")?.to_owned(),
        warehouse: source.warehouse_id,
        sku: text(&sales.sku, "id")?.to_owned(),
    };
    purchase.post(&purchase.draft()?)?;
    prepare_returnable_stock(&purchase)?;
    let returns = "/admin/purchase-return-orders";
    let kind = "purchase_return_order";
    let base = &purchase.base;
    let (approver_id, reviewer) = base.provision(
        "it-purchase-return-reviewer",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:list",
            "work_item:detail",
            "purchase_order:detail",
            "purchase_return_order:detail",
        ],
    )?;
    base.publish_approval(kind, &approver_id)?;
    let draft = purchase.request("POST", returns, &json!({
        "purchase_order_id":purchase.id,"return_mode":"company_warehouse_to_supplier",
        "lines":[{"purchase_order_revision_line_id":purchase.line,"return_quantity":"1","warehouse_id":purchase.warehouse}],
        "idempotency_key":"it-create-refundable-purchase-return",
    }))?;
    let id = text(&draft, "id")?;
    let path = format!("{returns}/{id}");
    let confirmation = "供应商确认收回集成退款商品";
    let confirmed = purchase.request(
        "PUT",
        &path,
        &json!({
            "expected_version":draft["version"],"supplier_confirmation":confirmation,
        }),
    )?;
    purchase.request(
        "POST",
        &format!("{path}/submit"),
        &json!({
            "expected_version":confirmed["version"],"idempotency_key":"it-submit-refundable-purchase-return",
        }),
    )?;
    let task = open_approval_task(purchase.session, &reviewer, kind, id)?;
    let decision = purchase.session.request(
        "POST",
        DECISIONS,
        Some(&reviewer),
        Some(&decision_body(&task, "it-approve-refundable-purchase-return")?),
        200,
    )?;
    expect_field(&decision["data"], "instance_status", &json!("APPROVED"))?;
    let pending_return = purchase.get(&path)?;
    let posted_return = purchase.request("POST", &format!("{path}/outbound"), &json!({
        "expected_version":pending_return["version"],"note":"已实际退回供应商", "idempotency_key":"it-send-refundable-purchase-return",
    }))?;
    expect_field(&posted_return, "supplier_confirmation", &json!(confirmation))?;
    if posted_return["debit_posted_at"].is_null() {
        return Err("the posted purchase return has no debit posting".into());
    }
    Ok((payment, committed))
}

pub(super) fn independent_supplier_refund(sales: &SalesFixture<'_>, sale: &Value) -> Result<String> {
    let (payment, posted) = paid_and_returned_purchase(sales, sale)?;
    let client = &sales.base;
    let (reviewer_id, reviewer) = client.provision(
        "it-reconciliation-refund-review",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:list",
            "work_item:detail",
            "supplier_payment:detail",
            "supplier_refund:detail",
            "payable_account:detail",
        ],
    )?;
    client.publish_approval(REFUND.kind, &reviewer_id)?;
    let fixture = PaidReturn { client, payment: &payment, posted, reviewer_id, reviewer, document: REFUND };
    let draft = fixture.draft()?;
    fixture.submit(&draft)?;
    let id = text(&draft, "id")?;
    let task = open_approval_task(client.session, &fixture.reviewer, REFUND.kind, id)?;
    expect_field(&task, "owner_user_id", &json!(fixture.reviewer_id))?;
    let decision = client.session.request(
        "POST",
        DECISIONS,
        Some(&fixture.reviewer),
        Some(&decision_body(&task, "it-reconciliation-refund-approval")?),
        200,
    )?;
    expect_field(&decision["data"], "instance_status", &json!("APPROVED"))?;
    let refund = fixture.detail(id)?;
    expect_field(&refund, "status", &json!("posted"))?;
    expect_field(&refund, "reviewed_by", &json!(fixture.reviewer_id))?;
    Ok(format!("supplier_refund:{id}"))
}

fn approval_flow(case: &Case, fixture: &PaidReturn<'_, '_>, fields: &[(&str, &str)]) -> Result<()> {
    let client = fixture.client;
    let payment_id = text(&fixture.posted, "id")?;
    let request_path = format!("/admin/purchase-payment-requests/{}", fixture.payment.id);
    let initial = client.request("GET", &request_path, None)?;
    let closed = case.id == "TC_2793";
    if closed {
        let closed_view = client.request("POST", &format!("{request_path}/close"), Some(&json!({
            "expected_version":initial["version"],"reason":"核对已付清授权后终止","idempotency_key":"it-close-paid-supplier-request",
        }))).map_err(|error| format!("CSV_BLOCKED explicitly closed paid request prerequisite: {error}"))?;
        expect_field(&closed_view, "status", &json!("closed"))?;
    }
    let before = client.request("GET", &request_path, None)?;
    if case.id == "TC_3458" {
        let response = exercise(case, client.session, &client.token, fields)?;
        expect_field(&response, "success", &json!(false))?;
        check_message(&response, "不得审批自己")?;
        let approvals = client.request(
            "GET",
            "/admin/approval-instances?view=started&document_type=payment_reversal&limit=20",
            None,
        )?;
        expect_field(&approvals, "total", &json!(0))?;
        return fixture.unchanged_payment();
    }
    let submitted = if matches!(case.id.as_str(), "TC_2793" | "TC_2794") {
        let response = exercise(case, client.session, &client.token, fields)?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        client.request("POST", &format!("{REVERSALS}/commit"), Some(&json!({
            "source_fact_id":payment_id,"amount":"1.00","reason":"重复付款需冲正","idempotency_key":"it-create-separated-payment-reversal",
        }))).map_err(|error| format!("CSV_BLOCKED pending reversal with distinct final reviewer: {error}"))?
    };
    let id = text(&submitted, "id")?;
    fixture.check(&submitted, "IN_APPROVAL")?;
    let task = open_approval_task(client.session, &fixture.reviewer, REVERSAL.kind, id)?;
    let key = "it-final-supplier-reversal-decision";
    let command = decision_body(&task, key)?;
    if case.id == "TC_3459" {
        let response = client.session.request(
            &case.method,
            DECISIONS,
            Some(&client.token),
            Some(&command),
            case.expected_status,
        )?;
        failure(&response, "PERMISSION_DENIED")?;
        let open = open_approval_task(client.session, &fixture.reviewer, REVERSAL.kind, id)?;
        expect_field(&open, "id", &task["id"])?;
        expect_field(&open, "owner_user_id", &json!(fixture.reviewer_id))?;
        fixture.check(&fixture.detail(id)?, "IN_APPROVAL")?;
        return fixture.unchanged_payment();
    }
    let response = client.session.request("POST", DECISIONS, Some(&fixture.reviewer), Some(&command), 200)?;
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response["data"], "instance_status", &json!("APPROVED"))?;
    fixture.check(&fixture.detail(id)?, "posted")?;
    let result = fixture.read_payment()?;
    let original_amount = text(&fixture.posted, "amount")?.parse::<f64>()?;
    money(&result, "effective_amount", original_amount - 1.0)?;
    money(&result, "allocated_total", original_amount - 1.0)?;
    expect_field(&result, "id", &json!(payment_id))?;
    let rows = result["allocations"].as_array().ok_or("supplier-payment readback omitted allocations")?;
    let reversed: Vec<_> = rows.iter().filter(|row| row["allocation_action"] == "reverse").collect();
    let [row] = reversed.as_slice() else {
        return Err("expected exactly one reversed supplier allocation".into());
    };
    money(row, "allocated_amount", 1.0)?;
    expect_field(row, "reverses_allocation_id", &fixture.posted["allocations"][0]["id"])?;
    if case.id == "TC_3460" {
        let replay =
            client.session.request("POST", DECISIONS, Some(&fixture.reviewer), Some(&command), 200)?;
        expect_field(&replay["data"], "instance_status", &json!("APPROVED"))?;
        same_payment(&result, &fixture.read_payment()?)?;
    } else {
        let after = client.request("GET", &request_path, None)?;
        let line = &after["lines"][0];
        money(line, "paid_amount", 0.0)?;
        if closed {
            expect_field(&after, "status", &json!("closed"))?;
            money(line, "closed_amount", 1.0)?;
            expect_field(&after, "work_item_id", &before["work_item_id"])?;
        } else {
            money(line, "requested_amount", 1.0)?;
            money(line, "closed_amount", 0.0)?;
            expect_field(&after, "status", &json!("approved"))?;
        }
    }
    Ok(())
}

struct PaidReturn<'a, 's> {
    client: &'a CommerceFixture<'s>,
    payment: &'a Payment<'s>,
    posted: Value,
    reviewer_id: String,
    reviewer: String,
    document: Document,
}

impl PaidReturn<'_, '_> {
    fn fields(&self) -> Result<[(&str, &str); 8]> {
        Ok([
            ("supplier_payment_id", text(&self.posted, "id")?),
            ("supplier_id", &self.payment.supplier_id),
            ("purchase_order_id", &self.payment.purchase_id),
            ("refund_no", "IT-REAL-SUPPLIER-REFUND"),
            ("reversal_no", "IT-REAL-PAYMENT-REVERSAL"),
            ("finance_operator_id", &self.client.account),
            ("finance_reviewer_id", &self.reviewer_id),
            ("idempotency_key", "it-supplier-funds-exercise"),
        ])
    }

    fn read_payment(&self) -> Result<Value> {
        data(
            self.client.session,
            &self.client.token,
            &format!("/admin/supplier-payments/{}", text(&self.posted, "id")?),
        )
    }

    fn unchanged_payment(&self) -> Result<()> {
        same_payment(&self.posted, &self.read_payment()?)
    }

    fn detail(&self, id: &str) -> Result<Value> {
        self.client.request("GET", &format!("{}/{id}", self.document.path), None)
    }

    fn draft(&self) -> Result<Value> {
        let mut payload = json!({"reason_text":REASON,"amount":"1.00","handled_by":self.client.account,
            "reviewed_by":self.reviewer_id,"occurred_at":1795132800_u64});
        payload[self.document.original] = self.posted["id"].clone();
        payload[self.document.number] = json!("IT-FUNDS-DRAFT");
        if self.document.kind == REFUND.kind {
            payload["supplier_id"] = json!(self.payment.supplier_id);
        }
        self.client.request("POST", self.document.path, Some(&payload))
    }

    fn submit(&self, draft: &Value) -> Result<()> {
        let id = text(draft, "id")?;
        let submitted = self.client.request(
            "POST",
            &format!("{}/{id}/submit", self.document.path),
            Some(&json!({
                "expected_version":draft["version"],"idempotency_key":"it-submit-supplier-funds-draft",
            })),
        )?;
        self.check(&submitted, "IN_APPROVAL")
    }

    fn check(&self, view: &Value, status: &str) -> Result<()> {
        expect_field(view, self.document.original, &self.posted["id"])?;
        expect_field(view, "status", &json!(status))?;
        if self.document.kind == REFUND.kind {
            expect_field(view, "supplier_id", &json!(self.payment.supplier_id))?;
        }
        money(view, "amount", 1.0)
    }
}

fn text<'a>(data: &'a Value, field: &str) -> Result<&'a str> {
    data[field]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("missing {field} in {data}").into())
}

fn money(data: &Value, field: &str, expected: f64) -> Result<()> {
    let actual: f64 = text(data, field)?.parse()?;
    if (actual - expected).abs() <= f64::EPSILON {
        return Ok(());
    }
    Err(format!("expected {field} to equal {expected}, got {actual}").into())
}

fn same_payment(before: &Value, after: &Value) -> Result<()> {
    for field in ["id", "amount", "effective_amount", "allocated_total", "allocations"] {
        expect_field(after, field, &before[field])?;
    }
    Ok(())
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_1007", "success=true，以供应商及有效原付款分录执行，data 返回退款申请及金额"),
    ("TC_1009", "success=true，以原付款有可退余额且具备办理权限执行，data 返回现金退款并关联原付款"),
    ("TC_1011", "success=true，data 返回指定供应商退款及退款来源"),
    (
        "TC_1012",
        "success=true，以可提交退款草稿和当前版本执行，data 返回原退款及办理状态。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_1014",
        "success=true，以可撤回的审批中供应商退款执行，data 返回原退款，回查审批撤回。数值版本取对应测试数据的当前值",
    ),
    ("TC_1025", "success=true，以已过账且可冲销的原付款执行，data 返回新冲正单及原付款 ID"),
    ("TC_1027", "success=true，以具备冲销余额的原付款执行，data 返回关联原付款冲正记录"),
    ("TC_1029", "success=true，data 返回指定冲正单和原付款"),
    (
        "TC_1030",
        "success=true，以可提交的当前版本冲正草稿执行，data 为原冲正单及办理状态。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_1032",
        "success=true，以可撤回的审批中付款冲正执行，data 为原冲正单，回查审批撤回。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_1036",
        "success=true，以版本匹配且可修改的草稿执行，data 返回更新后的退款和原因。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_1040",
        "success=true，以版本正确的可修改冲正草稿执行，data 返回更新后的原因。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_2793",
        "原付款申请已付清后关闭，原付款可冲正 1.00，保留原授权链并完成冲正审批。回查冲正事实已过账，净已付减少 1.00，付款申请仍 closed，关闭金额增加 1.00，不恢复付款待办",
    ),
    (
        "TC_2794",
        "原付款申请已付清且未显式关闭，保留原授权链并完成 1.00 冲正审批。回查净已付减少 1.00、该行未付余额恢复 1.00，额度与付款办理状态重新匹配",
    ),
    (
        "TC_3458",
        "财务经办人 A 同时有审批角色，来源及单据权限齐全。已发布流程只指定 A 为本单终审人。原采购付款已过账并核销 10.00，尚未冲正，保留有效付款授权链。A 提交冲正 1.00。success=false，拒绝原因指向提交人不得审批本人单据。本次无冲正单、审批实例、待办或过账分录，净已付仍为 10.00。",
    ),
    (
        "TC_3459",
        "原采购付款已过账并核销 10.00，尚未冲正，保留有效付款授权链。由兼有审批角色的 A 提交 1.00 付款冲正，发布定义的唯一终审人为合格的 B。使用 B 的真实开放任务及当前版本，以 A 登录提交。success=false，任务仍归 B 且开放，冲正尚未过账，净已付仍为 10.00。",
    ),
    (
        "TC_3460",
        "继续 TC_3459，B 使用自己的新操作号和该待办当前版本批准。success=true，data.instance_status=APPROVED，付款冲正已过账，净已付由 10.00 降至 9.00。B 原样重放只取回既有结果，原付款仍可查，该冲正的反向付款核销仍只有一笔且金额为 1.00。",
    ),
];
