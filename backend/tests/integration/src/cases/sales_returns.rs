use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::finance::purchase_fixtures::{decision_body, open_approval_task};
use super::finance::receipt_fixtures::ReceiptFixture;
use super::fulfillment::WarehouseShipment;
use super::operations_input::{check_message, exercise, failure, render};

const RETURNS: &str = "/admin/sales-return-cases";
const DOCUMENT: &str = "sales_return_case";
const CUSTOMER_REFUNDS: &str = "/admin/customer-refunds";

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

fn run(case: &Case, session: &TestSession) -> Result<()> {
    if matches!(case.id.as_str(), "TC_3461" | "TC_3462" | "TC_3463") {
        return refund_separation(case, session);
    }
    let money =
        matches!(case.id.as_str(), "TC_963" | "TC_967" | "TC_3454" | "TC_3455" | "TC_3456" | "TC_3457");
    let reship = matches!(case.id.as_str(), "TC_961" | "TC_2781" | "TC_2782" | "TC_2796");
    let two = money || case.id == "TC_2784";
    let quantity = if two { "2" } else { "1" };
    let fixture = ReturnShipment::new(session, quantity, reship, "100.00")
        .map_err(|error| format!("CSV_BLOCKED shipped sales source prerequisite: {error}"))?;
    let fields = fixture.source_fields();
    if case.id == "TC_952" {
        let response = fixture.exercise(case, &fields)?;
        success(&response)?;
        let ret = &response["data"];
        fixture.check_view(ret, "draft")?;
        decimal(&ret["lines"][0], "requested_quantity", 1.0)?;
        return fixture.check_view(&fixture.detail(text(ret, "id")?)?, "draft");
    }
    let draft = fixture
        .draft(quantity, reship)
        .map_err(|error| format!("CSV_BLOCKED editable sales return prerequisite: {error}"))?;
    let id = text(&draft, "id")?;
    let mut fields = fields.to_vec();
    fields.extend([("sales_return_case_id", id), ("sales_return_line_id", text(&draft["lines"][0], "id")?)]);
    if matches!(case.id.as_str(), "TC_950" | "TC_956") {
        let response = fixture.exercise(case, &fields)?;
        success(&response)?;
        let view = if case.id == "TC_950" {
            expect_field(&response["data"], "total", &json!(1))?;
            single(&response["data"], "items")?
        } else {
            &response["data"]
        };
        expect_field(view, "id", &json!(id))?;
        return fixture.check_view(view, "draft");
    }
    let pending = matches!(case.id.as_str(), "TC_959" | "TC_2781" | "TC_2786");
    let approved =
        matches!(case.id.as_str(), "TC_961" | "TC_2782" | "TC_2784" | "TC_2785" | "TC_2796") || money;
    if pending || approved {
        fixture
            .submit(&draft)
            .map_err(|error| format!("CSV_BLOCKED open sales return approval prerequisite: {error}"))?;
    }
    if approved {
        fixture
            .approve(id)
            .map_err(|error| format!("CSV_BLOCKED approved sales return prerequisite: {error}"))?;
    }
    if money {
        return credit_case(case, &fixture, id, &fields);
    }

    let mut version = fixture.detail(id)?["version"].clone();
    if case.id == "TC_2784" {
        fixture
            .inspect(id, 1, true)
            .map_err(|error| format!("CSV_BLOCKED first partial warehouse receipt prerequisite: {error}"))?;
    }
    let before = fixture.detail(id)?;
    let stock = fixture.stock.balance()?;
    if case.id == "TC_2784" {
        if before["version"] == version {
            return Err("first warehouse inspection failed to advance the case version".into());
        }
    } else {
        version = before["version"].clone();
    }
    let response = fixture.command(case, &fields, &version)?;
    if case.expected_status >= 400 {
        let code = match case.id.as_str() {
            "TC_2782" => "INVALID_REQUEST",
            "TC_2784" => "CONFLICT",
            _ => "BUSINESS_RULE_BLOCKED",
        };
        failure(&response, code)?;
        if case.id == "TC_2786" {
            check_message(&response, "撤回")?;
            open_approval_task(session, &fixture.reviewer, DOCUMENT, id)?;
        }
        if case.id == "TC_2781" {
            check_message(&response, "审批")?;
        }
        if case.id == "TC_2782" {
            check_message(&response, "重复")?;
        }
        same(&before, &fixture.detail(id)?, "the rejected sales return command changed the case")?;
        return same(&stock, &fixture.stock.balance()?, "the rejected sales return command changed stock");
    }
    success(&response)?;
    let after = fixture.detail(id)?;
    expect_field(&after, "id", &json!(id))?;
    let updated = &response["data"];
    match case.id.as_str() {
        "TC_957" => {
            fixture.check_view(updated, "in_approval")?;
            fixture.check_view(&after, "in_approval")?;
            open_approval_task(session, &fixture.reviewer, DOCUMENT, id)?;
        },
        "TC_959" => {
            fixture.check_view(&after, "draft")?;
            expect_field(updated, "id", &json!(id))?;
            expect_field(&after["approval"]["instance"], "status", &json!("CANCELLED"))?;
        },
        "TC_961" => {
            decimal(&after["lines"][0], "reshipped_quantity", 1.0)?;
            if updated.is_null() {
                return Err("reship command omitted the resulting case or fulfillment".into());
            }
        },
        "TC_975" => {
            expect_field(updated, "status", &json!("voided"))?;
            fixture.check_view(&after, "voided")?;
            expect_field(&after, "void_reason", &json!("售后发起信息有误"))?;
        },
        "TC_1042" => {
            fixture.check_view(&after, "draft")?;
            expect_field(updated, "reason", &json!("补充售后原因"))?;
            expect_field(&after, "reason", &json!("补充售后原因"))?;
        },
        _ => return Err("unknown sales return case".into()),
    }
    Ok(())
}

fn refund_separation(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = ReturnShipment::new(session, "10", false, "1.00")
        .map_err(|error| format!("CSV_BLOCKED 10.00 accepted sale prerequisite: {error}"))?;
    let base = &fixture.stock.sales.base;
    let sale = fixture.stock.sales.order(&fixture.stock.sale_id)?;
    let receipt_fixture = ReceiptFixture::for_sale(session, &base.token, &sale)?;
    let receipt = receipt_fixture
        .posted("IT-CUSTOMER-REFUND-ALL", "10.00", "it-customer-refund-gross-paid")
        .map_err(|error| format!("CSV_BLOCKED fully allocated original receipt prerequisite: {error}"))?;
    let draft = fixture.draft("2", false)?;
    let sale_return = text(&draft, "id")?;
    fixture.submit(&draft)?;
    fixture.approve(sale_return)?;
    let returned = fixture
        .inspect(sale_return, 1, false)
        .map_err(|error| format!("CSV_BLOCKED physical return following full payment: {error}"))?;
    decimal(&returned["lines"][0], "received_quantity", 1.0)?;
    decimal(&returned["lines"][0], "restockable_quantity", 1.0)?;
    let receipt_id = text(&receipt, "id")?;
    if !returned["credit_posted_at"].is_null() {
        return Err("the short warehouse receipt unexpectedly posted a red-letter entry before the historical checkpoint".into());
    }
    session.seed_sales_return_credit_history(sale_return, receipt_id).map_err(|error| {
        format!("CSV_BLOCKED historical posted receivable reduction after physical return: {error}")
    })?;
    let before = fixture.account()?;
    decimal(&before, "gross_total", 9.0)?;
    decimal(&before, "settled_total", 10.0)?;
    decimal(&before, "over_settled_total", 1.0)?;
    let receipt_path = format!("/admin/customer-receipts/{receipt_id}");
    let receipt_before = fixture.stock.get(&receipt_path)?;
    let (reviewer_id, reviewer) = base.provision(
        "it-customer-refund-final",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:list",
            "work_item:detail",
            "customer_refund:detail",
            "receivable_account:detail",
        ],
    )?;
    let document = "customer_refund";
    let approver = if case.id == "TC_3461" { &base.account } else { &reviewer_id };
    base.publish_approval(document, approver)?;
    let key = "it-refund-one-after-return";
    let listing = format!("{CUSTOMER_REFUNDS}?customer_id={}", receipt_fixture.customer_id);
    expect_field(&fixture.stock.get(&listing)?, "total", &json!(0))?;
    if case.id == "TC_3461" {
        let vars = [("customer_receipt_id", receipt_id), ("idempotency_key", key)];
        let response = fixture.exercise(case, &vars)?;
        expect_field(&response, "success", &json!(false))?;
        let reason = text(&response, "errorMessage")?;
        if !reason.contains("不得审批") || !["本人", "自己"].iter().any(|term| reason.contains(term))
        {
            return Err(format!("expected a self-approval rejection, got {reason:?}").into());
        }
        expect_field(&fixture.stock.get(&listing)?, "total", &json!(0))?;
        let approvals = fixture
            .stock
            .get("/admin/approval-instances?view=started&document_type=customer_refund&limit=20")?;
        expect_field(&approvals, "total", &json!(0))?;
        same_finance(
            &before,
            &fixture.account()?,
            "self-selected approval wrote refund settlement or entries",
        )?;
        return expect_field(
            &fixture.stock.get(&receipt_path)?,
            "allocations",
            &receipt_before["allocations"],
        );
    }

    let refund = base.request("POST", &format!("{CUSTOMER_REFUNDS}/commit"), Some(&json!({
        "source_fact_id":receipt_id, "amount":"1.00", "reason":"退还客户超收款项", "idempotency_key":key,
    }))).map_err(|error| format!("CSV_BLOCKED submitted one-unit refund prerequisite: {error}"))?;
    let refund_id = text(&refund, "id")?;
    let task = open_approval_task(session, &reviewer, document, refund_id)?;
    let mut command = decision_body(&task, "it-decide-one-refund-after-return")?;
    let vars = [
        ("approval_work_item_id", text(&task, "id")?),
        ("task_version", text(&task, "task_version")?),
        ("decision_key", "it-decide-one-refund-after-return"),
    ];
    let documented: Value = serde_json::from_str(&render(&case.payload, &vars)?)?;
    expect_field(&documented, "decision", &command["decision"])?;
    command["decision"] = documented["decision"].clone();
    let actor = if case.id == "TC_3462" { &base.token } else { &reviewer };
    let response =
        session.request(&case.method, &case.url, Some(actor), Some(&command), case.expected_status)?;
    let detail_path = format!("{CUSTOMER_REFUNDS}/{refund_id}");
    if case.id == "TC_3462" {
        failure(&response, "PERMISSION_DENIED")?;
        let open = open_approval_task(session, &reviewer, document, refund_id)?;
        expect_field(&open, "id", &task["id"])?;
        expect_field(&open, "owner_user_id", &json!(reviewer_id))?;
        expect_field(&fixture.stock.get(&detail_path)?, "status", &refund["status"])?;
        same_finance(&before, &fixture.account()?, "wrong approver changed the receivable")?;
        return expect_field(
            &fixture.stock.get(&receipt_path)?,
            "allocations",
            &receipt_before["allocations"],
        );
    }
    success(&response)?;
    expect_field(&response["data"], "instance_status", &json!("APPROVED"))?;
    let posted = fixture.stock.get(&detail_path)?;
    expect_field(&posted, "status", &json!("posted"))?;
    decimal(&posted, "amount", 1.0)?;
    let after = fixture.account()?;
    decimal(&after, "gross_total", 9.0)?;
    decimal(&after, "settled_total", 9.0)?;
    decimal(&after, "over_settled_total", 0.0)?;
    let receipt_after = fixture.stock.get(&receipt_path)?;
    let reversed: Vec<_> = receipt_after["allocations"]
        .as_array()
        .ok_or("missing actual receipt allocations")?
        .iter()
        .filter(|row| row["allocation_action"] == "reverse")
        .collect();
    let [reversal] = reversed.as_slice() else {
        return Err("expected one reverse allocation on the original receipt".into());
    };
    decimal(reversal, "allocated_amount", 1.0)?;
    let replay = session.request(&case.method, &case.url, Some(actor), Some(&command), 200)?;
    success(&replay)?;
    expect_field(&replay["data"], "instance_status", &json!("APPROVED"))?;
    expect_field(&fixture.stock.get(&receipt_path)?, "allocations", &receipt_after["allocations"])?;
    same_finance(&after, &fixture.account()?, "replaying the final approval applied the refund twice")
}

fn credit_case(case: &Case, fixture: &ReturnShipment<'_>, id: &str, fields: &[(&str, &str)]) -> Result<()> {
    let baseline = fixture.account()?;
    let approved = fixture.detail(id)?;
    expect_field(&approved, "status", &json!("pending_warehouse_acceptance"))?;
    decimal(&approved, "credit_amount", 200.0)?;
    decimal(&approved["lines"][0], "reference_unit_price_gross", 100.0)?;
    decimal(&baseline, "gross_total", 200.0)?;
    decimal(&baseline, "invoiceable_total", 200.0)?;
    decimal(&baseline, "invoiced_total", 0.0)?;
    let before_stock = fixture.stock.balance()?;
    let open_inspection = format!(
        "/admin/work-items?scope=mine&status=OPEN&work_item_type=SALES_RETURN_WAREHOUSE_INSPECTION&sales_order_ids={}",
        fixture.stock.sale_id
    );
    if case.id == "TC_3454" {
        expect_field(&fixture.stock.get(&open_inspection)?, "total", &json!(1))?;
    }
    let confirm = matches!(case.id.as_str(), "TC_967" | "TC_3455" | "TC_3456" | "TC_3457");
    if confirm {
        fixture
            .inspect(id, 1, false)
            .map_err(|error| format!("CSV_BLOCKED final one-unit inspection prerequisite: {error}"))?;
        same_finance(&baseline, &fixture.account()?, "short receipt posted a credit before confirmation")?;
    }
    let initial = fixture.detail(id)?;
    let response = fixture.command(case, fields, &initial["version"])?;
    let after = fixture.detail(id)?;
    let actual_account = fixture.account()?;
    if case.expected_status >= 400 {
        failure(&response, "BUSINESS_RULE_BLOCKED")?;
        same(&initial, &after, "failed credit confirmation changed the case")?;
        return same_finance(
            &baseline,
            &actual_account,
            "failed credit confirmation changed receivable entries or totals",
        );
    }
    success(&response)?;
    let expected_credit = match case.id.as_str() {
        "TC_963" => 200.0,
        "TC_967" => 100.0,
        "TC_3455" => 80.0,
        _ => 0.0,
    };
    let quantity = if case.id == "TC_963" { 2.0 } else { 1.0 };
    decimal(&after["lines"][0], "received_quantity", quantity)?;
    decimal(&after["lines"][0], "restockable_quantity", quantity)?;
    decimal(
        &fixture.stock.balance()?,
        "available_quantity",
        amount(&before_stock, "available_quantity")? + quantity,
    )?;
    if expected_credit == 0.0 {
        expect_field(&after, "credit_posted_amount", &Value::Null)
            .or_else(|error| if after.get("credit_posted_amount").is_none() { Ok(()) } else { Err(error) })?;
        same_finance(
            &baseline,
            &actual_account,
            "short receipt changed receivable entries or totals before confirmation",
        )?;
        expect_field(&fixture.stock.get(&open_inspection)?, "total", &json!(0))?;
        return Ok(());
    }
    decimal(&after, "credit_posted_amount", expected_credit)?;
    decimal(&response["data"], "credit_posted_amount", expected_credit)?;
    decimal(&after, "credit_amount", 200.0)?;
    decimal(&actual_account, "gross_total", 200.0 - expected_credit)?;
    decimal(&actual_account, "invoiceable_total", 200.0 - expected_credit)?;
    if case.id == "TC_3455" {
        expect_field(&after, "credit_posted_adjustment_reason", &json!("客户同意扣除折损 20 元"))?;
    }
    let original = entries(&baseline)?;
    let now = entries(&actual_account)?;
    if now.len() != original.len() + 1 {
        return Err("credit did not create exactly one receivable entry".into());
    }
    let new: Vec<_> =
        now.iter().filter(|row| !original.iter().any(|before| before["id"] == row["id"])).collect();
    let [credit] = new.as_slice() else {
        return Err("expected one new credit entry".into());
    };
    decimal(credit, "amount", expected_credit)?;
    if case.id == "TC_967" {
        let replay = fixture.command(case, fields, &initial["version"])?;
        success(&replay)?;
        same_finance(
            &actual_account,
            &fixture.account()?,
            "replaying credit added another entry or changed totals",
        )?;
    }
    Ok(())
}

pub(in crate::cases) struct ReturnShipment<'a> {
    pub stock: WarehouseShipment<'a>,
    delivery: String,
    fact: String,
    reviewer: String,
}

impl<'a> ReturnShipment<'a> {
    pub fn new(session: &'a TestSession, quantity: &str, reship: bool, price: &str) -> Result<Self> {
        let stock = WarehouseShipment::with_price_and_stock(
            session,
            quantity,
            price,
            if reship { "2" } else { quantity },
        )?;
        stock.allocate(quantity)?;
        let page = stock.deliveries()?;
        let delivery = text(single(&page, "items")?, "id")?.to_owned();
        stock.prepare_packing_quantity(&delivery, quantity)?;
        stock.post(&delivery)?;
        let eligible =
            stock.get(&format!("/admin/customer-acceptances/eligible?sales_order_id={}", stock.sale_id))?;
        let row = single(&eligible, "sales_lines")?;
        let fact = text(single(row, "fulfillment_facts")?, "fulfillment_line_id")?.to_owned();
        if !reship {
            let base = &stock.sales.base;
            let proof = super::file_asset::seed_upload(
                session,
                &base.token,
                "sales-return-acceptance.pdf",
                "application/pdf",
                true,
            )?;
            let sale = stock.sales.order(&stock.sale_id)?;
            let accepted = base.request("POST", "/admin/customer-acceptances/commit", Some(&json!({
                "sales_order_id":stock.sale_id,"expected_sales_order_version":sale["version"],
                "accepted_at":1796000100,"evidence_attachment_id":text(&proof,"id")?,"idempotency_key":"it-accept-sales-return-source",
                "lines":[{"sales_order_line_id":stock.line_id,"accepted_quantity":quantity,
                    "allocations":[{"fulfillment_line_id":fact,"fulfillment_fact_type":"DELIVERY","allocated_quantity":quantity}]}],
            })))?;
            expect_field(&accepted["acceptance"], "status", &json!("POSTED"))?;
        }
        let (reviewer_id, reviewer) = stock.sales.base.provision(
            "it-sales-return-reviewer",
            &[
                "approval_instance:read",
                "approval_instance:decide",
                "work_item:list",
                "work_item:detail",
                "sales_order:detail",
                "sales_return_case:detail",
            ],
        )?;
        stock.sales.base.publish_approval(DOCUMENT, &reviewer_id)?;
        Ok(Self { stock, delivery, fact, reviewer })
    }

    fn source_fields(&self) -> [(&str, &str); 8] {
        [
            ("sales_order_id", &self.stock.sale_id),
            ("sales_order_line_id", &self.stock.line_id),
            ("fulfillment_line_id", &self.fact),
            ("fulfillment_fact_type", "DELIVERY"),
            ("delivery_id", &self.delivery),
            ("idempotency_key", "it-exercise-sales-return"),
            ("tracking_no", "IT-REPLACEMENT-TRACK"),
            ("warehouse_id", &self.stock.warehouse),
        ]
    }

    fn exercise(&self, case: &Case, fields: &[(&str, &str)]) -> Result<Value> {
        let base = &self.stock.sales.base;
        exercise(case, base.session, &base.token, fields)
    }

    fn command(&self, case: &Case, fields: &[(&str, &str)], version: &Value) -> Result<Value> {
        let base = &self.stock.sales.base;
        let target = render(&case.url, fields)?;
        let mut payload: Value = serde_json::from_str(&render(&case.payload, fields)?)?;
        if let Some(expected) = payload.get_mut("expected_version") {
            *expected = version.clone();
        }
        base.session.request(&case.method, &target, Some(&base.token), Some(&payload), case.expected_status)
    }

    pub fn draft(&self, quantity: &str, reship: bool) -> Result<Value> {
        self.stock.sales.base.request("POST", RETURNS, Some(&json!({
            "sales_order_id": self.stock.sale_id,"case_type": if reship { "shortage" } else { "return" },
            "reason":"样本货物质量退货","discovered_at":1795132800,
            "return_route":if reship { "no_physical_return" } else { "company_warehouse" },
            "resolution_mode":if reship { "reship" } else { "return_refund" },
            "lines":[{"sales_order_line_id":self.stock.line_id,"source_fulfillment_fact_type":"DELIVERY",
                "source_fulfillment_line_id":self.fact,"source_delivery_id":self.delivery,"requested_quantity":quantity}],
            "idempotency_key":"it-create-sales-return",
        })))
    }

    pub fn submit(&self, draft: &Value) -> Result<()> {
        let id = text(draft, "id")?;
        let submitted = self.stock.sales.base.request(
            "POST",
            &format!("{RETURNS}/{id}/submit"),
            Some(&json!({
                "expected_version":draft["version"], "idempotency_key":"it-submit-sales-return",
            })),
        )?;
        self.check_view(&submitted, "in_approval")
    }

    pub fn approve(&self, id: &str) -> Result<()> {
        let base = &self.stock.sales.base;
        let task = open_approval_task(base.session, &self.reviewer, DOCUMENT, id)?;
        let command = decision_body(&task, "it-approve-sales-return")?;
        let result = base.session.request(
            "POST",
            "/admin/approval-decisions",
            Some(&self.reviewer),
            Some(&command),
            200,
        )?;
        expect_field(&result["data"], "instance_status", &json!("APPROVED"))
    }

    pub fn inspect(&self, id: &str, quantity: u32, more: bool) -> Result<Value> {
        let before = self.detail(id)?;
        self.stock.sales.base.request("POST", &format!("{RETURNS}/{id}/warehouse-inspect"), Some(&json!({
            "expected_version":before["version"],"warehouse_id":self.stock.warehouse,"expect_more_parcels":more,
            "idempotency_key":"it-inspect-sales-return","lines":[{"sales_return_line_id":text(&before["lines"][0], "id")?,
                "received_quantity":quantity.to_string(),"restockable_quantity":quantity.to_string(),"quality_result":"qualified"}],
        })))
    }

    fn detail(&self, id: &str) -> Result<Value> {
        self.stock.get(&format!("{RETURNS}/{id}"))
    }

    fn check_view(&self, view: &Value, status: &str) -> Result<()> {
        expect_field(view, "sales_order_id", &json!(self.stock.sale_id))?;
        expect_field(view, "status", &json!(status))?;
        let line = single(view, "lines")?;
        expect_field(line, "sales_order_line_id", &json!(self.stock.line_id))?;
        expect_field(line, "source_fulfillment_line_id", &json!(self.fact))?;
        if !view["approval"].is_object() {
            return Err("sales return omitted approval view".into());
        }
        Ok(())
    }

    pub fn account(&self) -> Result<Value> {
        let page =
            self.stock.get(&format!("/admin/receivable-accounts?sales_order_id={}", self.stock.sale_id))?;
        let row = single(&page, "items")?;
        self.stock.get(&format!("/admin/receivable-accounts/{}", text(row, "id")?))
    }
}

fn success(value: &Value) -> Result<()> {
    expect_field(value, "success", &json!(true))
}

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str> {
    value[field]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("missing {field} in {value}").into())
}

fn single<'a>(value: &'a Value, field: &str) -> Result<&'a Value> {
    match value[field].as_array().map(Vec::as_slice) {
        Some([row]) => Ok(row),
        _ => Err(format!("expected exactly one {field} row in {value}").into()),
    }
}

fn entries(value: &Value) -> Result<&[Value]> {
    value["entries"].as_array().map(Vec::as_slice).ok_or_else(|| "receivable omitted entries".into())
}

fn same_finance(before: &Value, after: &Value, message: &str) -> Result<()> {
    for field in ["gross_total", "invoiceable_total", "settled_total", "invoiced_total", "over_settled_total"]
    {
        expect_field(after, field, &before[field])?;
    }
    let original = entries(before)?;
    let current = entries(after)?;
    if original.len() != current.len() {
        return Err(
            format!("{message}: {} entries before and {} after", original.len(), current.len()).into()
        );
    }
    for row in original {
        let id = text(row, "id")?;
        let saved = current
            .iter()
            .find(|other| other["id"] == id)
            .ok_or("receivable entry went missing after operation")?;
        for field in ["entry_type", "direction", "amount", "source_document_id", "offset_total"] {
            expect_field(saved, field, &row[field])?;
        }
    }
    Ok(())
}

fn amount(value: &Value, field: &str) -> Result<f64> {
    Ok(text(value, field)?.parse()?)
}

fn decimal(value: &Value, field: &str, expected: f64) -> Result<()> {
    let actual = amount(value, field)?;
    if (actual - expected).abs() <= f64::EPSILON {
        return Ok(());
    }
    Err(format!("expected {field} to equal {expected}, got {actual}").into())
}

fn same(before: &Value, after: &Value, message: &str) -> Result<()> {
    if before == after { Ok(()) } else { Err(message.to_owned().into()) }
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_950", "success=true，data.items 包含该销售单的可见售后记录及审批展示信息"),
    ("TC_952", "success=true，以可退商品数量至少 1 的销售行执行，data 返回关联销售单、售后明细和审批视图"),
    ("TC_956", "success=true，data 返回指定售后单、退货明细及审批状态"),
    (
        "TC_957",
        "success=true，以可编辑销售售后草稿和当前版本执行，data 返回已提交审批的售后及其审批视图。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_959",
        "success=true，以本人可撤回的待审批售后单执行，data 返回同一售后单，回查审批已撤回。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_961",
        "success=true，以已获准且可补发的售后行执行，data 返回本次补发，回查该行补发数量增加 1。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_963",
        "已终审的退回公司仓售后单仅一行，申请退 2 件，冻结含税单价 100.00，批准红字 200.00，尚未验收，原销售主应收总额及可开票总额均为 200.00，无开票占用。由该仓储待办经办人将 case_version 替换为当前数值版本。success=true，回读该行实收及合格可入库量均为 2，目标仓可用库存增加 2；本次验收自动产生一笔 200.00 的销售红字，data.credit_posted_amount 数值为 200.00，关联应收总额和可开票总额各减少 200.00。",
    ),
    (
        "TC_967",
        "使用独立的 TC_3454 少收样本，销售核定人具备 sales_return_case:complete 且有来源销售单查看权，提交新操作号。请求省略 credit_amount。success=true，data.credit_posted_amount 数值为 100.00，按实收 1 件乘冻结单价 100.00 计算；回读关联应收总额和可开票总额各减少 100.00，原批准额仍为 200.00。原请求重放后该售后单只有一笔销售红字。",
    ),
    (
        "TC_975",
        "success=true，以未进入不可逆办理阶段的售后单执行，data.status=voided。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_1042",
        "success=true，以可编辑销售售后草稿及当前版本执行，data 返回更新后的退货原因。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_2781",
        "使用适用补发方案且当前版本匹配的审批中售后单。success=false，code=BUSINESS_RULE_BLOCKED，提示尚未审批通过，库存和补发数量保持",
    ),
    (
        "TC_2782",
        "使用已批准、可补发且当前版本有效的售后单。success=false，code=INVALID_REQUEST，提示不得重复包含同一异常明细，本次不生成补发记录或物流信息",
    ),
    (
        "TC_2784",
        "同一开放仓库验收售后单已从版本 1 更新到版本 2。以当前负责仓库账号和未用过的操作号提交版本 1。success=false，code=CONFLICT，首次验收记录和库存保持",
    ),
    (
        "TC_2785",
        "售后单进入已批准状态，当前版本匹配，至少一条退货明细尚未验收。success=false，code=BUSINESS_RULE_BLOCKED，结案及退货统计保持",
    ),
    (
        "TC_2786",
        "已启动审批，但尚未记红字或留仓处置。当前版本匹配。success=false，code=BUSINESS_RULE_BLOCKED，提示先撤回审批，原待办仍开放",
    ),
    (
        "TC_2796",
        "已批准且允许补发，目标行申请量 1、已补发 0，使用正确版本。success=false，code=BUSINESS_RULE_BLOCKED，补发数量及库存保持原值",
    ),
    (
        "TC_3454",
        "已终审的退回公司仓售后单仅一行，申请退 2 件，冻结含税单价 100.00，批准红字 200.00，尚未验收，原销售主应收总额及可开票总额均为 200.00，无开票占用。由该仓储待办经办人将 case_version 替换为当前数值版本。success=true，回读该行实收及合格可入库量均为 1，目标仓可用库存增加 1。仓储验收任务关闭，售后单尚无红字过账金额，关联销售红字分录数、应收总额及可开票总额均与验收前相同。",
    ),
    (
        "TC_3455",
        "使用独立的 TC_3454 少收样本，销售核定人具备 sales_return_case:complete 且有来源销售单查看权，提交新操作号。success=true，data.credit_posted_amount 数值为 80.00，回读说明与请求一致，应收总额和可开票总额各减少 80.00，销售红字只有一笔。",
    ),
    (
        "TC_3456",
        "使用独立的 TC_3454 少收样本，销售核定人具备 sales_return_case:complete 且有来源销售单查看权，提交新操作号。默认金额 100.00。success=false，code=BUSINESS_RULE_BLOCKED，售后仍待核定，关联应收及可开票总额未变，销售红字分录无新增。",
    ),
    (
        "TC_3457",
        "使用独立的 TC_3454 少收样本，销售核定人具备 sales_return_case:complete 且有来源销售单查看权，提交新操作号。批准上限 200.00。success=false，code=BUSINESS_RULE_BLOCKED，售后仍待核定，应收及可开票总额未变，销售红字分录无新增。",
    ),
    (
        "TC_3461",
        "财务经办人 A 同时有审批角色，来源及单据权限齐全。已发布流程只指定 A 为本单终审人。已过账回款 10.00，全额核销至同一应收，退货后净应收 9.00，尚有 1.00 超收，未有在途退款。A 提交退款 1.00。success=false，拒绝原因指向提交人不得审批本人单据。本次无退款单、审批实例、在途占用或退款分录；原净已收仍为 10.00。",
    ),
    (
        "TC_3462",
        "已过账回款 10.00，全额核销至同一应收，退货后净应收 9.00，尚有 1.00 超收，未有在途退款。由兼有审批角色的 A 提交 1.00 退款，终审任务按发布定义交给合格的 B。以 A 登录，用 B 的真实开放任务与当前版本提交。success=false，任务仍归 B 且开放，退款尚未过账，净已收仍为 10.00。",
    ),
    (
        "TC_3463",
        "继续 TC_3462，B 使用自己的新操作号和该待办当前版本批准。success=true，data.instance_status=APPROVED，退款 1.00 已过账，净已收由 10.00 降至 9.00，超收归零，净应收总额仍为 9.00。B 原样重放后净已收仍为 9.00，退款关联的反向回款核销仍只有一笔且金额为 1.00。",
    ),
];
