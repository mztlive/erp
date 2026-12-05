//! 进程启动时注入的共享端口合同。

use application_core::AuditActor;
use async_trait::async_trait;
use erp_core::ids::{PurchaseOrderId, SalesOrderId};
use erp_query_error::{Error, Result};
use persistence_core::Executor;

pub mod invoice_grants;

/// 将红票过账后的退货待办与结案同步到原事务。
#[async_trait]
pub trait ReturnFinancePort: Send + Sync {
    /// 按销售单同步客户退货财务待办并检查售后结案。
    async fn sync_sales_return_finance(
        &self,
        order_id: &SalesOrderId,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<()>;

    /// 供应商财务待办同步后，检查同一采购单下的退货结案。
    async fn sync_purchase_return_completion(
        &self,
        order_id: &PurchaseOrderId,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<()>;
}

/// 测试和未接线进程使用的失败关闭实现。
#[derive(Debug, Default)]
pub struct FailClosedReturnFinance;

const UNCONFIGURED: &str = "退货财务同步尚未装配";

#[async_trait]
impl ReturnFinancePort for FailClosedReturnFinance {
    async fn sync_sales_return_finance(
        &self,
        _order_id: &SalesOrderId,
        _actor: &AuditActor,
        _executor: &mut dyn Executor,
    ) -> Result<()> {
        Err(Error::Internal(UNCONFIGURED.into()))
    }

    async fn sync_purchase_return_completion(
        &self,
        _order_id: &PurchaseOrderId,
        _actor: &AuditActor,
        _executor: &mut dyn Executor,
    ) -> Result<()> {
        Err(Error::Internal(UNCONFIGURED.into()))
    }
}
