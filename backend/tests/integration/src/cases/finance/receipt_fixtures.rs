use serde_json::{Value, json};

use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::expect_field;

use super::purchase_fixtures::{decision_body, open_approval_task};
use super::{array, assign_home_department, data, nonempty, provision_account, publish_single_node_approval};

pub(in crate::cases) const RECEIPTS: &str = "/admin/customer-receipts";

pub(in crate::cases) struct ReceiptFixture<'a> {
    pub session: &'a TestSession,
    pub admin: &'a str,
    pub approver: String,
    pub sales_id: String,
    pub account_id: String,
    pub entry_id: String,
    pub party_id: String,
    pub customer_id: String,
}

impl<'a> ReceiptFixture<'a> {
    pub fn for_sale(session: &'a TestSession, admin: &'a str, sale: &Value) -> Result<Self> {
        expect_field(sale, "commercial_status", &json!("EFFECTIVE"))?;
        let sales_id = nonempty(sale, "id")?;
        let page = data(
            session,
            admin,
            "GET",
            &format!("/admin/receivable-accounts?sales_order_id={sales_id}"),
            None,
        )?;
        let [account] = array(&page["items"], "receivable accounts from effective sale")? else {
            return Err(format!("expected one receivable for {sales_id}, got {page}").into());
        };
        let account_id = nonempty(account, "id")?;
        let detail = data(session, admin, "GET", &format!("/admin/receivable-accounts/{account_id}"), None)?;
        expect_field(&detail, "sales_order_id", &json!(sales_id))?;
        let [entry] = array(&detail["entries"], "initial receivable entries")? else {
            return Err(format!("expected one initial receivable entry: {detail}").into());
        };
        expect_field(entry, "source_document_id", &json!(sales_id))?;
        expect_field(entry, "entry_type", &json!("original"))?;
        let entry_id = nonempty(entry, "id")?;
        let customer_id = nonempty(&detail, "customer_id")?;
        let party_id = nonempty(&detail, "counterparty_party_id")?;
        let account = "finance-receipt-flow-approver";
        let approver_id = provision_account(
            session,
            admin,
            account,
            &[
                "approval_instance:read",
                "approval_instance:decide",
                "work_item:list",
                "work_item:detail",
                "receivable_account:detail",
            ],
        )?;
        assign_home_department(session, admin, &approver_id)?;
        publish_single_node_approval(session, admin, "customer_receipt", &approver_id)?;
        let approver = session.login(account, session.admin_password())?;
        Ok(Self { session, admin, approver, sales_id, account_id, entry_id, party_id, customer_id })
    }

    pub fn receipt_fields(&self, number: &str, amount: &str) -> Value {
        json!({
            "receipt_no": number, "counterparty_party_id": self.party_id, "customer_id": self.customer_id,
            "received_at":1795132800_u64, "amount":amount,
        })
    }

    pub fn allocations(&self, amount: &str) -> Value {
        json!([{"receivable_entry_id":self.entry_id,"allocated_amount":amount}])
    }

    pub fn commit_command(&self, number: &str, amount: &str, key: &str) -> Value {
        json!({
            "receipt":self.receipt_fields(number, amount),
            "allocations":self.allocations(amount), "idempotency_key":key,
        })
    }

    pub fn commit(&self, number: &str, amount: &str, key: &str) -> Result<Value> {
        let draft = data(
            self.session,
            self.admin,
            "POST",
            &format!("{RECEIPTS}/commit"),
            Some(&self.commit_command(number, amount, key)),
        )?;
        expect_field(&draft, "status", &json!("IN_APPROVAL"))?;
        Ok(draft)
    }

    pub fn task(&self, receipt: &str) -> Result<Value> {
        open_approval_task(self.session, &self.approver, "customer_receipt", receipt)
    }

    pub fn approve(&self, receipt: &str, key: &str) -> Result<Value> {
        let task = self.task(receipt)?;
        data(
            self.session,
            &self.approver,
            "POST",
            "/admin/approval-decisions",
            Some(&decision_body(&task, key)?),
        )
    }

    pub fn posted(&self, number: &str, amount: &str, key: &str) -> Result<Value> {
        let submitted = self.commit(number, amount, key)?;
        let id = nonempty(&submitted, "id")?;
        self.approve(&id, &format!("{key}-approve"))?;
        let posted = self.receipt(&id)?;
        expect_field(&posted, "status", &json!("posted"))?;
        expect_field(&posted, "allocated_total", &json!(amount))?;
        let [allocation] = array(&posted["allocations"], "posted receipt allocations")? else {
            return Err(format!("receipt {id} lacks one unique final allocation: {posted}").into());
        };
        expect_field(allocation, "receivable_entry_id", &json!(self.entry_id))?;
        expect_field(allocation, "allocated_amount", &json!(amount))?;
        Ok(posted)
    }

    pub fn receipt(&self, id: &str) -> Result<Value> {
        data(self.session, self.admin, "GET", &format!("{RECEIPTS}/{id}"), None)
    }

    pub fn receivable(&self) -> Result<Value> {
        data(
            self.session,
            self.admin,
            "GET",
            &format!("/admin/receivable-accounts/{}", self.account_id),
            None,
        )
    }
}
