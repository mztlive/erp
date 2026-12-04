//! 开票申请和应收账户提供记录授权所需的财务事实。
use async_trait::async_trait;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::receivable::SalesInvoiceRequestRepositoryExt;
use erp_identity::Result;
use erp_workflow::ports::invoice_grants::{InvoiceGrantFinance, InvoiceGrantRequest};
use mongodb::Database;
use persistence_core::Executor;

pub(crate) struct InvoiceGrantFacts;

#[async_trait]
impl InvoiceGrantFinance for InvoiceGrantFacts {
    async fn request(
        &self,
        db: &Database,
        id: &str,
        ex: &mut dyn Executor,
    ) -> Result<Option<InvoiceGrantRequest>> {
        Ok(db.sales_invoice_requests().find_by_id(id, ex).await?.map(|row| InvoiceGrantRequest {
            version: row.base.version,
            approved: row.status.was_approved(),
            approval_version: row.approval_subject_version,
            task_id: row.work_item_id,
            account_id: row.receivable_account_id.to_string(),
            sales_order_id: row.sales_order_id.to_string(),
        }))
    }

    async fn request_id_for_task(
        &self,
        db: &Database,
        task_id: &str,
        ex: &mut dyn Executor,
    ) -> Result<Option<String>> {
        Ok(db.sales_invoice_requests().find_for_task(task_id, ex).await?.map(|row| row.base.id))
    }

    async fn account_sales_order(
        &self,
        db: &Database,
        account_id: &str,
        ex: &mut dyn Executor,
    ) -> Result<Option<(String, String)>> {
        Ok(db
            .receivable_accounts()
            .find_by_id(account_id, ex)
            .await?
            .map(|account| (account.base.id, account.sales_order_id.to_string())))
    }
}
