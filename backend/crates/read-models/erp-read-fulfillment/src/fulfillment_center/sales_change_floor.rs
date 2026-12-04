//! 销售变更的原始履约数量事实。

use std::collections::HashMap;

use erp_core::ids::{DeliveryId, SalesOrderId, SalesOrderLineId};
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::electronic_delivery::FulfillmentResult;
use erp_fulfillment::repository::FulfillmentExt;
use erp_inventory::repository::InventoryExt;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use crate::{Error, Result};

/// 按稳定销售行汇总原始发货、已确认交付以及当前有效/部分消耗的库存预占数量，补发、重做及失败交付不计入。
pub async fn load_sales_fulfillment_floor(
    db: &Database,
    sales_order_id: &SalesOrderId,
    sales_line_ids: &[SalesOrderLineId],
    executor: &mut dyn Executor,
) -> Result<HashMap<SalesOrderLineId, Quantity>> {
    let repository = db.fulfillment();
    let deliveries = repository.list_acceptance_eligible_deliveries(sales_order_id, executor).await?;
    let delivery_ids = deliveries
        .into_iter()
        .filter(|row| !row.is_reship())
        .map(|row| DeliveryId::new(row.base.id))
        .collect::<Vec<_>>();
    let shipments = repository.delivery_lines_by_delivery_ids(&delivery_ids, executor).await?;
    let electronic = repository.list_confirmed_electronic_deliveries(sales_line_ids, executor).await?;
    let services = repository.list_confirmed_service_fulfillments(sales_line_ids, executor).await?;
    let reservations = db.inventory().operable_reservations_for_sales_lines(sales_line_ids, executor).await?;

    let shipped = shipments.into_iter().map(|line| (line.sales_order_line_id, line.quantity));
    let electronic = electronic
        .into_iter()
        .filter(|row| counts_as_original(row.result, row.fact.reason_code.as_deref()))
        .map(|row| (row.sales_order_line_id, row.quantity));
    let services = services
        .into_iter()
        .filter(|row| counts_as_original(row.result, row.fact.reason_code.as_deref()))
        .map(|row| (row.sales_order_line_id, row.quantity));
    let reserved = reservations
        .into_iter()
        .filter(|row| row.reserved_quantity.to_decimal() > Decimal::ZERO)
        .map(|row| (row.sales_order_line_id, row.reserved_quantity));
    sum_by_line(shipped.chain(electronic).chain(services).chain(reserved))
}

fn counts_as_original(result: FulfillmentResult, reason: Option<&str>) -> bool {
    result != FulfillmentResult::Failure && reason != Some("RESHIP")
}

fn sum_by_line(
    rows: impl IntoIterator<Item = (SalesOrderLineId, Quantity)>,
) -> Result<HashMap<SalesOrderLineId, Quantity>> {
    let mut totals = HashMap::<_, Decimal>::new();
    for (line, quantity) in rows {
        let total = totals.entry(line).or_default();
        *total = total
            .checked_add(quantity.to_decimal())
            .ok_or_else(Error::sales_fulfillment_quantity_overflow)?;
    }
    totals.into_iter().map(|(line, quantity)| Ok((line, Quantity::try_from(quantity)?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_failed_deliveries_and_reship_without_excluding_partial_success() {
        assert!(counts_as_original(FulfillmentResult::Success, None));
        assert!(counts_as_original(FulfillmentResult::PartialSuccess, None));
        assert!(!counts_as_original(FulfillmentResult::Failure, None));
        assert!(!counts_as_original(FulfillmentResult::Success, Some("RESHIP")));
    }

    #[test]
    fn accumulates_multiple_batches_by_stable_line() {
        let line = SalesOrderLineId::new("line-1");
        let other = SalesOrderLineId::new("line-2");
        let totals = sum_by_line([
            (line.clone(), "1.25".parse().unwrap()),
            (other.clone(), "1".parse().unwrap()),
            (line.clone(), "2.125".parse().unwrap()),
        ])
        .unwrap();
        assert_eq!(totals[&line], "3.375".parse().unwrap());
        assert_eq!(totals[&other], "1".parse().unwrap());

        let with_reserved =
            sum_by_line([(line.clone(), "2".parse().unwrap()), (line.clone(), "3".parse().unwrap())])
                .unwrap();
        assert_eq!(with_reserved[&line], "5".parse().unwrap());
    }
}
