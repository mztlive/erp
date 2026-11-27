//! 采购当前版本和候选生效版本的净收货进度。

use std::collections::HashMap;

use erp_core::ids::{PurchaseOrderId, PurchaseOrderRevisionLineId};
use erp_core::money::Quantity;
use erp_fulfillment::repository::FulfillmentExt;
use erp_procurement::entity::purchase_order::{
    ProgressStatus, PurchaseOrder, PurchaseOrderRevisionLine, receipt_progress_after_returns,
    rekey_to_current_lines,
};
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use super::change_bounds::all_revision_lines;
use super::return_quantities::{PurchaseReturnedQuantities, returned_quantities_by_current_line};
use crate::{Error, Result};

/// 已确认退货对当前选定采购版本的应收与实收影响。
pub struct WarehouseReceiptReturns(PurchaseReturnedQuantities);

impl WarehouseReceiptReturns {
    /// 扣除已过账采购退货后的应入库数量。
    pub fn expected(&self, line_id: &PurchaseOrderRevisionLineId, ordered: Quantity) -> Result<Quantity> {
        subtract(ordered, self.0.total.get(line_id).copied())
    }

    /// 扣除已过账仓库退货后的合格入库数量。
    pub fn received(&self, line_id: &PurchaseOrderRevisionLineId, received: Quantity) -> Result<Quantity> {
        subtract(received, self.0.outbound.get(line_id).copied())
    }

    /// 使用同一批退货事实和调用方累计的毛入库数量派生逐行进度。
    pub fn progress(
        &self,
        current_lines: &[PurchaseOrderRevisionLine],
        received: &HashMap<PurchaseOrderRevisionLineId, Quantity>,
    ) -> ProgressStatus {
        receipt_progress_after_returns(current_lines, received, &self.0.total, &self.0.outbound)
    }
}

/// 在调用方快照内，将采购退货映射至指定采购版本的各行。
pub async fn load_warehouse_receipt_returns(
    db: &Database,
    order: &PurchaseOrder,
    current_lines: &[PurchaseOrderRevisionLine],
    executor: &mut dyn Executor,
) -> Result<WarehouseReceiptReturns> {
    returned_quantities_by_current_line(db, std::slice::from_ref(order), current_lines, executor)
        .await
        .map(WarehouseReceiptReturns)
}

/// 在调用方快照内读取跨版本合格入库和已过账退货，按指定版本计算净收货进度。
pub async fn load_receipt_progress(
    db: &Database,
    order: &PurchaseOrder,
    current_lines: &[PurchaseOrderRevisionLine],
    executor: &mut dyn Executor,
) -> Result<ProgressStatus> {
    let order_id = PurchaseOrderId::new(&order.base.id);
    let all_lines = all_revision_lines(db, &order_id, executor).await?;
    let received =
        db.fulfillment().qualified_received_totals_by_purchase_revision_line(&order_id, executor).await?;
    let received = rekey_to_current_lines(current_lines, &all_lines, &received).map_err(Error::Logic)?;
    let returns = load_warehouse_receipt_returns(db, order, current_lines, executor).await?;
    Ok(returns.progress(current_lines, &received))
}

fn subtract(gross: Quantity, returned: Option<Quantity>) -> Result<Quantity> {
    let returned = returned.map_or(Decimal::ZERO, |quantity| quantity.to_decimal());
    Quantity::try_from((gross.to_decimal() - returned).max(Decimal::ZERO)).map_err(Error::Logic)
}
