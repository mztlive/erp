//! 将采购退货版本行归集到当前采购的稳定明细。

use std::collections::HashMap;

use erp_core::ids::{PurchaseOrderId, PurchaseOrderRevisionLineId};
use erp_core::money::Quantity;
use erp_procurement::entity::purchase_order::{
    PurchaseOrder, PurchaseOrderRevisionLine, purchase_line_stable_key,
};
use erp_procurement::repository::PurchaseOrderExt;
use erp_returns::entity::returns::ReturnMode;
use erp_returns::repository::purchase_return_quantities::load_confirmed_purchase_return_lines;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use crate::{Error, Result};

#[derive(Default)]
pub(super) struct PurchaseReturnedQuantities {
    /// 所有已过账的退货减少应履约采购量。
    pub(super) total: HashMap<PurchaseOrderRevisionLineId, Quantity>,
    /// 只有公司仓退供应商的出库同时减少净实收量。
    pub(super) outbound: HashMap<PurchaseOrderRevisionLineId, Quantity>,
}

pub(super) async fn returned_quantities_by_current_line(
    db: &Database,
    orders: &[PurchaseOrder],
    current_lines: &[PurchaseOrderRevisionLine],
    executor: &mut dyn Executor,
) -> Result<PurchaseReturnedQuantities> {
    let purchase_by_current_revision = orders
        .iter()
        .filter_map(|order| {
            let revision = order.stable.current_revision_id.as_deref()?;
            Some((revision, order.base.id.as_str()))
        })
        .collect::<HashMap<_, _>>();
    let ids = purchase_by_current_revision.values().map(|id| PurchaseOrderId::new(*id)).collect::<Vec<_>>();
    let returned = load_confirmed_purchase_return_lines(db, &ids, executor).await?;
    if returned.is_empty() {
        return Ok(PurchaseReturnedQuantities::default());
    }
    let historical_ids =
        returned.iter().map(|row| row.line.purchase_order_revision_line_id.to_string()).collect::<Vec<_>>();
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
            .get(row.line.purchase_order_revision_line_id.as_ref())
            .ok_or_else(|| Error::NotFound("已过账采购退货缺少原采购版本行".into()))?;
        let candidates = current_by_stable
            .get(&(row.purchase_order_id.as_ref(), purchase_line_stable_key(historical)))
            .map_or(&[][..], Vec::as_slice);
        if let Some(current) = current_line_for_return(historical, candidates)? {
            let line_id = PurchaseOrderRevisionLineId::new(&current.base.id);
            let quantity = row.line.return_quantity;
            add_quantity(&mut quantities.total, &line_id, quantity)?;
            if row.mode == ReturnMode::CompanyWarehouseToSupplier {
                add_quantity(&mut quantities.outbound, &line_id, quantity)?;
            }
        }
    }
    Ok(quantities)
}

fn current_line_for_return<'a>(
    historical: &PurchaseOrderRevisionLine,
    candidates: &[&'a PurchaseOrderRevisionLine],
) -> Result<Option<&'a PurchaseOrderRevisionLine>> {
    match candidates {
        [] => Ok(None),
        [line] => Ok(Some(*line)),
        _ => {
            // 历史拆行先按原版本行身份，再按采购二次确认分行定位，避免同笔退货重复冲减。
            let exact = candidates.iter().copied().find(|line| line.base.id == historical.base.id);
            if exact.is_some() {
                return Ok(exact);
            }
            let mut matches = candidates.iter().copied().filter(|line| {
                historical.procurement_confirmation_line_id.is_some()
                    && historical.procurement_confirmation_line_id == line.procurement_confirmation_line_id
            });
            match (matches.next(), matches.next()) {
                (Some(line), None) => Ok(Some(line)),
                _ => Err(Error::BusinessLogicError("采购退货数量无法唯一归属当前采购拆分明细".into())),
            }
        },
    }
}

fn add_quantity(
    totals: &mut HashMap<PurchaseOrderRevisionLineId, Quantity>,
    line_id: &PurchaseOrderRevisionLineId,
    delta: Quantity,
) -> Result<()> {
    let prior = totals.get(line_id).map_or(Decimal::ZERO, |quantity| quantity.to_decimal());
    let total = prior
        .checked_add(delta.to_decimal())
        .ok_or_else(|| Error::BusinessLogicError("采购退货累计数量超出范围".into()))?;
    totals.insert(line_id.clone(), Quantity::try_from(total).map_err(Error::Logic)?);
    Ok(())
}
