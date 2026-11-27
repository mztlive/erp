mod legacy;

use std::collections::HashMap;
use std::hash::Hash;

use erp_core::ids::{SalesOrderId, SalesOrderLineId, SalesReturnCaseId};
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::AcceptanceLineEligibility;
use erp_returns::entity::returns::{
    CaseType, ResolutionMode, ReturnRoute, SalesReturnCase, SalesReturnCaseStatus, SalesReturnLine,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use crate::{Error, Result};

#[derive(Default)]
pub(in crate::fulfillment_center) struct SalesReturnQuantities {
    pub(in crate::fulfillment_center) released_before_acceptance: HashMap<String, Quantity>,
    pub(in crate::fulfillment_center) reserved_after_acceptance: HashMap<String, Quantity>,
    confirmed_by_sales_line: HashMap<SalesOrderLineId, Quantity>,
}

impl SalesReturnQuantities {
    /// 将已确认退货量计入净应履约量，曾经签收的已退货数量从净验收量扣除。
    pub(in crate::fulfillment_center) fn apply_to_acceptance(
        &self,
        lines: &mut [AcceptanceLineEligibility],
    ) -> Result<()> {
        for line in lines {
            let line_id = SalesOrderLineId::new(line.sales_order_line_id.clone());
            if let Some(returned) = self.confirmed_by_sales_line.get(&line_id) {
                line.required_quantity = subtract_quantity(line.required_quantity, returned.to_decimal())?;
            }

            let returned_from_accepted = line
                .facts
                .iter()
                .filter_map(|fact| {
                    self.reserved_after_acceptance
                        .get(&fact.fulfillment_line_id)
                        .map(|returned| returned.to_decimal().min(fact.net_accepted_quantity.to_decimal()))
                })
                .try_fold(Decimal::ZERO, sum_quantities)?;
            line.net_accepted_quantity =
                subtract_quantity(line.net_accepted_quantity, returned_from_accepted)?;
        }
        Ok(())
    }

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

/// 按销售稳定行汇总已红字过账或已结案的退货/减量数量。
pub(crate) async fn load_sales_returned_quantities(
    db: &Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<HashMap<SalesOrderLineId, Quantity>> {
    Ok(load_for_sales_order(db, sales_order_id, executor).await?.confirmed_by_sales_line)
}

pub(in crate::fulfillment_center) async fn load_for_sales_order(
    db: &Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<SalesReturnQuantities> {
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
    for (line_id, already_reduced) in
        legacy::quantities_in_sales_revision(db, sales_order_id, &cases, &lines, executor).await?
    {
        if let Some(quantity) = quantities.confirmed_by_sales_line.get_mut(&line_id) {
            *quantity = subtract_quantity(*quantity, already_reduced.to_decimal())?;
        }
    }
    Ok(quantities)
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

fn sum_quantities(current: Decimal, increment: Decimal) -> Result<Decimal> {
    current.checked_add(increment).ok_or_else(|| Error::ValidationError("退货数量汇总溢出".into()))
}

fn subtract_quantity(total: Quantity, returned: Decimal) -> Result<Quantity> {
    let difference = total
        .to_decimal()
        .checked_sub(returned)
        .ok_or_else(|| Error::ValidationError("净履约数量计算溢出".into()))?;
    Ok(Quantity::try_from(difference.max(Decimal::ZERO))?)
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::ids::SalesReturnLineId;
    use erp_fulfillment::entity::facts::AcceptanceFulfillmentProgress;
    use erp_fulfillment::entity::fulfillment::{AcceptanceFactEligibility, AcceptanceProgress};
    use erp_returns::entity::returns::{SalesReturnCaseData, SalesReturnLineData};

    use super::*;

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

    fn projected_line(required: &str, accepted: &str, remaining: &str) -> AcceptanceLineEligibility {
        AcceptanceLineEligibility::from_facts(
            "sales-line-1".into(),
            quantity(required),
            vec![AcceptanceFactEligibility {
                fulfillment_line_id: "delivery-line-1".into(),
                net_accepted_quantity: quantity(accepted),
                eligible_quantity: quantity(remaining),
            }],
        )
        .unwrap()
    }

    #[test]
    fn fully_rejected_sale_with_zero_net_requirement_is_fulfilled_without_acceptance() {
        let mut case =
            case(CaseType::Reject, ReturnRoute::NoPhysicalReturn, SalesReturnCaseStatus::Processing);
        let mut totals = SalesReturnQuantities::default();
        let mut lines = [projected_line("4", "0", "0")];
        totals.record(&case, &line("4")).unwrap();
        totals.apply_to_acceptance(&mut lines).unwrap();
        assert_eq!(lines[0].required_quantity, quantity("4"));
        assert_eq!(
            AcceptanceProgress::derive(&lines).unwrap().progress,
            AcceptanceFulfillmentProgress::NotStarted
        );

        case.credit_posted_at = Some(Instant::from_unix_secs(200));
        let mut totals = SalesReturnQuantities::default();
        totals.record(&case, &line("4")).unwrap();
        totals.apply_to_acceptance(&mut lines).unwrap();
        assert_eq!(lines[0].required_quantity, quantity("0"));
        let progress = AcceptanceProgress::derive(&lines).unwrap();
        assert_eq!(progress.progress, AcceptanceFulfillmentProgress::Completed);
        assert!(!progress.has_remaining_eligible);
    }

    #[test]
    fn short_warehouse_receipt_decreases_both_required_and_previously_accepted_amount_by_actual_return() {
        let mut case =
            case(CaseType::Return, ReturnRoute::CompanyWarehouse, SalesReturnCaseStatus::Processing);
        case.credit_posted_at = Some(Instant::from_unix_secs(200));
        let mut returned_line = line("4");
        returned_line.received_quantity = Some(quantity("2"));
        let mut totals = SalesReturnQuantities::default();
        totals.record(&case, &returned_line).unwrap();
        let mut lines = [projected_line("6", "6", "0")];
        totals.apply_to_acceptance(&mut lines).unwrap();

        assert_eq!(lines[0].required_quantity, quantity("4"));
        assert_eq!(lines[0].net_accepted_quantity, quantity("4"));
        assert_eq!(totals.reserved_after_acceptance["delivery-line-1"], quantity("2"));
        assert_eq!(
            AcceptanceProgress::derive(&lines).unwrap().progress,
            AcceptanceFulfillmentProgress::Completed
        );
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
}
