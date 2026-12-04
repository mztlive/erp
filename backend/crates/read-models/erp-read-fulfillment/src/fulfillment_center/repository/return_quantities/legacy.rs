use std::collections::{HashMap, HashSet};

use erp_core::ids::{SalesOrderId, SalesOrderLineId, SalesOrderRevisionId, SalesReturnCaseId};
use erp_core::money::Quantity;
use erp_returns::entity::returns::{
    CaseType, DirectReturnEvidence, PurchaseReturnOrder, PurchaseReturnStatus, ResolutionMode, ReturnMode,
    ReturnRoute, SalesReturnCase, SalesReturnCaseStatus, SalesReturnLine,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::PurchaseReturnOrderRepositoryExt;
use erp_sales::entity::sales_order::RevisionSource;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use super::{add_quantity, confirmed_return_quantity};
use crate::Result;

type LineKey = (SalesOrderRevisionId, SalesOrderLineId);

/// 旧采购直退入口冻结了来源销售版本及逐行数量。仅按绑定到该版本的实际减量抵扣。
pub(super) async fn quantities_in_sales_revision(
    db: &Database,
    sales_order_id: &SalesOrderId,
    cases: &HashMap<SalesReturnCaseId, SalesReturnCase>,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<HashMap<SalesOrderLineId, Quantity>> {
    let legacy_ids: Vec<_> = cases
        .iter()
        .filter(|(_, case)| legacy_direct_return_key(case).is_some())
        .map(|(id, _)| id.clone())
        .collect();
    let purchases = db.purchase_return_orders().find_by_sales_return_cases(&legacy_ids, executor).await?;
    let claims = legacy_revision_claims(cases, lines, &purchases)?;
    if claims.is_empty() {
        return Ok(HashMap::new());
    }

    let revisions: HashSet<_> = claims.keys().map(|(revision, _)| revision.to_string()).collect();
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

    credit_revision_deltas(claims, &predecessor_by_revision, &snapshots)
}

// 旧入口用同一命令标识生成销售与采购退货单号，并直接写两张单据；售后待办确认仅生成采购退货单号。
fn legacy_direct_return_key(case: &SalesReturnCase) -> Option<&str> {
    if case.stable.status() != SalesReturnCaseStatus::Completed
        || case.approval_subject_version != 0
        || case.credit_posted_at.is_some()
        || case.return_route != ReturnRoute::DirectToSupplier
        || case.resolution_mode != ResolutionMode::ReturnRefund
        || case.case_type != CaseType::Return
        || case.acceptance_id.is_some()
    {
        return None;
    }

    case.return_no
        .strip_prefix("SR-")
        .filter(|key| key.len() == 36 && key.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-'))
}

fn paired_evidence<'a>(
    case: &SalesReturnCase,
    purchase: &'a PurchaseReturnOrder,
) -> Option<&'a DirectReturnEvidence> {
    let key = legacy_direct_return_key(case)?;
    let evidence = purchase.direct_return.as_ref()?;
    (purchase.stable.status() == PurchaseReturnStatus::Completed
        && purchase.return_mode == ReturnMode::DirectToSupplier
        && purchase.approval_subject_version == 0
        && purchase.debit_posted_at.is_none()
        && purchase.stable.created_by == case.stable.created_by
        && purchase.purchase_return_no.strip_prefix("PR-") == Some(key)
        && evidence.request.idempotency_key == key
        && evidence.request.reason.trim() == case.reason)
        .then_some(evidence)
}

fn legacy_revision_claims(
    cases: &HashMap<SalesReturnCaseId, SalesReturnCase>,
    lines: &[SalesReturnLine],
    purchases: &[PurchaseReturnOrder],
) -> Result<HashMap<LineKey, Quantity>> {
    let evidence: HashMap<_, _> = purchases
        .iter()
        .filter_map(|purchase| {
            let id = purchase.sales_return_case_id.as_ref()?;
            Some((id, paired_evidence(cases.get(id)?, purchase)?))
        })
        .collect();
    let mut quantities = HashMap::new();
    for line in lines {
        if let Some(case) = cases.get(&line.sales_return_case_id)
            && evidence.contains_key(&line.sales_return_case_id)
            && let Some(quantity) = confirmed_return_quantity(case, line)
        {
            add_quantity(
                &mut quantities,
                (&line.sales_return_case_id, line.sales_order_line_id.clone()),
                quantity,
            )?;
        }
    }

    let mut claims = HashMap::new();
    for (case_id, detail) in evidence {
        let revision_id = SalesOrderRevisionId::new(&detail.sales_revision_id);
        let mut confirmed = HashMap::new();
        for (line_id, quantity) in &detail.returned_lines {
            add_quantity(&mut confirmed, SalesOrderLineId::new(line_id), *quantity)?;
        }
        for (line_id, quantity) in confirmed {
            if quantities.get(&(case_id, line_id.clone())) == Some(&quantity) {
                add_quantity(&mut claims, (revision_id.clone(), line_id), quantity)?;
            }
        }
    }
    Ok(claims)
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

fn credit_revision_deltas(
    claims: HashMap<LineKey, Quantity>,
    predecessors: &HashMap<SalesOrderRevisionId, SalesOrderRevisionId>,
    snapshots: &HashMap<LineKey, Option<Quantity>>,
) -> Result<HashMap<SalesOrderLineId, Quantity>> {
    let mut credited = HashMap::new();
    for ((revision, line), claimed) in claims {
        let Some(previous) = predecessors.get(&revision) else { continue };
        let Some(Some(before)) = snapshots.get(&(previous.clone(), line.clone())) else { continue };
        let after = match snapshots.get(&(revision, line.clone())) {
            Some(Some(quantity)) => quantity.to_decimal(),
            Some(None) => continue,
            None => Decimal::ZERO,
        };
        let decrease = (before.to_decimal() - after).max(Decimal::ZERO);
        if decrease > Decimal::ZERO {
            let quantity = Quantity::try_from(claimed.to_decimal().min(decrease))?;
            add_quantity(&mut credited, line, quantity)?;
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
        let claims = HashMap::from([
            ((changed.clone(), changed_line.clone()), quantity("4")),
            ((changed.clone(), removed_line.clone()), quantity("2")),
            ((changed.clone(), incomplete_line), quantity("4")),
        ]);
        let predecessors = HashMap::from([(changed.clone(), base), (later, changed)]);

        assert_eq!(
            credit_revision_deltas(claims, &predecessors, &snapshots).unwrap(),
            HashMap::from([(changed_line, quantity("2")), (removed_line, quantity("2"))]),
        );
    }
}
