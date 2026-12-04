//! 开票申请和应收账户提供记录授权所需的财务事实。
use super::ReceivableExt;
use super::receivable::SalesInvoiceRequestRepositoryExt;
use async_trait::async_trait;
use erp_runtime_ports::invoice_grants::{InvoiceGrantFinance, InvoiceGrantRequest};
use mongodb::Database;
use persistence_core::{Executor, Result};

/// 开票申请与工作项、应收账户、销售单的事实关联。
pub struct InvoiceGrantFacts {
    db: Database,
}

impl InvoiceGrantFacts {
    /// 绑定开票申请和应收账户所在的数据库。
    pub fn new(db: Database) -> Self {
        Self { db }
    }
}

#[async_trait]
impl InvoiceGrantFinance for InvoiceGrantFacts {
    async fn request(&self, id: &str, ex: &mut dyn Executor) -> Result<Option<InvoiceGrantRequest>> {
        Ok(self.db.sales_invoice_requests().find_by_id(id, ex).await?.map(|row| InvoiceGrantRequest {
            version: row.base.version,
            approved: row.status.was_approved(),
            approval_version: row.approval_subject_version,
            task_id: row.work_item_id,
            account_id: row.receivable_account_id.to_string(),
            sales_order_id: row.sales_order_id.to_string(),
        }))
    }

    async fn request_id_for_task(&self, task_id: &str, ex: &mut dyn Executor) -> Result<Option<String>> {
        Ok(self.db.sales_invoice_requests().find_for_task(task_id, ex).await?.map(|row| row.base.id))
    }

    async fn account_sales_order(
        &self,
        account_id: &str,
        ex: &mut dyn Executor,
    ) -> Result<Option<(String, String)>> {
        Ok(self
            .db
            .receivable_accounts()
            .find_by_id(account_id, ex)
            .await?
            .map(|account| (account.base.id, account.sales_order_id.to_string())))
    }
}
