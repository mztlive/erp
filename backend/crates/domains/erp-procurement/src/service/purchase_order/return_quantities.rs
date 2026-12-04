//! 将采购退货版本行归集到当前采购的稳定明细。

use std::collections::HashMap;

use erp_core::ids::{PurchaseOrderId, PurchaseOrderRevisionLineId};
use erp_core::money::Quantity;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use crate::entity::purchase_order::{
    PurchaseOrder, PurchaseOrderRevisionLine, current_line_for_return, purchase_line_stable_key,
};
use crate::repository::PurchaseOrderExt;
use crate::{Error, Result};

/// 采购消费的已过账退货份额，外域单据在原执行器上解析后传入。
pub struct PostedReturnLine {
    pub purchase_order_id: PurchaseOrderId,
    pub revision_line_id: PurchaseOrderRevisionLineId,
    pub quantity: Quantity,
    pub warehouse_outbound: bool,
}

#[derive(Default)]
pub struct PurchaseReturnedQuantities {
    /// 所有已过账的退货减少应履约采购量。
    pub total: HashMap<PurchaseOrderRevisionLineId, Quantity>,
    /// 只有公司仓退供应商的出库同时减少净实收量。
    pub outbound: HashMap<PurchaseOrderRevisionLineId, Quantity>,
}

/// 按同一采购单的稳定明细匹配历史行，分别累计应退与公司仓实退数量。
pub async fn by_current_line(
    db: &Database,
    orders: &[PurchaseOrder],
    current_lines: &[PurchaseOrderRevisionLine],
    returned: &[PostedReturnLine],
    executor: &mut dyn Executor,
) -> Result<PurchaseReturnedQuantities> {
    if returned.is_empty() {
        return Ok(PurchaseReturnedQuantities::default());
    }
    let purchase_by_current_revision = orders
        .iter()
        .filter_map(|order| {
            let revision = order.stable.current_revision_id.as_deref()?;
            Some((revision, order.base.id.as_str()))
        })
        .collect::<HashMap<_, _>>();
    let historical_ids = returned.iter().map(|row| row.revision_line_id.to_string()).collect::<Vec<_>>();
    let historical = db.purchase_order_revision_lines().list_active_by_ids(&historical_ids, executor).await?;
    let historical_by_id =
        historical.iter().map(|line| (line.base.id.as_str(), line)).collect::<HashMap<_, _>>();
    let mut current_by_stable = HashMap::<(&str, String), Vec<&PurchaseOrderRevisionLine>>::new();
    for line in current_lines {
        // 拟生效采购版本未写入当前指针时，单张采购也可用于改单生效前重算。
        let purchase_id = purchase_by_current_revision
            .get(line.purchase_order_revision_id.as_ref())
            .copied()
            .or(match orders {
                [order] => Some(order.base.id.as_str()),
                _ => None,
            });
        let Some(purchase_id) = purchase_id else {
            continue;
        };
        current_by_stable.entry((purchase_id, purchase_line_stable_key(line))).or_default().push(line);
    }

    let mut quantities = PurchaseReturnedQuantities::default();
    for row in returned {
        let historical = historical_by_id
            .get(row.revision_line_id.as_ref())
            .ok_or_else(crate::error::messages::purchase_order::posted_purchase_return_source_line_missing)?;
        let candidates = current_by_stable
            .get(&(row.purchase_order_id.as_ref(), purchase_line_stable_key(historical)))
            .map_or(&[][..], Vec::as_slice);
        if let Some(current) = current_line_for_return(historical, candidates)? {
            let line_id = PurchaseOrderRevisionLineId::new(&current.base.id);
            let quantity = row.quantity;
            add_quantity(&mut quantities.total, &line_id, quantity)?;
            if row.warehouse_outbound {
                add_quantity(&mut quantities.outbound, &line_id, quantity)?;
            }
        }
    }
    Ok(quantities)
}

fn add_quantity(
    totals: &mut HashMap<PurchaseOrderRevisionLineId, Quantity>,
    line_id: &PurchaseOrderRevisionLineId,
    delta: Quantity,
) -> Result<()> {
    let prior = totals.get(line_id).map_or(Decimal::ZERO, |quantity| quantity.to_decimal());
    let total = prior
        .checked_add(delta.to_decimal())
        .ok_or_else(crate::error::messages::purchase_order::purchase_return_quantity_overflow)?;
    totals.insert(line_id.clone(), Quantity::try_from(total).map_err(Error::Logic)?);
    Ok(())
}
