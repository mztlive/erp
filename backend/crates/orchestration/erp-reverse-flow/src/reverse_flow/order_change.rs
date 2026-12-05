//! 订单变更终审在同一事务内更新订单并同步关联退货。
use application_core::AuditActor;
use erp_order_to_cash::sales_change::SalesChangeProcess;
use erp_procure_to_pay::procure_to_pay::PurchaseOrderProcess;
use mongodb::Database;
use persistence_core::Executor;

use super::{sync_purchase_return_completion, sync_sales_return_finance};

pub async fn apply_sales_change(
    db: &Database,
    change: &SalesChangeProcess,
    id: &str,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> crate::Result<()> {
    let order = change.apply_effective_change_apply(id, actor, executor).await?;
    sync_sales_return_finance(db, &order, actor, executor).await
}

pub async fn apply_purchase_change(
    db: &Database,
    change: &PurchaseOrderProcess,
    id: &str,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> crate::Result<()> {
    let order = change.apply_effective_change_apply(id, actor, executor).await?;
    sync_purchase_return_completion(db, &order, actor, executor).await
}
