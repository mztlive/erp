//! 红票过账后的退货待办与结案同步。实现放在应用装配之外，避免读模型叶子改动重编 HTTP 内核。

use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_core::ids::{PurchaseOrderId, SalesOrderId};
use erp_finance_posting::{Error as PostingError, ReturnFinancePort};
use erp_reverse_flow::Error as ReverseError;
use erp_reverse_flow::reverse_flow::{sync_purchase_return_completion, sync_sales_return_finance};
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
    ) -> erp_finance_posting::Result<()> {
        sync_sales_return_finance(&self.0, order_id, actor, executor).await.map_err(posting_error)
    }

    async fn sync_purchase_return_completion(
        &self,
        order_id: &PurchaseOrderId,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> erp_finance_posting::Result<()> {
        sync_purchase_return_completion(&self.0, order_id, actor, executor).await.map_err(posting_error)
    }
}

fn posting_error(error: ReverseError) -> PostingError {
    match error {
        ReverseError::Internal(value) => PostingError::Internal(value),
        ReverseError::NotFound(value) => PostingError::NotFound(value),
        ReverseError::ValidationError(value) => PostingError::ValidationError(value),
        ReverseError::InvalidInput(value) => PostingError::InvalidInput(value),
        ReverseError::BusinessLogicError(value) => PostingError::BusinessLogicError(value),
        ReverseError::ConflictError(value) => PostingError::ConflictError(value),
        ReverseError::ReceiptDuplicate(value) => PostingError::ReceiptDuplicate(value),
        ReverseError::TransientTransaction(value) => PostingError::TransientTransaction(value),
        ReverseError::Forbidden(value) => PostingError::Forbidden(value),
        ReverseError::Unauthenticated(value) => PostingError::Unauthenticated(value),
        ReverseError::Logic(value) => PostingError::Logic(value),
        ReverseError::Rbac(value) => PostingError::Rbac(value),
        ReverseError::OutcomeUnknown(value) => PostingError::OutcomeUnknown(value),
        ReverseError::RepositoryError(value) => PostingError::RepositoryError(value),
        ReverseError::Coded(value) => PostingError::Coded(value),
    }
}
