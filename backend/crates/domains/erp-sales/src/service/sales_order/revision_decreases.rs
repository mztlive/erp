//! 按稳定行计算销售改单相对原版本的实际减量。
use std::collections::{HashMap, HashSet};

use erp_core::ids::{SalesOrderId, SalesOrderLineId, SalesOrderRevisionId};
use erp_core::money::Quantity;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use crate::Result;
use crate::entity::sales_order::RevisionSource;
use crate::repository::SalesOrderExt;
use crate::repository::prelude::*;
type LineKey = (SalesOrderRevisionId, SalesOrderLineId);

/// 逐行读取指定销售改单相对前一版本的数量减少值，缺失或无法确认的数量不进入结果。
pub async fn revision_line_decreases(
    db: &Database,
    sales_order_id: &SalesOrderId,
    lines: &[LineKey],
    executor: &mut dyn Executor,
) -> Result<HashMap<LineKey, Quantity>> {
    if lines.is_empty() {
        return Ok(HashMap::new());
    }
    let revisions: HashSet<_> = lines.iter().map(|(revision, _)| revision.to_string()).collect();
    let destinations = db
        .sales_order_revisions()
        .find_revisions_by_ids(&revisions.into_iter().collect::<Vec<_>>(), executor)
        .await?;
    let predecessor_by_revision: HashMap<_, _> = destinations
        .into_iter()
        .filter(|revision| {
            &revision.sales_order_id == sales_order_id
                && revision.revision_source == RevisionSource::SalesChange
        })
        .filter_map(|revision| {
            revision
                .previous_revision_id
                .map(|previous| (SalesOrderRevisionId::new(revision.base.id), previous))
        })
        .collect();
    let revision_ids: HashSet<_> =
        predecessor_by_revision.keys().chain(predecessor_by_revision.values()).cloned().collect();
    let snapshots = load_revision_quantities(db, revision_ids.into_iter().collect(), executor).await?;

    revision_decreases(lines, &predecessor_by_revision, &snapshots)
}

async fn load_revision_quantities(
    db: &Database,
    revision_ids: Vec<SalesOrderRevisionId>,
    executor: &mut dyn Executor,
) -> Result<HashMap<LineKey, Option<Quantity>>> {
    let lines = db.sales_order_revision_lines().list_lines_by_revisions(&revision_ids, executor).await?;
    let line_ids = lines.iter().map(|line| line.base.id.clone().into()).collect::<Vec<_>>();
    let mut details: HashMap<_, _> = db
        .sales_order_goods_service_line_revisions()
        .list_by_revision_line_ids(&line_ids, executor)
        .await?
        .into_iter()
        .map(|line| (line.revision_line_id.to_string(), line.quantity))
        .collect();
    Ok(lines
        .into_iter()
        .map(|line| {
            let quantity = details.remove(&line.base.id);
            ((line.sales_order_revision_id, line.sales_order_line_id), quantity)
        })
        .collect())
}

fn revision_decreases(
    lines: &[LineKey],
    predecessors: &HashMap<SalesOrderRevisionId, SalesOrderRevisionId>,
    snapshots: &HashMap<LineKey, Option<Quantity>>,
) -> Result<HashMap<LineKey, Quantity>> {
    let mut credited = HashMap::new();
    for (revision, line) in lines {
        let Some(previous) = predecessors.get(revision) else { continue };
        let Some(Some(before)) = snapshots.get(&(previous.clone(), line.clone())) else { continue };
        let after = match snapshots.get(&(revision.clone(), line.clone())) {
            Some(Some(quantity)) => quantity.to_decimal(),
            Some(None) => continue,
            None => Decimal::ZERO,
        };
        let decrease = (before.to_decimal() - after).max(Decimal::ZERO);
        if decrease > Decimal::ZERO {
            credited.insert((revision.clone(), line.clone()), Quantity::try_from(decrease)?);
        }
    }
    Ok(credited)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quantity(value: &str) -> Quantity {
        value.parse().unwrap()
    }

    #[test]
    fn credits_only_reduction_in_the_referenced_revision_and_stable_line() {
        let base = SalesOrderRevisionId::new("base");
        let changed = SalesOrderRevisionId::new("changed");
        let later = SalesOrderRevisionId::new("later");
        let changed_line = SalesOrderLineId::new("changed-line");
        let removed_line = SalesOrderLineId::new("removed-line");
        let incomplete_line = SalesOrderLineId::new("incomplete-line");
        let snapshots = HashMap::from([
            ((base.clone(), changed_line.clone()), Some(quantity("5"))),
            ((changed.clone(), changed_line.clone()), Some(quantity("3"))),
            ((later.clone(), changed_line.clone()), Some(quantity("1"))),
            ((base.clone(), removed_line.clone()), Some(quantity("3"))),
            ((base.clone(), incomplete_line.clone()), Some(quantity("4"))),
            ((changed.clone(), incomplete_line.clone()), None),
        ]);
        let lines = [
            (changed.clone(), changed_line.clone()),
            (changed.clone(), removed_line.clone()),
            (changed.clone(), incomplete_line),
        ];
        let predecessors = HashMap::from([(changed.clone(), base), (later, changed.clone())]);

        assert_eq!(
            revision_decreases(&lines, &predecessors, &snapshots).unwrap(),
            HashMap::from([
                ((changed.clone(), changed_line), quantity("2")),
                ((changed, removed_line), quantity("3"))
            ]),
        );
    }
}
