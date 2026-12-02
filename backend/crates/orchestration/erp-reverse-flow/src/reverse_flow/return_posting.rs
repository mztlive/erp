//! 销售及采购退货确认后的红字分录与单据过账凭据。

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_core::ids::{PurchaseReturnOrderId, SalesReturnCaseId};
use erp_core::money::Amount;
use erp_finance::service::payable::purchase_return_reduction::{
    PurchaseReturnReductionInput, post_purchase_return_reduction,
};
use erp_finance::service::receivable::sales_return_reduction::{
    SalesReturnReductionInput, post_sales_return_reduction,
};
use erp_procure_to_pay::procure_to_pay::sync_procurement_coverage_after_return;
use erp_procurement::entity::purchase_order::PurchaseOrder;
use erp_procurement::repository::PurchaseOrderExt;
use erp_returns::entity::returns::{PurchaseReturnOrder, ReturnRoute, SalesReturnCase};
use erp_sales::repository::SalesOrderExt;
use mongodb::Database;
use persistence_core::Executor;

use super::return_closure::{guard_sales_order, sync_sales_return_finance};
use super::return_tasks::assign_sales_return_finance_tasks;
use super::sales_return_execution::sync_sales_order_acceptance_after_return_change;
use crate::{Result, ReverseFlowPorts};

pub(super) async fn post_sales_credit(
    db: &Database,
    case: &mut SalesReturnCase,
    amount: Amount,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let posted_at = Instant::now();
    case.record_credit_posting(amount, posted_at)?;
    guard_sales_order(db, &case.sales_order_id, actor.id(), executor).await?;
    if amount > Amount::zero() {
        post_sales_return_reduction(
            db,
            SalesReturnReductionInput {
                sales_order_id: case.sales_order_id.clone(),
                sales_return_case_id: SalesReturnCaseId::new(&case.base.id),
                reduction_amount: amount,
                posted_at,
                updated_by: actor.id().to_owned(),
            },
            executor,
        )
        .await?;
    }
    Ok(())
}

pub(super) async fn sync_posted_sales_credit(
    db: &Database,
    rbac: &ReverseFlowPorts,
    case: &SalesReturnCase,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let order =
        db.sales_orders().find_by_id(case.sales_order_id.as_ref(), executor).await?.ok_or_else(
            crate::errors::messages::reverse_flow::guard_sales_order_source_sales_order_not_found,
        )?;
    assign_sales_return_finance_tasks(db, rbac, &order, case, executor).await?;
    sync_sales_return_finance(db, &case.sales_order_id, actor, executor).await?;
    sync_sales_order_acceptance_after_return_change(
        db,
        rbac,
        &case.sales_order_id,
        actor.id(),
        true,
        executor,
    )
    .await?;
    if case.return_route != ReturnRoute::DirectToSupplier {
        sync_procurement_coverage_after_return(db, &case.sales_order_id, executor).await?;
    }
    Ok(())
}

pub(super) async fn post_purchase_debit(
    db: &Database,
    order: &mut PurchaseReturnOrder,
    purchase: &PurchaseOrder,
    amount: Amount,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let posted_at = Instant::now();
    order.record_debit_posting(amount, posted_at)?;
    guard_sales_order(db, &purchase.sales_order_id, actor.id(), executor).await?;
    let mut purchase = purchase.clone();
    purchase.stable.touch(actor.id());
    db.purchase_orders().update(&mut purchase, executor).await?;
    if amount > Amount::zero() {
        let account = post_purchase_return_reduction(
            db,
            PurchaseReturnReductionInput {
                purchase_order_id: order.purchase_order_id.clone(),
                purchase_return_order_id: PurchaseReturnOrderId::new(&order.base.id),
                supplier_id: purchase.supplier_id.clone(),
                reduction_amount: amount,
                posted_at,
                updated_by: actor.id().to_owned(),
            },
            executor,
        )
        .await?;
        if account.over_settled_total > Amount::zero() && order.supplier_confirmation.is_none() {
            return Err(
                crate::errors::messages::reverse_flow::post_purchase_debit_purchase_return_payment_blocked(),
            );
        }
    }
    Ok(())
}
