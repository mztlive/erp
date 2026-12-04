//! 读取已过账采购退货后，在同一快照内交采购域按当前采购版本归集。
use erp_core::ids::PurchaseOrderId;
use erp_procurement::entity::purchase_order::{PurchaseOrder, PurchaseOrderRevisionLine};
pub(super) use erp_procurement::service::purchase_order::return_quantities::PurchaseReturnedQuantities;
use erp_procurement::service::purchase_order::return_quantities::{PostedReturnLine, by_current_line};
use erp_returns::repository::purchase_return_quantities::load_confirmed_purchase_return_lines;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

pub(super) async fn returned_quantities_by_current_line(
    db: &Database,
    order: &PurchaseOrder,
    current_lines: &[PurchaseOrderRevisionLine],
    executor: &mut dyn Executor,
) -> Result<PurchaseReturnedQuantities> {
    if order.stable.current_revision_id.is_none() {
        return Ok(PurchaseReturnedQuantities::default());
    }
    let returned =
        load_confirmed_purchase_return_lines(db, &[PurchaseOrderId::new(&order.base.id)], executor)
            .await?
            .into_iter()
            .map(|row| PostedReturnLine {
                purchase_order_id: row.purchase_order_id,
                revision_line_id: row.revision_line_id,
                quantity: row.quantity,
                warehouse_outbound: row.warehouse_outbound,
            })
            .collect::<Vec<_>>();
    Ok(by_current_line(db, std::slice::from_ref(order), current_lines, &returned, executor).await?)
}
