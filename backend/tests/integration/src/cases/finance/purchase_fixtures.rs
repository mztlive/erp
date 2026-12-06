use serde_json::{Value, json};

use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::expect_field;

use super::{
    array, assign_home_department, create_supplier_profile, data, expect_money, nonempty, provision_account,
    publish_single_node_approval,
};

pub(in crate::cases) const EXPENSE_TERMS: &str = "PERIOD_MONTH_15";
pub(in crate::cases) const EXPENSE_KEY: &str = "erp-it-purchase-expense";

pub(in crate::cases) struct PendingPurchase<'a> {
    pub session: &'a TestSession,
    pub admin: &'a str,
    pub approver: String,
    pub purchase_id: String,
    pub supplier_id: String,
    pub submission_id: String,
    pub task: Value,
}

pub(in crate::cases) struct ApprovedPurchase {
    pub order: Value,
    pub payable: Value,
    pub candidate: Value,
}

impl<'a> PendingPurchase<'a> {
    pub fn from_expense(session: &'a TestSession, admin: &'a str, sales_id: &str) -> Result<Self> {
        let approver = purchase_approver(session, admin)?;
        let supplier = create_purchase_supplier(session, admin, "purchase")?;
        let order = data(
            session,
            admin,
            "POST",
            &format!("/admin/sales-orders/{sales_id}/expense-purchases"),
            Some(&expense_body(&supplier)),
        )?;
        let order_id = nonempty(&order, "purchase_order_id")?;
        Self::from_order(session, admin, approver, order_id, supplier)
    }

    pub fn from_order(
        session: &'a TestSession,
        admin: &'a str,
        approver: String,
        purchase_id: String,
        supplier_id: String,
    ) -> Result<Self> {
        let purchase = data(session, admin, "GET", &format!("/admin/purchase-orders/{purchase_id}"), None)?;
        expect_field(&purchase, "id", &json!(purchase_id))?;
        expect_field(&purchase, "status", &json!("IN_APPROVAL"))?;
        expect_field(&purchase, "supplier_id", &json!(supplier_id))?;
        expect_field(&purchase, "current_revision_id", &Value::Null)?;
        let submission_id = nonempty(&purchase, "current_submission_id")?;
        let task = open_approval_task(session, &approver, "purchase_order", &purchase_id)?;
        Ok(Self { session, admin, approver, purchase_id, supplier_id, submission_id, task })
    }

    pub fn recent_order(&self) -> Result<Value> {
        data(self.session, self.admin, "GET", &format!("/admin/purchase-orders/{}", self.purchase_id), None)
    }

    pub fn recent_task(&self) -> Result<Value> {
        open_approval_task(self.session, &self.approver, "purchase_order", &self.purchase_id)
    }

    pub fn payable_page(&self) -> Result<Value> {
        data(
            self.session,
            self.admin,
            "GET",
            &format!("/admin/payable-accounts?source_document_id={}&page=1&page_size=10", self.purchase_id),
            None,
        )
    }

    pub fn decision(&self, key: &str) -> Result<Value> {
        decision_body(&self.task, key)
    }

    pub fn approve(&self, decision: &Value) -> Result<Value> {
        data(self.session, &self.approver, "POST", "/admin/approval-decisions", Some(decision))
    }

    pub fn verify_approved(&self, expected_gross: &str) -> Result<ApprovedPurchase> {
        let order = self.recent_order()?;
        expect_field(&order, "status", &json!("EFFECTIVE"))?;
        expect_field(&order, "supplier_id", &json!(self.supplier_id))?;
        expect_field(&order["totals"], "gross", &json!(expected_gross))?;
        let revision_id = nonempty(&order, "current_revision_id")?;
        let page = self.payable_page()?;
        expect_field(&page, "total", &json!(1))?;
        let [row] = array(&page["items"], "payable rows for this purchase")? else {
            return Err(format!("expected one payable account for {}, got {page}", self.purchase_id).into());
        };
        let account_id = nonempty(row, "id")?;
        let payable =
            data(self.session, self.admin, "GET", &format!("/admin/payable-accounts/{account_id}"), None)?;
        expect_field(&payable, "id", &json!(account_id))?;
        expect_field(&payable, "source_type", &json!("purchase_order"))?;
        expect_field(&payable, "source_document_id", &json!(self.purchase_id))?;
        expect_field(&payable, "supplier_id", &json!(self.supplier_id))?;
        expect_field(&payable, "gross_total", &json!(expected_gross))?;
        expect_field(&payable, "open_total", &json!(expected_gross))?;
        expect_money(&payable, "settled_total", "0.00")?;
        expect_field(&payable, "payment_allocations", &json!([]))?;
        let [entry] = array(&payable["entries"], "original payable entries")? else {
            return Err(format!("expected a unique original entry for {account_id}, got {payable}").into());
        };
        expect_field(entry, "entry_type", &json!("original"))?;
        expect_field(entry, "direction", &json!("increase"))?;
        expect_field(entry, "amount", &json!(expected_gross))?;
        expect_field(entry, "source_document_id", &json!(self.purchase_id))?;
        expect_field(entry, "source_sequence", &json!(1))?;
        nonempty(entry, "id")?;

        // The payment candidate reader admits the account only when its stored purchase revision equals the order's current revision.
        let candidates = data(
            self.session,
            self.admin,
            "GET",
            &format!("/admin/purchase-payment-requests/candidates?supplier_id={}", self.supplier_id),
            None,
        )?;
        let candidate = array(&candidates, "payment candidates for the supplier")?
            .iter()
            .find(|row| row["purchase_order_id"] == self.purchase_id)
            .ok_or_else(|| {
                format!("missing candidate for the effective purchase {}, got {candidates}", self.purchase_id)
            })?;
        expect_field(candidate, "payable_account_id", &json!(account_id))?;
        expect_field(candidate, "purchase_revision_id", &json!(revision_id))?;
        Ok(ApprovedPurchase { order, payable, candidate: candidate.clone() })
    }
}

pub(in crate::cases) fn expense_body(supplier: &str) -> Value {
    json!({
        "supplier_id":supplier, "payment_term_code":EXPENSE_TERMS,
        "lines":[{"category":"logistics","description":"第三方物流费","gross_amount":"106.00","input_tax_rate":"0.06"}],
        "idempotency_key":EXPENSE_KEY,
    })
}

pub(in crate::cases) fn create_purchase_supplier(
    session: &TestSession,
    admin: &str,
    suffix: &str,
) -> Result<String> {
    create_supplier_profile(
        session,
        admin,
        suffix,
        Some(json!({
            "bank_name":"集成测试银行", "account_number":"99900001234",
        })),
    )
}

pub(in crate::cases) fn purchase_approver(session: &TestSession, admin: &str) -> Result<String> {
    let approver = provision_account(
        session,
        admin,
        "finance-purchase-approver",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:list",
            "work_item:detail",
            "purchase_order:detail",
        ],
    )?;
    assign_home_department(session, admin, &approver)?;
    publish_single_node_approval(session, admin, "purchase_order", &approver)?;
    session.login("finance-purchase-approver", session.admin_password())
}

pub(in crate::cases) fn open_approval_task(
    session: &TestSession,
    approver: &str,
    object_type: &str,
    object_id: &str,
) -> Result<Value> {
    process_resource_grants(session)?;
    let queue = data(
        session,
        approver,
        "GET",
        "/admin/work-items?scope=mine&work_item_type=DOCUMENT_APPROVAL&page=1&page_size=50",
        None,
    )?;
    let mut tasks = array(&queue["items"], "approval work-items")?.iter().filter(|task| {
        task["business_object_type"] == object_type
            && task["business_object_id"] == object_id
            && task["status"] == "OPEN"
    });
    let task = tasks
        .next()
        .cloned()
        .ok_or_else(|| format!("open {object_type} approval for {object_id} is absent: {queue}"))?;
    if tasks.next().is_some() {
        return Err(format!("multiple open {object_type} approvals for {object_id}: {queue}").into());
    }
    if !array(&task["allowed_actions"], "approval actions")?.contains(&json!("APPROVE")) {
        return Err(format!("open approval task has no APPROVE action: {task}").into());
    }
    Ok(task)
}

pub(super) fn process_resource_grants(session: &TestSession) -> Result<()> {
    for _ in 0..24 {
        if !session.tick_resource_grants()? {
            return Ok(());
        }
    }
    Err("fixture resource authorization queue did not drain".into())
}

pub(in crate::cases) fn decision_body(task: &Value, key: &str) -> Result<Value> {
    Ok(json!({
        "work_item_id":nonempty(task, "id")?,
        "decision":"APPROVE",
        "expected_task_version":nonempty(task, "task_version")?,
        "idempotency_key":key,
    }))
}
