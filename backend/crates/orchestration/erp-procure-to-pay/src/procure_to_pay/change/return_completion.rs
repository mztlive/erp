//! 已核实直退及已出库公司仓退货，在关联采购数量按销售行汇总实际减少后，随采购改单结案。
use std::collections::{BTreeMap, HashMap};

use erp_core::ids::{PurchaseOrderRevisionId, PurchaseReturnOrderId};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_procurement::service::purchase_order::change::EffectiveChangeWrite;
use erp_returns::entity::returns::{PurchaseReturnStatus, ReturnMode};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::direct_return::{confirmed_direct_returns, returned_warehouse_returns};
use erp_returns::repository::prelude::*;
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
    orders.extend(returned_warehouse_returns(db, &change.order.base.id, executor).await?);
    if !orders.iter().any(|order| order.stable.status() == PurchaseReturnStatus::Returned) {
        return Ok(());
    }

    let order_ids: Vec<PurchaseReturnOrderId> =
        orders.iter().map(|order| PurchaseReturnOrderId::new(order.base.id.clone())).collect();
    let return_lines_all = db.purchase_return_lines().find_lines_by_orders(&order_ids, executor).await?;
    let mut lines_by_order: HashMap<&str, Vec<&erp_returns::entity::returns::PurchaseReturnLine>> =
        HashMap::new();
    for line in &return_lines_all {
        lines_by_order.entry(line.purchase_return_order_id.as_ref()).or_default().push(line);
    }

    // 收集全部涉及的原采购版本行，并按采购版本汇总各销售行的原采购总量（修正拆行采购时单行原量 vs 汇总改后量的口径错配）。
    let mut source_line_ids: Vec<String> = Vec::new();
    for order in &orders {
        if let Some(receipt) = &order.direct_return {
            source_line_ids.extend(receipt.request.lines.iter().map(|line| line.purchase_line_id.clone()));
        }
        if let Some(lines) = lines_by_order.get(order.base.id.as_str()) {
            source_line_ids.extend(lines.iter().map(|line| line.purchase_order_revision_line_id.to_string()));
        }
    }
    source_line_ids.sort();
    source_line_ids.dedup();
    if source_line_ids.is_empty() {
        return Ok(());
    }

    let bases = db
        .purchase_order_revision_lines()
        .list_active_by_ids(&source_line_ids, executor)
        .await?
        .into_iter()
        .map(|line| (line.base.id.clone(), line))
        .collect::<HashMap<_, _>>();

    let mut revision_ids: Vec<PurchaseOrderRevisionId> =
        bases.values().map(|line| line.purchase_order_revision_id.clone()).collect();
    revision_ids.sort_by(|a, b| a.as_ref().cmp(b.as_ref()));
    revision_ids.dedup();
    let all_rev_lines =
        db.purchase_order_revision_lines().find_lines_by_revision_ids(&revision_ids, executor).await?;
    let mut original_by_rev_sales_line: HashMap<(String, String), Decimal> = HashMap::new();
    for line in &all_rev_lines {
        if let (Some(so_line), Some(qty)) = (&line.sales_order_line_id, line.quantity) {
            *original_by_rev_sales_line
                .entry((line.purchase_order_revision_id.to_string(), so_line.to_string()))
                .or_default() += qty.to_decimal();
        }
    }

    let mut revised = HashMap::<String, Decimal>::new();
    for line in &change.revision_lines {
        if let (Some(id), Some(quantity)) = (&line.sales_order_line_id, line.quantity) {
            *revised.entry(id.to_string()).or_default() += quantity.to_decimal();
        }
    }

    // 统计每个 (原采购版本, 销售行) 已被既往已完成退货单消耗的减量额度。
    let mut covered = HashMap::<(String, String), Decimal>::new();
    for order in &orders {
        if order.stable.status() == PurchaseReturnStatus::Completed {
            for ((rev_id, so_line), qty) in order_returned_by_rev_sales_line(order, &lines_by_order, &bases)?
            {
                *covered.entry((rev_id, so_line)).or_default() += qty;
            }
        }
    }

    orders.sort_unstable_by(|left, right| {
        (left.base.created_at, &left.base.id).cmp(&(right.base.created_at, &right.base.id))
    });
    let mut ready = Vec::new();
    for order in orders {
        if order.stable.status() != PurchaseReturnStatus::Returned {
            continue;
        }
        let needed = order_returned_by_rev_sales_line(&order, &lines_by_order, &bases)?;
        if needed.is_empty() {
            continue;
        }
        let mut fully_reduced = true;
        for ((rev_id, so_line), qty) in &needed {
            let original = original_by_rev_sales_line
                .get(&(rev_id.clone(), so_line.clone()))
                .copied()
                .unwrap_or_default();
            let remaining = revised.get(so_line).copied().unwrap_or_default();
            let prior = covered.get(&(rev_id.clone(), so_line.clone())).copied().unwrap_or_default();
            fully_reduced &= reduction_covers(original, remaining, prior, *qty);
        }
        if fully_reduced {
            for (key, qty) in needed {
                *covered.entry(key).or_default() += qty;
            }
            ready.push(order);
        }
    }
    // 采购改单生效已校验实付、已收票和应付差额；逐单消耗同一采购版本的减量。
    complete_direct_returns(db, ready, &change.order.sales_order_id, actor_id, executor).await?;
    Ok(())
}

fn order_returned_by_rev_sales_line(
    order: &erp_returns::entity::returns::PurchaseReturnOrder,
    lines_by_order: &HashMap<&str, Vec<&erp_returns::entity::returns::PurchaseReturnLine>>,
    bases: &HashMap<String, erp_procurement::entity::purchase_order::PurchaseOrderRevisionLine>,
) -> Result<BTreeMap<(String, String), Decimal>> {
    let mut grouped = BTreeMap::<(String, String), Decimal>::new();
    if order.return_mode == ReturnMode::DirectToSupplier
        && let Some(receipt) = &order.direct_return
    {
        for returned in &receipt.request.lines {
            let line = bases
                .get(&returned.purchase_line_id)
                .ok_or_else(|| Error::NotFound("直退所依据的原采购明细不存在".into()))?;
            let sales_line = line
                .sales_order_line_id
                .as_ref()
                .ok_or_else(|| Error::BusinessLogicError("原采购明细缺少销售来源".into()))?;
            *grouped
                .entry((line.purchase_order_revision_id.to_string(), sales_line.to_string()))
                .or_default() += returned.quantity.to_decimal();
        }
        return Ok(grouped);
    }
    if let Some(lines) = lines_by_order.get(order.base.id.as_str()) {
        for returned in lines {
            let line = bases
                .get(returned.purchase_order_revision_line_id.as_ref())
                .ok_or_else(|| Error::NotFound("采购退货所依据的原采购明细不存在".into()))?;
            let Some(sales_line) = line.sales_order_line_id.as_ref() else {
                continue;
            };
            *grouped
                .entry((line.purchase_order_revision_id.to_string(), sales_line.to_string()))
                .or_default() += returned.return_quantity.to_decimal();
        }
    }
    Ok(grouped)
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

    #[test]
    fn split_po_lines_for_same_sales_line_aggregate_before_reduction_check() {
        // 拆行采购：同一销售行拆为 2 条采购行（3 + 2 = 5），采购变更总减量为 2（剩余 3），
        // 无论是直退还是公司仓退货单，按 (revision_id, sales_order_line_id) 聚合原总量 5 与改后 3 均能正确覆盖退货量 2。
        let split_original = Decimal::from(3) + Decimal::from(2);
        let revised_total = Decimal::from(3);
        assert!(reduction_covers(split_original, revised_total, Decimal::ZERO, Decimal::from(2)));
        assert!(!reduction_covers(split_original, revised_total, Decimal::from(1), Decimal::from(2)));
    }
}
