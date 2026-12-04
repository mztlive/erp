//! 销售退货金额估值与存量未过账售后单的客户结算覆盖查询（跨销售域与退货域只读组合）。

use std::collections::{HashMap, HashSet};

use erp_core::ids::{SalesOrderRevisionId, SalesOrderRevisionLineId};
use erp_returns::entity::returns::{SalesReturnCase, SalesReturnLine};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::service::direct_return_completion::{
    CustomerSettlementCoverage, LineRevisionAmounts, SalesChangeRevisionPair, SalesReturnGrossValuation,
    compute_case_gross_valuation, compute_customer_settlement_coverage,
};
use erp_sales::repository::prelude::*;
use erp_sales::repository::{SalesOrderExt, SalesReviewExt};
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use crate::Result;

/// 计算销售退货处理单在参考销售版本上的逐行单价与退货含税金额（供详情视图与结算覆盖共享）。
pub async fn evaluate_sales_return_gross_valuation(
    db: &Database,
    case: &SalesReturnCase,
    case_lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<SalesReturnGrossValuation> {
    let effective_changes = load_effective_sales_changes_since_case(db, case, executor).await?;
    let reference_revision_id = load_reference_revision_id(db, case, &effective_changes, executor).await?;
    let mut revision_ids: HashSet<String> = HashSet::new();
    if let Some(ref_rev) = reference_revision_id.as_ref() {
        revision_ids.insert(ref_rev.clone());
    }
    let snapshots = load_revision_line_snapshots(db, &revision_ids, executor).await?;
    Ok(compute_case_gross_valuation(case, case_lines, reference_revision_id.as_deref(), &snapshots))
}

/// 评估销售退货/减量处理单在客户侧是否已有足额结算依据：
/// - 销售变更单在退货涉及销售明细上实际足额减量（或足额减额），或
/// - 已过账的关联客户退款累计金额足额覆盖本次退货应退含税金额。
pub async fn evaluate_customer_settlement_coverage(
    db: &Database,
    case: &SalesReturnCase,
    case_lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<CustomerSettlementCoverage> {
    let effective_changes = load_effective_sales_changes_since_case(db, case, executor).await?;
    let reference_revision_id = load_reference_revision_id(db, case, &effective_changes, executor).await?;

    let mut revision_ids: HashSet<String> = HashSet::new();
    if let Some(ref_rev) = reference_revision_id.as_ref() {
        revision_ids.insert(ref_rev.clone());
    }
    for change in &effective_changes {
        revision_ids.insert(change.base_revision_id.clone());
        revision_ids.insert(change.effective_revision_id.clone());
    }

    let snapshots = load_revision_line_snapshots(db, &revision_ids, executor).await?;
    let posted_refund_total =
        db.customer_refunds().posted_refund_total_for_sales_return_case(&case.base.id, executor).await?;

    Ok(compute_customer_settlement_coverage(
        case,
        case_lines,
        reference_revision_id.as_deref(),
        &effective_changes,
        &snapshots,
        posted_refund_total,
    ))
}

async fn load_effective_sales_changes_since_case(
    db: &Database,
    case: &SalesReturnCase,
    executor: &mut dyn Executor,
) -> Result<Vec<SalesChangeRevisionPair>> {
    let changes = db
        .sales_change_orders()
        .list_effective_updated_since(&case.sales_order_id, case.base.created_at, executor)
        .await?;
    Ok(changes
        .into_iter()
        .filter_map(|change| {
            change.effective_revision_id.map(|effective_revision_id| SalesChangeRevisionPair {
                base_revision_id: change.base_revision_id.to_string(),
                effective_revision_id: effective_revision_id.to_string(),
            })
        })
        .collect())
}

async fn load_reference_revision_id(
    db: &Database,
    case: &SalesReturnCase,
    effective_changes: &[SalesChangeRevisionPair],
    executor: &mut dyn Executor,
) -> Result<Option<String>> {
    if let Some(first) = effective_changes.first() {
        return Ok(Some(first.base_revision_id.clone()));
    }
    Ok(db
        .sales_orders()
        .find_by_id(case.sales_order_id.as_ref(), executor)
        .await?
        .and_then(|order| order.stable.current_revision_id))
}

async fn load_revision_line_snapshots(
    db: &Database,
    revision_ids: &HashSet<String>,
    executor: &mut dyn Executor,
) -> Result<HashMap<(String, String), LineRevisionAmounts>> {
    if revision_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rev_id_list: Vec<SalesOrderRevisionId> =
        revision_ids.iter().cloned().map(SalesOrderRevisionId::new).collect();
    let rev_lines = db.sales_order_revision_lines().list_lines_by_revisions(&rev_id_list, executor).await?;
    let rev_line_ids: Vec<SalesOrderRevisionLineId> =
        rev_lines.iter().map(|line| SalesOrderRevisionLineId::new(line.base.id.clone())).collect();
    let goods_by_rev_line: HashMap<String, (Decimal, Decimal)> = if rev_line_ids.is_empty() {
        HashMap::new()
    } else {
        db.sales_order_goods_service_line_revisions()
            .list_by_revision_line_ids(&rev_line_ids, executor)
            .await?
            .into_iter()
            .map(|g| {
                (g.revision_line_id.to_string(), (g.quantity.to_decimal(), g.unit_price_gross.to_decimal()))
            })
            .collect()
    };

    let mut map = HashMap::with_capacity(rev_lines.len());
    for line in rev_lines {
        let (quantity, unit_price_gross) = match goods_by_rev_line.get(&line.base.id) {
            Some((q, p)) => (*q, Some(*p)),
            None => (Decimal::ZERO, None),
        };
        map.insert(
            (line.sales_order_revision_id.to_string(), line.sales_order_line_id.to_string()),
            LineRevisionAmounts { quantity, gross_amount: line.gross_amount.to_decimal(), unit_price_gross },
        );
    }
    Ok(map)
}
