//! 已审批销售退货的数量与旧直退改单的行级凭据。

use std::collections::HashMap;
use std::hash::Hash;

use erp_core::ids::{SalesOrderId, SalesOrderLineId, SalesOrderRevisionId, SalesReturnCaseId};
use erp_core::money::Quantity;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use crate::Result;
use crate::entity::returns::{
    CaseType, DirectReturnEvidence, PurchaseReturnOrder, PurchaseReturnStatus, ResolutionMode, ReturnMode,
    ReturnRoute, SalesReturnCase, SalesReturnCaseStatus, SalesReturnLine,
};
use crate::error::messages::sales_return::{net_fulfillment_quantity_overflow, return_quantity_overflow};
use crate::repository::ReturnsExt;
use crate::repository::prelude::*;

#[derive(Default)]
pub struct SalesReturnQuantities {
    pub released_before_acceptance: HashMap<String, Quantity>,
    pub reserved_after_acceptance: HashMap<String, Quantity>,
    pub confirmed_by_sales_line: HashMap<SalesOrderLineId, Quantity>,
}

impl SalesReturnQuantities {
    fn record(&mut self, case: &SalesReturnCase, line: &SalesReturnLine) -> Result<()> {
        let confirmed = confirmed_return_quantity(case, line);
        if let Some(quantity) = confirmed {
            add_quantity(&mut self.confirmed_by_sales_line, line.sales_order_line_id.clone(), quantity)?;
        }
        let Some(fact_id) =
            line.source_fulfillment_line_id.as_deref().map(str::trim).filter(|id| !id.is_empty())
        else {
            return Ok(());
        };
        let quantities = if case.case_type == CaseType::Return {
            &mut self.reserved_after_acceptance
        } else {
            &mut self.released_before_acceptance
        };
        add_quantity(quantities, fact_id.to_owned(), confirmed.unwrap_or(line.requested_quantity))
    }
}

/// 读取已审批退货数量及可同原销售改单核对的旧直退凭据。
pub async fn load_for_sales_order(
    db: &Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<(SalesReturnQuantities, RevisionLineQuantities)> {
    let cases: HashMap<SalesReturnCaseId, SalesReturnCase> = db
        .sales_return_cases()
        .find_active_by_sales_order(sales_order_id, executor)
        .await?
        .into_iter()
        .filter(is_approved)
        .map(|case| (SalesReturnCaseId::new(case.base.id.clone()), case))
        .collect();
    let case_ids = cases.keys().cloned().collect::<Vec<_>>();
    let lines = db.sales_return_lines().find_lines_by_cases(&case_ids, executor).await?;

    let mut quantities = SalesReturnQuantities::default();
    for line in &lines {
        if let Some(case) = cases.get(&line.sales_return_case_id) {
            quantities.record(case, line)?;
        }
    }
    let claims = legacy_revision_claims_for_cases(db, &cases, &lines, executor).await?;
    Ok((quantities, claims))
}

/// 每个历史销售版本中，按稳定行汇总的关联数量。
pub type RevisionLineQuantities = HashMap<(SalesOrderRevisionId, SalesOrderLineId), Quantity>;

impl SalesReturnQuantities {
    /// 历史直退只扣除已经计入销售改单的数量，按原绑定版本和稳定行匹配。
    pub fn deduct_revision_decreases(
        &mut self,
        claims: RevisionLineQuantities,
        decreases: &RevisionLineQuantities,
    ) -> Result<()> {
        let mut credited = HashMap::new();
        for (key, claimed) in claims {
            if let Some(decreased) = decreases.get(&key) {
                add_quantity(&mut credited, key.1, claimed.min(*decreased))?;
            }
        }
        for (line_id, already_reduced) in credited {
            if let Some(quantity) = self.confirmed_by_sales_line.get_mut(&line_id) {
                *quantity = subtract_quantity(*quantity, already_reduced.to_decimal())?;
            }
        }
        Ok(())
    }
}

fn is_approved(case: &SalesReturnCase) -> bool {
    !matches!(
        case.stable.status(),
        SalesReturnCaseStatus::Draft
            | SalesReturnCaseStatus::InApproval
            | SalesReturnCaseStatus::Rejected
            | SalesReturnCaseStatus::Voided
    )
}

fn confirmed_return_quantity(case: &SalesReturnCase, line: &SalesReturnLine) -> Option<Quantity> {
    if case.resolution_mode != ResolutionMode::ReturnRefund
        || (case.credit_posted_at.is_none() && case.stable.status() != SalesReturnCaseStatus::Completed)
    {
        return None;
    }

    Some(match case.return_route {
        ReturnRoute::NoPhysicalReturn => line.requested_quantity,
        ReturnRoute::CompanyWarehouse | ReturnRoute::DirectToSupplier => {
            line.received_quantity.unwrap_or(line.requested_quantity)
        },
    })
}

fn add_quantity<K: Eq + Hash>(totals: &mut HashMap<K, Quantity>, key: K, quantity: Quantity) -> Result<()> {
    let entry = totals.entry(key).or_insert(Quantity::try_from(Decimal::ZERO)?);
    *entry = Quantity::try_from(sum_quantities(entry.to_decimal(), quantity.to_decimal())?)?;
    Ok(())
}

/// 累加退货或退货占用数量，超出数量范围时返回校验错误。
pub fn sum_quantities(current: Decimal, increment: Decimal) -> Result<Decimal> {
    current.checked_add(increment).ok_or_else(return_quantity_overflow)
}

/// 扣除已退数量，净剩余量最低为零。
pub fn subtract_quantity(total: Quantity, returned: Decimal) -> Result<Quantity> {
    let difference =
        total.to_decimal().checked_sub(returned).ok_or_else(net_fulfillment_quantity_overflow)?;
    Ok(Quantity::try_from(difference.max(Decimal::ZERO))?)
}

async fn legacy_revision_claims_for_cases(
    db: &Database,
    cases: &HashMap<SalesReturnCaseId, SalesReturnCase>,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<RevisionLineQuantities> {
    let legacy_ids: Vec<_> = cases
        .iter()
        .filter(|(_, case)| legacy_direct_return_key(case).is_some())
        .map(|(id, _)| id.clone())
        .collect();
    let purchases = db.purchase_return_orders().find_by_sales_return_cases(&legacy_ids, executor).await?;
    legacy_revision_claims(cases, lines, &purchases)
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
) -> Result<RevisionLineQuantities> {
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

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::ids::SalesReturnLineId;

    use super::*;
    use crate::entity::returns::{SalesReturnCaseData, SalesReturnLineData};
    fn quantity(value: &str) -> Quantity {
        value.parse().unwrap()
    }

    fn case(kind: CaseType, route: ReturnRoute, status: SalesReturnCaseStatus) -> SalesReturnCase {
        let mut case = SalesReturnCase::new(
            SalesReturnCaseId::new("return-1"),
            SalesReturnCaseData {
                return_no: "RET-1".into(),
                sales_order_id: SalesOrderId::new("sales-1"),
                acceptance_id: None,
                case_type: kind,
                resolution_mode: ResolutionMode::ReturnRefund,
                reason: "售后".into(),
                discovered_at: Instant::from_unix_secs(100),
                return_route: route,
                evidence_attachment_ids: vec![],
            },
            "operator",
        )
        .unwrap();
        case.stable.status = status;
        case
    }

    fn line(requested: &str) -> SalesReturnLine {
        SalesReturnLine::new(
            SalesReturnLineId::new("return-line-1"),
            SalesReturnLineData {
                sales_return_case_id: SalesReturnCaseId::new("return-1"),
                sales_order_line_id: SalesOrderLineId::new("sales-line-1"),
                source_fulfillment_fact_type: Some("DELIVERY".into()),
                source_fulfillment_line_id: Some("delivery-line-1".into()),
                source_delivery_id: None,
                requested_quantity: quantity(requested),
                received_quantity: None,
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: quantity("0"),
            },
        )
        .unwrap()
    }

    #[test]
    fn reship_and_inactive_cases_do_not_reduce_required_amount_but_legacy_completed_returns_do() {
        let mut return_case =
            case(CaseType::Return, ReturnRoute::DirectToSupplier, SalesReturnCaseStatus::Completed);
        let returned_line = line("3");
        assert_eq!(confirmed_return_quantity(&return_case, &returned_line), Some(quantity("3")));
        return_case.resolution_mode = ResolutionMode::Reship;
        assert_eq!(confirmed_return_quantity(&return_case, &returned_line), None);

        for status in [
            SalesReturnCaseStatus::Draft,
            SalesReturnCaseStatus::InApproval,
            SalesReturnCaseStatus::Rejected,
            SalesReturnCaseStatus::Voided,
        ] {
            return_case.stable.status = status;
            assert!(!is_approved(&return_case));
        }
    }
    #[test]
    fn confirmed_quantities_follow_credit_posting_and_actual_warehouse_receipt() {
        let mut reject =
            case(CaseType::Reject, ReturnRoute::NoPhysicalReturn, SalesReturnCaseStatus::Processing);
        let line_id = SalesOrderLineId::new("sales-line-1");
        let mut totals = SalesReturnQuantities::default();
        totals.record(&reject, &line("4")).unwrap();
        assert!(totals.confirmed_by_sales_line.is_empty());
        assert_eq!(totals.released_before_acceptance["delivery-line-1"], quantity("4"));
        reject.credit_posted_at = Some(Instant::from_unix_secs(200));
        let mut totals = SalesReturnQuantities::default();
        totals.record(&reject, &line("4")).unwrap();
        assert_eq!(totals.confirmed_by_sales_line[&line_id], quantity("4"));
        let mut received =
            case(CaseType::Return, ReturnRoute::CompanyWarehouse, SalesReturnCaseStatus::Processing);
        received.credit_posted_at = Some(Instant::from_unix_secs(200));
        let mut returned = line("4");
        returned.received_quantity = Some(quantity("2"));
        let mut totals = SalesReturnQuantities::default();
        totals.record(&received, &returned).unwrap();
        assert_eq!(totals.confirmed_by_sales_line[&line_id], quantity("2"));
        assert_eq!(totals.reserved_after_acceptance["delivery-line-1"], quantity("2"));
    }

    #[test]
    fn deducts_only_matching_claims_up_to_the_recorded_decrease() {
        let line = SalesOrderLineId::new("line");
        let other = SalesOrderLineId::new("other");
        let revision = SalesOrderRevisionId::new("change");
        let mut totals = SalesReturnQuantities {
            confirmed_by_sales_line: HashMap::from([(line.clone(), quantity("8"))]),
            ..Default::default()
        };
        let claims = HashMap::from([
            ((revision.clone(), line.clone()), quantity("4")),
            ((revision.clone(), other), quantity("8")),
        ]);
        let decreases = HashMap::from([((revision, line.clone()), quantity("2"))]);
        totals.deduct_revision_decreases(claims, &decreases).unwrap();
        assert_eq!(totals.confirmed_by_sales_line[&line], quantity("6"));
    }
}
