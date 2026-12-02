//! 无实物采购退货按稳定采购明细预占可退数量。

use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;

use erp_core::ids::{PurchaseOrderId, PurchaseOrderRevisionId, PurchaseReturnOrderId};
use erp_core::money::Quantity;
use erp_procurement::entity::purchase_order::{
    PurchaseLineType, PurchaseOrder, PurchaseOrderRevisionLine, purchase_line_stable_key,
};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_returns::entity::returns::{PurchaseReturnLine, PurchaseReturnOrder, PurchaseReturnStatus};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use crate::{Error, Result};

// 创建、编辑、提交及终审共用数量校验。调用方必须在同一事务写入原采购单版本。
pub(super) async fn ensure_no_physical_capacity(
    db: &Database,
    order: &PurchaseOrder,
    requested: &[PurchaseReturnLine],
    current_return_id: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let purchase_id = PurchaseOrderId::new(&order.base.id);
    let current_revision = order
        .stable
        .current_revision_id
        .as_deref()
        .ok_or_else(crate::errors::messages::reverse_flow::purchase_order_return_not_effective)?;
    let revision_ids = db
        .purchase_order()
        .list_revisions_by_order(&purchase_id, executor)
        .await?
        .into_iter()
        .map(|revision| PurchaseOrderRevisionId::new(revision.base.id))
        .collect::<Vec<_>>();
    let lines =
        db.purchase_order_revision_lines().find_lines_by_revision_ids(&revision_ids, executor).await?;

    let mut source_by_id = HashMap::new();
    let mut current_by_stable = HashMap::<String, Vec<&PurchaseOrderRevisionLine>>::new();
    for line in lines.iter().filter(|line| line.line_type == PurchaseLineType::ItemService) {
        if line.purchase_order_revision_id.as_ref() == current_revision && line.quantity.is_some() {
            current_by_stable.entry(purchase_line_stable_key(line)).or_default().push(line);
        }
        source_by_id.insert(line.base.id.as_str(), line);
    }

    let held_ids = db
        .purchase_return_orders()
        .find_by_purchase_order(&purchase_id, executor)
        .await?
        .into_iter()
        .filter(|prior| holds_independent_quantity(prior, current_return_id))
        .map(|prior| PurchaseReturnOrderId::new(prior.base.id))
        .collect::<Vec<_>>();
    let held_lines = db.purchase_return_lines().find_lines_by_orders(&held_ids, executor).await?;
    let mut held = BTreeMap::new();
    for line in held_lines {
        if let Some(source) = source_by_id.get(line.purchase_order_revision_line_id.as_ref())
            && let Some(current) = current_line(source, &current_by_stable)?
        {
            add_quantity(&mut held, current.base.id.clone(), line.return_quantity)?;
        }
    }

    let mut totals = BTreeMap::new();
    for line in requested {
        let source = source_by_id
            .get(line.purchase_order_revision_line_id.as_ref())
            .ok_or_else(invalid_source_line)?;
        let current = current_line(source, &current_by_stable)?.ok_or_else(invalid_source_line)?;
        add_quantity(&mut totals, current.base.id.clone(), line.return_quantity)?;
    }

    for (key, total) in totals {
        let current = source_by_id.get(key.as_str()).ok_or_else(invalid_source_line)?;
        let ordered = current.quantity.ok_or_else(invalid_source_line)?;
        let available = available_to_return(ordered, held.get(&key).copied())?;
        if total > available {
            return Err(Error::BusinessLogicError(crate::errors::formatting::reverse_flow!(
                procurement_return_blocked,
                current.line_no,
                total.to_decimal().normalize(),
                available.to_decimal().normalize()
            )));
        }
    }
    Ok(())
}

fn invalid_source_line() -> Error {
    crate::errors::messages::reverse_flow::return_purchase_order_product_blocked()
}

fn current_line<'a>(
    source: &PurchaseOrderRevisionLine,
    current_by_stable: &HashMap<String, Vec<&'a PurchaseOrderRevisionLine>>,
) -> Result<Option<&'a PurchaseOrderRevisionLine>> {
    let current = current_by_stable.get(&purchase_line_stable_key(source)).map_or(&[][..], Vec::as_slice);
    if current.len() <= 1 {
        return Ok(current.first().copied());
    }
    if let Some(exact) = current.iter().copied().find(|line| line.base.id == source.base.id) {
        return Ok(Some(exact));
    }
    let mut matches = current.iter().copied().filter(|line| {
        source.procurement_confirmation_line_id.is_some()
            && source.procurement_confirmation_line_id == line.procurement_confirmation_line_id
    });
    match (matches.next(), matches.next()) {
        (Some(line), None) => Ok(Some(line)),
        _ => Err(crate::errors::messages::reverse_flow::purchase_return_quantity_unavailable()),
    }
}

fn holds_independent_quantity(order: &PurchaseReturnOrder, current_id: Option<&str>) -> bool {
    if current_id == Some(order.base.id.as_str()) {
        return false;
    }
    match order.stable.status() {
        PurchaseReturnStatus::Rejected | PurchaseReturnStatus::Voided => false,
        // 旧方案已结案的退货量由原采购改单承载。
        PurchaseReturnStatus::Completed => order.debit_posted_at.is_some(),
        _ => true,
    }
}

fn add_quantity(totals: &mut BTreeMap<String, Quantity>, key: String, quantity: Quantity) -> Result<()> {
    let current = totals.entry(key).or_insert(Quantity::from_str("0")?);
    let total = current
        .to_decimal()
        .checked_add(quantity.to_decimal())
        .ok_or_else(crate::errors::messages::reverse_flow::purchase_return_quantity_scope_out_of_range)?;
    *current = Quantity::try_from(total)?;
    Ok(())
}

fn available_to_return(ordered: Quantity, held: Option<Quantity>) -> Result<Quantity> {
    let zero = Quantity::from_str("0")?.to_decimal();
    let held = held.map_or(zero, Quantity::to_decimal);
    let available = ordered
        .to_decimal()
        .checked_sub(held)
        .ok_or_else(crate::errors::messages::reverse_flow::purchase_return_quantity_out_of_range)?;
    Ok(Quantity::try_from(available.max(zero))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prior_returns_share_the_same_stable_line_capacity() {
        let mut held = BTreeMap::new();
        add_quantity(&mut held, "line-1".into(), "2.5".parse().unwrap()).unwrap();
        add_quantity(&mut held, "line-1".into(), "3".parse().unwrap()).unwrap();
        let available = available_to_return("10".parse().unwrap(), held.get("line-1").copied()).unwrap();
        assert_eq!(available, "4.5".parse().unwrap());
        assert_eq!(
            available_to_return("4".parse().unwrap(), held.get("line-1").copied()).unwrap(),
            "0".parse().unwrap()
        );
    }
}
