//! 独立过账采购退货的数量事实。

use std::collections::HashMap;

use erp_core::ids::{PurchaseOrderId, PurchaseReturnOrderId};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::Executor;

use super::{PurchaseReturnLineRepositoryExt, ReturnsExt};
use crate::Result;
use crate::entity::returns::{PurchaseReturnLine, PurchaseReturnStatus, ReturnMode};

/// 已独立过账的采购退货行及其所属采购单和退回方式。
pub struct ConfirmedPurchaseReturnLine {
    /// 来源采购单。
    pub purchase_order_id: PurchaseOrderId,
    /// 退回方式，用于判断是否扣减合格入库数量。
    pub mode: ReturnMode,
    /// 退货数量及其对应的不可变采购版本行。
    pub line: PurchaseReturnLine,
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
                mode: order.return_mode,
                line,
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
