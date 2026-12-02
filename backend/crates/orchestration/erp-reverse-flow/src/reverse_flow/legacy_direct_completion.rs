//! 存量直退仅在原采购已实际减量且财务已结清差额时确认历史结案。

use std::collections::{HashMap, HashSet};

use erp_core::ids::{PurchaseOrderRevisionId, PurchaseReturnOrderId};
use erp_core::money::Quantity;
use erp_finance::repository::{PayableExt, prelude::PayableAccountRepositoryExt};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::PurchaseOrderRevisionLineRepositoryExt;
use erp_returns::entity::returns::{PurchaseReturnOrder, PurchaseReturnStatus};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use crate::{Error, Result};

pub(super) async fn guard_legacy_direct_completion(
    db: &Database,
    order: &PurchaseReturnOrder,
    expected_version: u64,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    if !order.matches_version(expected_version) {
        return Err(crate::errors::messages::reverse_flow::purchase_return_revision_changed());
    }
    if order.stable.status() != PurchaseReturnStatus::Returned || order.direct_return.is_none() {
        return Err(unverified());
    }
    let mut purchase = db
        .purchase_orders()
        .find_by_id(order.purchase_order_id.as_ref(), executor)
        .await?
        .ok_or_else(unverified)?;
    let current_revision_id = purchase.stable.current_revision_id.as_deref().ok_or_else(unverified)?;
    let current = db
        .purchase_order_revisions()
        .find_by_id(current_revision_id, executor)
        .await?
        .ok_or_else(unverified)?;
    let account = db
        .payable_accounts()
        .find_by_purchase_order(&order.purchase_order_id, executor)
        .await?
        .ok_or_else(unverified)?;
    if !u64::try_from(current.effective_at.unix_secs()).is_ok_and(|at| at >= order.base.created_at)
        || current.purchase_order_id != order.purchase_order_id
        || account.supplier_id != purchase.supplier_id
        || account.gross_total > current.gross_amount
        || account.settled_total > account.gross_total
        || account.invoiced_total > account.invoiceable_total
    {
        return Err(unverified());
    }

    let return_ids: Vec<_> = db
        .purchase_return_orders()
        .find_by_purchase_order(&order.purchase_order_id, executor)
        .await?
        .into_iter()
        .filter(|legacy| {
            legacy.debit_posted_at.is_none()
                && matches!(
                    legacy.stable.status(),
                    PurchaseReturnStatus::Returned | PurchaseReturnStatus::Completed
                )
        })
        .map(|legacy| PurchaseReturnOrderId::new(legacy.base.id))
        .collect();
    let lines = db.purchase_return_lines().find_lines_by_orders(&return_ids, executor).await?;
    let documented_returns: HashSet<_> = lines.iter().map(|line| &line.purchase_return_order_id).collect();
    if lines.is_empty() || return_ids.iter().any(|id| !documented_returns.contains(id)) {
        return Err(unverified());
    }

    let source_ids: Vec<_> =
        lines.iter().map(|line| line.purchase_order_revision_line_id.to_string()).collect();
    let sources: HashMap<_, _> = db
        .purchase_order_revision_lines()
        .list_active_by_ids(&source_ids, executor)
        .await?
        .into_iter()
        .map(|line| (line.base.id.clone(), line))
        .collect();
    let mut source_revisions = sources.values().map(|line| &line.purchase_order_revision_id);
    let base_revision_id = source_revisions.next().ok_or_else(unverified)?;
    if base_revision_id.as_ref() == current_revision_id || source_revisions.any(|id| id != base_revision_id) {
        return Err(unverified());
    }

    let original_revision = db
        .purchase_order_revisions()
        .find_by_id(base_revision_id.as_ref(), executor)
        .await?
        .ok_or_else(unverified)?;
    if original_revision.purchase_order_id != order.purchase_order_id
        || original_revision.revision.revision_no >= current.revision.revision_no
    {
        return Err(unverified());
    }

    let mut returned = HashMap::new();
    for line in lines {
        let source = sources.get(line.purchase_order_revision_line_id.as_ref()).ok_or_else(unverified)?;
        let sales_line_id = source.sales_order_line_id.as_ref().ok_or_else(unverified)?;
        add_quantity(&mut returned, sales_line_id.as_ref(), line.return_quantity)?;
    }
    let revision_ids = [base_revision_id.clone(), PurchaseOrderRevisionId::new(current_revision_id)];
    let revision_lines =
        db.purchase_order_revision_lines().find_lines_by_revision_ids(&revision_ids, executor).await?;
    let mut original = HashMap::new();
    let mut revised = HashMap::new();
    for line in revision_lines {
        if let (Some(sales_line_id), Some(quantity)) = (line.sales_order_line_id, line.quantity) {
            let totals = if line.purchase_order_revision_id == *base_revision_id {
                &mut original
            } else {
                &mut revised
            };
            add_quantity(totals, sales_line_id.as_ref(), quantity)?;
        }
    }
    let all_covered = returned.iter().all(|(id, returned)| {
        original.get(id).is_some_and(|original| {
            let revised = revised.get(id).map(|quantity| quantity.to_decimal()).unwrap_or_default();
            original.to_decimal() - revised >= returned.to_decimal()
        })
    });
    if !all_covered {
        return Err(unverified());
    }
    purchase.stable.touch(actor_id);
    db.purchase_orders().update(&mut purchase, executor).await?;
    Ok(())
}

fn add_quantity(totals: &mut HashMap<String, Quantity>, id: &str, quantity: Quantity) -> Result<()> {
    let next =
        totals.get(id).map_or(quantity.to_decimal(), |current| current.to_decimal() + quantity.to_decimal());
    totals.insert(id.to_owned(), Quantity::try_from(next)?);
    Ok(())
}

fn unverified() -> Error {
    crate::errors::messages::reverse_flow::procurement_blocked()
}
