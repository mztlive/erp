//! 资金来源读取所需的外域父单与开票授权事实。
use async_trait::async_trait;
use erp_identity::CompiledAccess;
use erp_query_error::Result;
use persistence_core::Executor;

#[derive(Clone, Copy)]
pub enum FundsParent {
    SalesOrder,
    PurchaseOrder,
    SupplierSettlement,
}

#[async_trait]
pub trait ApprovalSourceFacts: Send + Sync {
    async fn all_exist(&self, kind: FundsParent, ids: &[String], executor: &mut dyn Executor)
    -> Result<bool>;
    async fn visible(
        &self,
        kind: FundsParent,
        id: &str,
        access: &CompiledAccess,
        executor: &mut dyn Executor,
    ) -> Result<bool>;
    async fn invoice_pending(&self, request: &str, actor: &str, executor: &mut dyn Executor) -> Result<bool>;
}
