//! 同事务刷新已退货采购单的仓库入库进度。

use erp_core::ids::{PurchaseOrderId, PurchaseOrderRevisionId};
use erp_procurement::entity::purchase_order::FulfillmentResponsibility;
use erp_procurement::repository::PurchaseOrderExt;
use erp_read_purchase::purchase_center::receipt_progress::load_receipt_progress;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

/// 退货过账后沿原事务重算仓库采购的净入库进度；其他履约方式无需入库。
pub async fn refresh_warehouse_receipt_progress(
    db: &Database,
    purchase_order_id: &PurchaseOrderId,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut order = db
        .purchase_orders()
        .find_by_id(purchase_order_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::procure_to_pay::source_purchase_order_not_found)?;
    if order.fulfillment_responsibility != FulfillmentResponsibility::Warehouse {
        return Ok(());
    }
    let revision_id = order
        .stable
        .current_revision_id
        .as_deref()
        .ok_or_else(crate::errors::messages::procure_to_pay::purchase_order_not_effective)?;
    let lines =
        db.purchase_order().list_revision_lines(&PurchaseOrderRevisionId::new(revision_id), executor).await?;
    let progress = load_receipt_progress(db, &order, &lines, executor).await?;
    // 与入库过账竞争同一采购版本，防止退货和新入库分别看到过时事实。
    order.set_fulfillment_progress(progress, actor_id);
    db.purchase_orders().update(&mut order, executor).await?;
    Ok(())
}
