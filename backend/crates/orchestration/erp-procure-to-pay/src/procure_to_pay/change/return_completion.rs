//! 已核实直退只有在关联采购数量实际减少后，才随采购改单结案。
use std::collections::HashMap;

use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::service::purchase_order::change::EffectiveChangeWrite;
use erp_returns::entity::returns::PurchaseReturnStatus;
use erp_returns::repository::direct_return::confirmed_direct_returns;
use erp_returns::service::direct_return_completion::complete_direct_returns;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use crate::{Error, Result};

pub(super) async fn complete_settled_returns(
    db: &Database,
    change: &EffectiveChangeWrite,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut orders = confirmed_direct_returns(db, &change.order.base.id, executor).await?;
    let source_ids = orders
        .iter()
        .filter(|order| order.stable.status() == PurchaseReturnStatus::Returned)
        .filter_map(|order| order.direct_return.as_ref())
        .flat_map(|receipt| receipt.request.lines.iter().map(|line| line.purchase_line_id.clone()))
        .collect::<Vec<_>>();
    if source_ids.is_empty() {
        return Ok(());
    }

    let bases = db
        .purchase_order_revision_lines()
        .list_active_by_ids(&source_ids, executor)
        .await?
        .into_iter()
        .map(|line| (line.base.id.clone(), line))
        .collect::<HashMap<_, _>>();
    let mut revised = HashMap::<&str, Decimal>::new();
    for line in &change.revision_lines {
        if let (Some(id), Some(quantity)) = (&line.sales_order_line_id, line.quantity) {
            *revised.entry(id.as_ref()).or_default() += quantity.to_decimal();
        }
    }

    let mut covered = HashMap::<String, Decimal>::new();
    for order in &orders {
        if order.stable.status() == PurchaseReturnStatus::Completed
            && let Some(receipt) = &order.direct_return
        {
            for line in &receipt.request.lines {
                *covered.entry(line.purchase_line_id.clone()).or_default() += line.quantity.to_decimal();
            }
        }
    }
    orders.sort_unstable_by(|left, right| {
        (left.base.created_at, &left.base.id).cmp(&(right.base.created_at, &right.base.id))
    });
    let mut ready = Vec::new();
    for order in orders {
        let Some(receipt) =
            order.direct_return.as_ref().filter(|_| order.stable.status() == PurchaseReturnStatus::Returned)
        else {
            continue;
        };
        let mut fully_reduced = true;
        for returned in &receipt.request.lines {
            let line = bases
                .get(&returned.purchase_line_id)
                .ok_or_else(|| Error::NotFound("直退所依据的原采购明细不存在".into()))?;
            let sales_line = line
                .sales_order_line_id
                .as_ref()
                .ok_or_else(|| Error::BusinessLogicError("原采购明细缺少销售来源".into()))?;
            let original = line
                .quantity
                .ok_or_else(|| Error::BusinessLogicError("原采购明细没有数量".into()))?
                .to_decimal();
            let remaining = revised.get(sales_line.as_ref()).copied().unwrap_or_default();
            let prior = covered.get(&returned.purchase_line_id).copied().unwrap_or_default();
            fully_reduced &= reduction_covers(original, remaining, prior, returned.quantity.to_decimal());
        }
        if fully_reduced {
            for line in &receipt.request.lines {
                *covered.entry(line.purchase_line_id.clone()).or_default() += line.quantity.to_decimal();
            }
            ready.push(order);
        }
    }
    // 采购改单生效已校验实付、已收票和应付差额；逐单消耗同一采购版本的减量。
    complete_direct_returns(db, ready, &change.order.sales_order_id, actor_id, executor).await?;
    Ok(())
}

fn reduction_covers(original: Decimal, revised: Decimal, settled: Decimal, returned: Decimal) -> bool {
    original
        .checked_sub(revised)
        .and_then(|reduced| reduced.checked_sub(settled))
        .is_some_and(|available| available >= returned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn purchase_reduction_cannot_be_used_to_close_two_returns() {
        let original = Decimal::from(5);
        let revised = Decimal::from(4);
        assert!(reduction_covers(original, revised, Decimal::ZERO, Decimal::ONE));
        assert!(!reduction_covers(original, revised, Decimal::ONE, Decimal::ONE));
        assert!(!reduction_covers(original, original, Decimal::ZERO, Decimal::ONE));
    }
}
