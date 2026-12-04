use std::collections::HashMap;

use erp_core::ids::{SalesOrderId, SalesOrderLineId, SalesOrderRevisionId};
use erp_core::money::Quantity;
use erp_read_fulfillment::fulfillment_center::sales_change_floor::load_sales_fulfillment_floor;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use crate::{Error, Result};

pub(super) async fn ensure_fulfillment_floor<'a>(
    db: &Database,
    sales_order_id: &SalesOrderId,
    base_revision_id: &SalesOrderRevisionId,
    target: impl IntoIterator<Item = (&'a SalesOrderLineId, Quantity)>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let target: HashMap<_, _> = target.into_iter().collect();
    let base_lines =
        db.sales_order_revision_lines().list_lines_by_revision(base_revision_id, executor).await?;
    let line_numbers: HashMap<_, _> =
        base_lines.into_iter().map(|line| (line.sales_order_line_id, line.line_no)).collect();
    let mut line_ids: Vec<_> = line_numbers.keys().cloned().collect();
    line_ids.extend(target.keys().map(|id| (*id).clone()));
    line_ids.sort_unstable_by(|left, right| left.as_ref().cmp(right.as_ref()));
    line_ids.dedup();
    let fulfilled = load_sales_fulfillment_floor(db, sales_order_id, &line_ids, executor).await?;
    for line in line_ids {
        if let Some(quantity) = fulfilled.get(&line)
            && !meets_fulfillment_floor(target.get(&line).copied(), *quantity)
        {
            let label = line_numbers
                .get(&line)
                .map_or_else(|| format!("销售明细 {line}"), |line_no| format!("第 {line_no} 行"));
            return Err(Error::BusinessLogicError(crate::errors::formatting::sales_change!(
                fulfillment_quantity_disallowed,
                quantity.to_decimal().normalize(),
                label = label
            )));
        }
    }
    Ok(())
}

// 目标版本移除明细等同于将该行数量改为零。
fn meets_fulfillment_floor(target: Option<Quantity>, fulfilled: Quantity) -> bool {
    target.map_or_else(|| fulfilled.to_decimal().is_zero(), |quantity| quantity >= fulfilled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cannot_remove_or_reduce_a_fulfilled_line_below_its_original_quantity() {
        let fulfilled = "2.125".parse().unwrap();
        assert!(!meets_fulfillment_floor(None, fulfilled));
        assert!(!meets_fulfillment_floor(Some("2.124999".parse().unwrap()), fulfilled));
        assert!(meets_fulfillment_floor(Some("2.125".parse().unwrap()), fulfilled));
        assert!(meets_fulfillment_floor(None, "0".parse().unwrap()));
    }
}
