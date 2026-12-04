//! 独立过账采购退货的数量事实。

use std::collections::HashMap;

use erp_core::ids::{PurchaseOrderId, PurchaseOrderRevisionLineId, PurchaseReturnOrderId};
use erp_core::money::Quantity;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::Executor;

use super::{PurchaseReturnLineRepositoryExt, ReturnsExt};
use crate::Result;
use crate::entity::returns::{PurchaseReturnStatus, ReturnMode};

/// 已独立过账的采购退货行及其所属采购单和退回方式。
pub struct ConfirmedPurchaseReturnLine {
    /// 来源采购单。
    pub purchase_order_id: PurchaseOrderId,
    pub revision_line_id: PurchaseOrderRevisionLineId,
    pub quantity: Quantity,
    /// 公司仓退回供应商同时冲减合格入库量。
    pub warehouse_outbound: bool,
}

/// 在调用方事务快照内批量读取独立过账的采购退货量。
/// 历史退货由其原改单承载减量，查询仅纳入带红字过账凭据的退货以避免重复冲减。
pub async fn load_confirmed_purchase_return_lines(
    db: &Database,
    purchase_ids: &[PurchaseOrderId],
    executor: &mut dyn Executor,
) -> Result<Vec<ConfirmedPurchaseReturnLine>> {
    if purchase_ids.is_empty() {
        return Ok(Vec::new());
    }
    let orders = db.purchase_return_orders().find_many(confirmed_filter(purchase_ids), executor).await?;
    let ids = orders.iter().map(|row| PurchaseReturnOrderId::new(&row.base.id)).collect::<Vec<_>>();
    let orders = orders.into_iter().map(|row| (row.base.id.clone(), row)).collect::<HashMap<_, _>>();
    let lines = db.purchase_return_lines().find_lines_by_orders(&ids, executor).await?;
    Ok(lines
        .into_iter()
        .filter_map(|line| {
            let order = orders.get(line.purchase_return_order_id.as_ref())?;
            Some(ConfirmedPurchaseReturnLine {
                purchase_order_id: order.purchase_order_id.clone(),
                revision_line_id: line.purchase_order_revision_line_id,
                quantity: line.return_quantity,
                warehouse_outbound: order.return_mode == ReturnMode::CompanyWarehouseToSupplier,
            })
        })
        .collect())
}

fn confirmed_filter(purchase_ids: &[PurchaseOrderId]) -> Document {
    doc! {
        "purchase_order_id": { "$in": purchase_ids.iter().map(ToString::to_string).collect::<Vec<_>>() },
        "status": { "$in": [PurchaseReturnStatus::Returned.as_str(), PurchaseReturnStatus::Completed.as_str()] },
        "debit_posted_at": { "$ne": null },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantity_filter_requires_return_confirmation_and_independent_posting() {
        assert_eq!(
            confirmed_filter(&[PurchaseOrderId::new("po-1"), PurchaseOrderId::new("po-2")]),
            doc! {
                "purchase_order_id": { "$in": ["po-1", "po-2"] },
                "status": { "$in": ["returned", "completed"] },
                "debit_posted_at": { "$ne": null },
            }
        );
    }
}
