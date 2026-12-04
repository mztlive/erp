use erp_core::ids::{SalesOrderId, SalesOrderLineId};
use erp_fulfillment::entity::fulfillment::AcceptanceLineEligibility;
use erp_returns::service::sales_return_quantities::{
    SalesReturnQuantities, subtract_quantity, sum_quantities,
};
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use crate::Result;

pub(in crate::fulfillment_center) async fn load_for_sales_order(
    db: &Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<SalesReturnQuantities> {
    let (mut returned, claims) =
        erp_returns::service::sales_return_quantities::load_for_sales_order(db, sales_order_id, executor)
            .await?;
    let lines = claims.keys().cloned().collect::<Vec<_>>();
    let decreases = erp_sales::service::sales_order::revision_decreases::revision_line_decreases(
        db,
        sales_order_id,
        &lines,
        executor,
    )
    .await?;
    returned.deduct_revision_decreases(claims, &decreases)?;
    Ok(returned)
}

/// 将已确认退货量计入净应履约量，曾经签收的已退货数量从净验收量扣除。
pub(in crate::fulfillment_center) fn apply_to_acceptance(
    quantities: &SalesReturnQuantities,
    lines: &mut [AcceptanceLineEligibility],
) -> Result<()> {
    for line in lines {
        let line_id = SalesOrderLineId::new(line.sales_order_line_id.clone());
        if let Some(returned) = quantities.confirmed_by_sales_line.get(&line_id) {
            line.required_quantity = subtract_quantity(line.required_quantity, returned.to_decimal())?;
        }

        let returned_from_accepted = line
            .facts
            .iter()
            .filter_map(|fact| {
                quantities
                    .reserved_after_acceptance
                    .get(&fact.fulfillment_line_id)
                    .map(|returned| returned.to_decimal().min(fact.net_accepted_quantity.to_decimal()))
            })
            .try_fold(Decimal::ZERO, sum_quantities)?;
        line.net_accepted_quantity = subtract_quantity(line.net_accepted_quantity, returned_from_accepted)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use erp_core::money::Quantity;
    use erp_fulfillment::entity::facts::AcceptanceFulfillmentProgress;
    use erp_fulfillment::entity::fulfillment::{AcceptanceFactEligibility, AcceptanceProgress};

    use super::*;

    fn quantity(value: &str) -> Quantity {
        value.parse().unwrap()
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
        let mut totals = SalesReturnQuantities::default();
        let mut lines = [projected_line("4", "0", "0")];
        apply_to_acceptance(&totals, &mut lines).unwrap();
        assert_eq!(lines[0].required_quantity, quantity("4"));
        assert_eq!(
            AcceptanceProgress::derive(&lines).unwrap().progress,
            AcceptanceFulfillmentProgress::NotStarted
        );

        totals.confirmed_by_sales_line.insert(SalesOrderLineId::new("sales-line-1"), quantity("4"));
        apply_to_acceptance(&totals, &mut lines).unwrap();
        assert_eq!(lines[0].required_quantity, quantity("0"));
        let progress = AcceptanceProgress::derive(&lines).unwrap();
        assert_eq!(progress.progress, AcceptanceFulfillmentProgress::Completed);
        assert!(!progress.has_remaining_eligible);
    }

    #[test]
    fn short_warehouse_receipt_decreases_both_required_and_previously_accepted_amount_by_actual_return() {
        let totals = SalesReturnQuantities {
            confirmed_by_sales_line: HashMap::from([(SalesOrderLineId::new("sales-line-1"), quantity("2"))]),
            reserved_after_acceptance: HashMap::from([("delivery-line-1".into(), quantity("2"))]),
            ..Default::default()
        };
        let mut lines = [projected_line("6", "6", "0")];
        apply_to_acceptance(&totals, &mut lines).unwrap();

        assert_eq!(lines[0].required_quantity, quantity("4"));
        assert_eq!(lines[0].net_accepted_quantity, quantity("4"));
        assert_eq!(
            AcceptanceProgress::derive(&lines).unwrap().progress,
            AcceptanceFulfillmentProgress::Completed
        );
    }
}
