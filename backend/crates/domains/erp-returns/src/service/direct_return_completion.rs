//! 销售退货金额估值与存量未过账售后单的客户结算覆盖查询。
use std::collections::{HashMap, HashSet};

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::money::{Amount, Quantity, UnitPrice};
use mongodb::Database;
use mongodb::bson::doc;
use mongodb::options::FindOptions;
use persistence_core::{Executor, mongo_ops};
use rust_decimal::Decimal;
use serde::Deserialize;

use crate::Result;
use crate::entity::returns::{ReturnRoute, SalesReturnCase, SalesReturnLine};
use crate::repository::ReturnsExt;
use crate::repository::prelude::*;

const SALES_ORDERS_COLLECTION: &str = "sales_orders";
const SALES_CHANGE_ORDERS_COLLECTION: &str = "sales_change_orders";
const SALES_ORDER_REVISION_LINES_COLLECTION: &str = "sales_order_revision_lines";
const SALES_ORDER_GOODS_SERVICE_LINE_REVISIONS_COLLECTION: &str = "sales_order_goods_service_line_revisions";

/// 销售退货/减量处理单的客户侧结算覆盖度评估结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomerSettlementCoverage {
    /// 创建处理单之后是否存在已生效销售变更单。
    pub has_effective_change: bool,
    /// 本次退货明细按变更前（或当前）销售单价折算的应减/应退含税金额。
    pub expected_return_gross: Amount,
    /// 生效销售变更单在退货涉及销售行上累计减少的含税金额。
    pub reduced_gross: Amount,
    /// 已过账且关联本销售退货单的客户退款累计金额。
    pub posted_refund_total: Amount,
    /// 生效销售变更单是否逐行足额扣减了退货数量。
    pub qty_reduction_covered: bool,
    /// 生效销售变更单在退货涉及销售行上的含税减额是否足额覆盖应退含税金额。
    pub gross_reduction_covered: bool,
    /// 已过账关联客户退款是否足额覆盖应退含税金额。
    pub refund_covered: bool,
}

impl CustomerSettlementCoverage {
    /// 客户侧结算是否已真实覆盖本次退货/减量处理单（拒绝对无关销售变更或象征性小额退款放行）。
    pub fn is_covered(&self) -> bool {
        self.qty_reduction_covered || self.gross_reduction_covered || self.refund_covered
    }
}

/// 销售退货处理单按原销售参考版本折算的整单与逐行含税金额估值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesReturnGrossValuation {
    /// 本次退货明细折算的预计含税总额。
    pub expected_return_gross: Amount,
    /// 按退货明细 ID 映射 `(参考含税单价, 本行退货含税金额)`。
    pub line_valuations: HashMap<String, (Option<UnitPrice>, Amount)>,
}

#[derive(Deserialize)]
struct SalesOrderRevisionPointer {
    current_revision_id: Option<String>,
}

#[derive(Deserialize)]
struct EffectiveSalesChangeRow {
    id: String,
    base_revision_id: String,
    effective_revision_id: Option<String>,
    updated_at: u64,
}

#[derive(Deserialize)]
struct SalesRevisionLineSnapshot {
    id: String,
    sales_order_revision_id: String,
    sales_order_line_id: String,
    gross_amount: Amount,
}

#[derive(Deserialize)]
struct SalesGoodsLineSnapshot {
    revision_line_id: String,
    quantity: Quantity,
    unit_price_gross: UnitPrice,
}

#[derive(Debug, Clone, Copy, Default)]
struct LineRevisionAmounts {
    quantity: Decimal,
    gross_amount: Decimal,
    unit_price_gross: Option<Decimal>,
}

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

async fn load_effective_sales_changes_since_case(
    db: &Database,
    case: &SalesReturnCase,
    executor: &mut dyn Executor,
) -> Result<Vec<EffectiveSalesChangeRow>> {
    let mut effective_changes: Vec<EffectiveSalesChangeRow> = mongo_ops::find_many(
        &db.collection::<EffectiveSalesChangeRow>(SALES_CHANGE_ORDERS_COLLECTION),
        doc! {
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            "sales_order_id": case.sales_order_id.as_ref(),
            "status": "EFFECTIVE",
        },
        FindOptions::default(),
        executor,
    )
    .await?
    .into_iter()
    .filter(|change| change.updated_at >= case.base.created_at && change.effective_revision_id.is_some())
    .collect();
    effective_changes.sort_by(|a, b| (a.updated_at, &a.id).cmp(&(b.updated_at, &b.id)));
    Ok(effective_changes)
}

async fn load_reference_revision_id(
    db: &Database,
    case: &SalesReturnCase,
    effective_changes: &[EffectiveSalesChangeRow],
    executor: &mut dyn Executor,
) -> Result<Option<String>> {
    if let Some(first) = effective_changes.first() {
        return Ok(Some(first.base_revision_id.clone()));
    }
    Ok(mongo_ops::find_one(
        &db.collection::<SalesOrderRevisionPointer>(SALES_ORDERS_COLLECTION),
        doc! {
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            "id": case.sales_order_id.as_ref(),
        },
        executor,
    )
    .await?
    .and_then(|row| row.current_revision_id))
}

fn line_effective_return_qty(case: &SalesReturnCase, line: &SalesReturnLine) -> Decimal {
    if case.return_route == ReturnRoute::CompanyWarehouse {
        line.received_quantity.unwrap_or(line.requested_quantity).to_decimal()
    } else {
        line.requested_quantity.to_decimal()
    }
}

fn compute_case_gross_valuation(
    case: &SalesReturnCase,
    case_lines: &[SalesReturnLine],
    reference_revision_id: Option<&str>,
    snapshots: &HashMap<(String, String), LineRevisionAmounts>,
) -> SalesReturnGrossValuation {
    let mut expected_return_gross = Decimal::ZERO;
    let mut line_valuations = HashMap::with_capacity(case_lines.len());
    if let Some(ref_rev) = reference_revision_id {
        for line in case_lines {
            let ret_qty = line_effective_return_qty(case, line);
            if ret_qty <= Decimal::ZERO {
                continue;
            }
            if let Some(snap) = snapshots.get(&(ref_rev.to_string(), line.sales_order_line_id.to_string())) {
                let unit_gross_dec = if let Some(price) = snap.unit_price_gross {
                    Some(price)
                } else if snap.quantity > Decimal::ZERO {
                    Some(snap.gross_amount / snap.quantity)
                } else {
                    None
                };
                let line_gross_dec = match unit_gross_dec {
                    Some(price) => erp_core::money::round_to_cent(price * ret_qty),
                    None => snap.gross_amount,
                };
                let unit_price = unit_gross_dec.and_then(|price| UnitPrice::try_from(price.round_dp(4)).ok());
                let line_gross = decimal_to_amount_clamped(line_gross_dec);
                expected_return_gross += line_gross_dec;
                line_valuations.insert(line.base.id.clone(), (unit_price, line_gross));
            }
        }
    }
    SalesReturnGrossValuation {
        expected_return_gross: decimal_to_amount_clamped(expected_return_gross),
        line_valuations,
    }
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
    let returned_qty_by_line = effective_returned_quantities(case, case_lines);

    let effective_changes = load_effective_sales_changes_since_case(db, case, executor).await?;
    let has_effective_change = !effective_changes.is_empty();
    let mut revision_ids: HashSet<String> = HashSet::new();
    let reference_revision_id = load_reference_revision_id(db, case, &effective_changes, executor).await?;
    if let Some(ref_rev) = reference_revision_id.as_ref() {
        revision_ids.insert(ref_rev.clone());
    }
    for change in &effective_changes {
        revision_ids.insert(change.base_revision_id.clone());
        if let Some(eff) = change.effective_revision_id.as_ref() {
            revision_ids.insert(eff.clone());
        }
    }

    let snapshots = load_revision_line_snapshots(db, &revision_ids, executor).await?;
    let valuation =
        compute_case_gross_valuation(case, case_lines, reference_revision_id.as_deref(), &snapshots);

    let mut reduced_qty_by_line: HashMap<String, Decimal> = HashMap::new();
    let mut reduced_gross = Decimal::ZERO;
    for change in &effective_changes {
        let Some(eff_rev) = change.effective_revision_id.as_deref() else {
            continue;
        };
        for so_line_id in returned_qty_by_line.keys() {
            let base = snapshots
                .get(&(change.base_revision_id.clone(), so_line_id.clone()))
                .copied()
                .unwrap_or_default();
            let eff = snapshots.get(&(eff_rev.to_string(), so_line_id.clone())).copied().unwrap_or_default();
            let dq = (base.quantity - eff.quantity).max(Decimal::ZERO);
            let dg = (base.gross_amount - eff.gross_amount).max(Decimal::ZERO);
            if dq > Decimal::ZERO {
                *reduced_qty_by_line.entry(so_line_id.clone()).or_insert(Decimal::ZERO) += dq;
            }
            reduced_gross += dg;
        }
    }

    let posted_refund_total =
        db.customer_refunds().posted_refund_total_for_sales_return_case(&case.base.id, executor).await?;

    Ok(assess_customer_settlement_coverage(
        &returned_qty_by_line,
        valuation.expected_return_gross.to_decimal(),
        has_effective_change,
        &reduced_qty_by_line,
        reduced_gross,
        posted_refund_total,
    ))
}

fn effective_returned_quantities(
    case: &SalesReturnCase,
    case_lines: &[SalesReturnLine],
) -> HashMap<String, Decimal> {
    let mut returned: HashMap<String, Decimal> = HashMap::new();
    for line in case_lines {
        let qty = if case.return_route == ReturnRoute::CompanyWarehouse {
            line.received_quantity.unwrap_or(line.requested_quantity)
        } else {
            line.requested_quantity
        };
        *returned.entry(line.sales_order_line_id.to_string()).or_insert(Decimal::ZERO) += qty.to_decimal();
    }
    returned
}

async fn load_revision_line_snapshots(
    db: &Database,
    revision_ids: &HashSet<String>,
    executor: &mut dyn Executor,
) -> Result<HashMap<(String, String), LineRevisionAmounts>> {
    if revision_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rev_id_list: Vec<String> = revision_ids.iter().cloned().collect();
    let rev_lines: Vec<SalesRevisionLineSnapshot> = mongo_ops::find_many(
        &db.collection::<SalesRevisionLineSnapshot>(SALES_ORDER_REVISION_LINES_COLLECTION),
        doc! { "sales_order_revision_id": { "$in": &rev_id_list } },
        FindOptions::default(),
        executor,
    )
    .await?;
    let rev_line_ids: Vec<String> = rev_lines.iter().map(|line| line.id.clone()).collect();
    let goods_by_rev_line: HashMap<String, (Decimal, Decimal)> = if rev_line_ids.is_empty() {
        HashMap::new()
    } else {
        mongo_ops::find_many(
            &db.collection::<SalesGoodsLineSnapshot>(SALES_ORDER_GOODS_SERVICE_LINE_REVISIONS_COLLECTION),
            doc! { "revision_line_id": { "$in": &rev_line_ids } },
            FindOptions::default(),
            executor,
        )
        .await?
        .into_iter()
        .map(|g| (g.revision_line_id, (g.quantity.to_decimal(), g.unit_price_gross.to_decimal())))
        .collect()
    };

    let mut map = HashMap::with_capacity(rev_lines.len());
    for line in rev_lines {
        let (quantity, unit_price_gross) = match goods_by_rev_line.get(&line.id) {
            Some((q, p)) => (*q, Some(*p)),
            None => (Decimal::ZERO, None),
        };
        map.insert(
            (line.sales_order_revision_id, line.sales_order_line_id),
            LineRevisionAmounts { quantity, gross_amount: line.gross_amount.to_decimal(), unit_price_gross },
        );
    }
    Ok(map)
}

fn decimal_to_amount_clamped(value: Decimal) -> Amount {
    let rounded = erp_core::money::round_to_cent(value.max(Decimal::ZERO));
    Amount::try_from(rounded).unwrap_or_else(|_| Amount::zero())
}

fn assess_customer_settlement_coverage(
    returned_qty_by_line: &HashMap<String, Decimal>,
    expected_return_gross_dec: Decimal,
    has_effective_change: bool,
    reduced_qty_by_line: &HashMap<String, Decimal>,
    reduced_gross_dec: Decimal,
    posted_refund_total: Amount,
) -> CustomerSettlementCoverage {
    let expected_return_gross = decimal_to_amount_clamped(expected_return_gross_dec);
    let reduced_gross = decimal_to_amount_clamped(reduced_gross_dec);

    let has_positive_returned_qty = returned_qty_by_line.values().any(|qty| *qty > Decimal::ZERO);
    let qty_reduction_covered = has_effective_change
        && has_positive_returned_qty
        && returned_qty_by_line.iter().all(|(so_line_id, ret_qty)| {
            *ret_qty <= Decimal::ZERO
                || reduced_qty_by_line.get(so_line_id).copied().unwrap_or(Decimal::ZERO) >= *ret_qty
        });

    let gross_reduction_covered = has_effective_change
        && expected_return_gross > Amount::zero()
        && reduced_gross >= expected_return_gross;

    let refund_covered = if expected_return_gross > Amount::zero() {
        posted_refund_total >= expected_return_gross
    } else {
        posted_refund_total > Amount::zero()
    };

    CustomerSettlementCoverage {
        has_effective_change,
        expected_return_gross,
        reduced_gross,
        posted_refund_total,
        qty_reduction_covered,
        gross_reduction_covered,
        refund_covered,
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[test]
    fn settlement_coverage_rejects_unrelated_so_change_and_token_refund_and_accepts_full_coverage() {
        let returned = HashMap::from([("sol-1".to_string(), Decimal::from(1))]);
        let expected_gross = Decimal::from(1288);

        // 1) 无关销售变更（如改其他行或改备注，涉案销售行减量=0、减额=0）不得覆盖。
        let unrelated = assess_customer_settlement_coverage(
            &returned,
            expected_gross,
            true,
            &HashMap::new(),
            Decimal::ZERO,
            Amount::zero(),
        );
        assert!(!unrelated.is_covered());

        // 2) 象征性 ¥0.01 退款不得覆盖 ¥1288 退货。
        let token_refund = assess_customer_settlement_coverage(
            &returned,
            expected_gross,
            false,
            &HashMap::new(),
            Decimal::ZERO,
            Amount::from_str("0.01").unwrap(),
        );
        assert!(!token_refund.is_covered());

        // 3) 仅部分减量/减额（退 2 盒仅减 1 盒）不得覆盖。
        let returned_two = HashMap::from([("sol-1".to_string(), Decimal::from(2))]);
        let partial = assess_customer_settlement_coverage(
            &returned_two,
            Decimal::from(2576),
            true,
            &HashMap::from([("sol-1".to_string(), Decimal::from(1))]),
            Decimal::from(1288),
            Amount::zero(),
        );
        assert!(!partial.is_covered());

        // 4) 涉案销售行足额减量（2 -> 1，减少 1 盒）覆盖。
        let qty_covered = assess_customer_settlement_coverage(
            &returned,
            expected_gross,
            true,
            &HashMap::from([("sol-1".to_string(), Decimal::from(1))]),
            Decimal::from(1288),
            Amount::zero(),
        );
        assert!(qty_covered.qty_reduction_covered);
        assert!(qty_covered.is_covered());

        // 5) 已过账关联客户退款足额覆盖应退含税金额（¥1288）覆盖。
        let refund_covered = assess_customer_settlement_coverage(
            &returned,
            expected_gross,
            false,
            &HashMap::new(),
            Decimal::ZERO,
            Amount::from_str("1288.00").unwrap(),
        );
        assert!(refund_covered.refund_covered);
        assert!(refund_covered.is_covered());
    }

    #[test]
    fn half_cent_return_valuation_uses_bankers_rounding_to_match_sales_order_totals() {
        use erp_core::common::time::Instant;
        use erp_core::ids::{SalesOrderId, SalesOrderLineId, SalesReturnCaseId, SalesReturnLineId};

        use crate::entity::returns::{CaseType, ResolutionMode, SalesReturnCaseData, SalesReturnLineData};

        let case = SalesReturnCase::new(
            SalesReturnCaseId::new("src-1"),
            SalesReturnCaseData {
                return_no: "SR-1".to_string(),
                sales_order_id: SalesOrderId::new("so-1"),
                acceptance_id: None,
                case_type: CaseType::Return,
                resolution_mode: ResolutionMode::ReturnRefund,
                reason: "退货".to_string(),
                discovered_at: Instant::from_unix_secs(1_800_000_000),
                return_route: ReturnRoute::NoPhysicalReturn,
                evidence_attachment_ids: Vec::new(),
            },
            "user-1",
        )
        .unwrap();
        let line = SalesReturnLine::new(
            SalesReturnLineId::new("srl-1"),
            SalesReturnLineData {
                sales_return_case_id: SalesReturnCaseId::new("src-1"),
                sales_order_line_id: SalesOrderLineId::new("sol-1"),
                source_fulfillment_fact_type: None,
                source_fulfillment_line_id: None,
                source_delivery_id: None,
                requested_quantity: Quantity::from_str("1").unwrap(),
                received_quantity: None,
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: Quantity::from_str("0").unwrap(),
            },
        )
        .unwrap();
        let snapshots = HashMap::from([(
            ("sor-1".to_string(), "sol-1".to_string()),
            LineRevisionAmounts {
                quantity: Decimal::from(1),
                gross_amount: Decimal::from_str("10.00").unwrap(),
                unit_price_gross: Some(Decimal::from_str("10.0050").unwrap()),
            },
        )]);

        let valuation = compute_case_gross_valuation(&case, &[line], Some("sor-1"), &snapshots);
        assert_eq!(valuation.expected_return_gross, Amount::from_str("10.00").unwrap());

        let coverage = assess_customer_settlement_coverage(
            &HashMap::from([("sol-1".to_string(), Decimal::from(1))]),
            valuation.expected_return_gross.to_decimal(),
            false,
            &HashMap::new(),
            Decimal::ZERO,
            Amount::from_str("10.00").unwrap(),
        );
        assert!(coverage.refund_covered);
    }
}
