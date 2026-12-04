//! 红票过账后的退货待办与结案同步。实现放在应用装配之外，避免读模型叶子改动重编 HTTP 内核。

use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_core::ids::{PurchaseOrderId, SalesOrderId};
use erp_reverse_flow::reverse_flow::{sync_purchase_return_completion, sync_sales_return_finance};
use erp_runtime_ports::ReturnFinancePort;
use mongodb::Database;
use persistence_core::Executor;

pub fn return_finance(db: Database) -> Arc<dyn ReturnFinancePort> {
    Arc::new(ReturnFinance(db))
}

struct ReturnFinance(Database);

#[async_trait]
impl ReturnFinancePort for ReturnFinance {
    async fn sync_sales_return_finance(
        &self,
        order_id: &SalesOrderId,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> erp_query_error::Result<()> {
        sync_sales_return_finance(&self.0, order_id, actor, executor).await
    }

    async fn sync_purchase_return_completion(
        &self,
        order_id: &PurchaseOrderId,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> erp_query_error::Result<()> {
        sync_purchase_return_completion(&self.0, order_id, actor, executor).await
    }
}
