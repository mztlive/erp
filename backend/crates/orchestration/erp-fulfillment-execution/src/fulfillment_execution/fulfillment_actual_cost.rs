//! 履约确认与实物发货后的实际采购成本；与履约事实复用同一个事务。

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use erp_core::common::time::Instant;
use erp_core::ids::{
    DeliveryId, FileAssetId, PurchaseLineSalesAllocationId, SalesOrderId, SalesOrderLineId,
    SalesOrderRevisionId, SalesOrderRevisionLineId, SupplierAccountId,
};
use erp_core::money::{Quantity, Rate, UnitPrice, line_amounts};
use erp_finance::entity::cost::{delivery_cost_version, delivery_cost_versions};
use erp_finance::repository::CostExt;
use erp_finance::service::cost::fulfillment_actual::{
    CostAmounts, DeliveryActualCostFact, FulfillmentCostFact, cumulative_cost_delta, prepare,
    prepare_delivery_line,
};
use erp_finance::service::cost::persist_cost_entry;
use erp_fulfillment::entity::fulfillment::{Delivery, DeliveryLine};
use erp_fulfillment::repository::FulfillmentExt;
use erp_inventory::InventoryExt;
use erp_procurement::entity::purchase_order::PurchaseOrder;
use erp_procurement::repository::PurchaseOrderExt;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

/// 已确认履约的金额来源和业务凭证，类型间共用同一采购分配唯一身份。
pub(super) struct ActualCostSource<'a> {
    pub purchase: &'a PurchaseOrder,
    pub allocation_id: &'a PurchaseLineSalesAllocationId,
    pub sales_order_line_id: &'a SalesOrderLineId,
    pub quantity: Quantity,
    pub occurred_at: Instant,
    pub evidence_attachment_id: Option<FileAssetId>,
}

// 将已确认的整笔采购销售分配记入实际成本，不另开事务。
//
// `source` 为已通过采购资格、当前分配和履约状态校验的来源；`executor` 为包含履约确认的根事务执行器。
//
// 成本及精确销售明细分配写入成功时返回 `Ok(())`。来源缺失、履约数量超出冻结分配、成本非法或重复过账时回滚整个确认事务。
pub(super) async fn post(
    db: &Database,
    source: ActualCostSource<'_>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let allocation = db
        .purchase_line_sales_allocations()
        .find_by_id(source.allocation_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::fulfillment_execution::post_fulfillment_procurement_not_found)?;
    let line = db
        .purchase_order_revision_lines()
        .find_by_id(allocation.purchase_order_revision_line_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::fulfillment_execution::fulfillment_procurement_not_found)?;

    let prepared = prepare(FulfillmentCostFact {
        purchase_order_id: source.purchase.base.id.clone(),
        allocation_id: allocation.base.id.clone(),
        allocation_version: allocation.base.version,
        allocated_quantity: allocation.allocated_quantity,
        fulfilled_quantity: source.quantity,
        gross_amount: allocation.allocated_cost_gross,
        net_amount: allocation.allocated_cost_net,
        input_tax_rate: line.input_tax_rate.unwrap_or(Rate::from_str("0")?),
        supplier_id: source.purchase.supplier_id.clone(),
        sales_order_id: source.purchase.sales_order_id.clone(),
        sales_order_line_id: source.sales_order_line_id.clone(),
        occurred_at: source.occurred_at,
        evidence_attachment_id: source.evidence_attachment_id,
    })?;
    if let Some(prepared) = prepared {
        persist_cost_entry(db, prepared, executor).await?;
    }
    Ok(())
}

// 当前发货已写入状态，但成本尚未登记。销售单写守卫串行化同一来源的分批发货。
pub(super) async fn post_delivery_actual_costs(
    db: &Database,
    delivery: &Delivery,
    lines: &[DeliveryLine],
    occurred_at: Instant,
    executor: &mut dyn Executor,
) -> Result<()> {
    if delivery.reship_return_case_id.is_some() || lines.is_empty() {
        return Ok(());
    }

    let reservations = reservation_cost_sources(db, lines, executor).await?;
    let allocation_ids = ids(lines.iter().filter_map(|line| allocation_source(line, &reservations)));
    let mut purchase_costs = load_purchase_costs(db, &allocation_ids, executor).await?;
    if !purchase_costs.is_empty() {
        load_posted_shipments(db, delivery, &mut purchase_costs, executor).await?;
    }

    let use_sales_price = lines
        .iter()
        .any(|line| allocation_source(line, &reservations).is_none_or(|id| !purchase_costs.contains_key(id)));
    let sales_prices = if use_sales_price {
        load_sales_prices(db, &delivery.sales_order_id, executor).await?
    } else {
        HashMap::new()
    };

    let mut costs = Vec::new();
    let mut allocations = Vec::new();
    let mut zero_costs = Vec::new();
    for line in lines {
        let purchase = allocation_source(line, &reservations).and_then(|id| purchase_costs.get_mut(id));
        let fact = match purchase {
            Some(purchase) => {
                let fact = purchase.cost_fact(delivery, line, occurred_at)?;
                if fact.net_amount.to_decimal().is_zero() {
                    zero_costs.push(line.base.id.clone());
                    continue;
                }
                fact
            },
            None => {
                let Some(&(unit_cost, rate)) = sales_prices.get(line.sales_order_line_id.as_ref()) else {
                    continue;
                };
                let (gross_amount, net_amount, _) = line_amounts(unit_cost, line.quantity, rate);
                DeliveryActualCostFact {
                    source_fact_type: "delivery_shipment".into(),
                    source_document_id: delivery.base.id.clone(),
                    source_line_id: line.base.id.clone(),
                    source_version: "1".into(),
                    delivered_quantity: line.quantity,
                    gross_amount,
                    net_amount,
                    input_tax_rate: rate,
                    supplier_id: None,
                    sales_order_id: delivery.sales_order_id.clone(),
                    sales_order_line_id: line.sales_order_line_id.clone(),
                    occurred_at,
                }
            },
        };
        if let Some(prepared) = prepare_delivery_line(fact)? {
            costs.push(prepared.entry);
            allocations.extend(prepared.allocations);
        }
    }
    db.cost().create_cost_entries_with_allocations(&costs, allocations, executor).await?;
    db.fulfillment().mark_purchase_cost_rounded_to_zero(&delivery.base.id, &zero_costs, executor).await?;
    Ok(())
}

struct PurchaseShipmentCost {
    allocation_id: String,
    purchase_id: String,
    supplier_id: SupplierAccountId,
    quantity: Quantity,
    total: CostAmounts,
    tax_rate: Rate,
    shipped: Quantity,
    unpriced_history: Quantity,
    booked: CostAmounts,
}

impl PurchaseShipmentCost {
    fn ship(&mut self, quantity: Quantity) -> Result<()> {
        self.shipped = Quantity::try_from(self.shipped.to_decimal() + quantity.to_decimal())?;
        Ok(())
    }

    fn add_posted_line(&mut self, quantity: Quantity, cost_accounted: bool) -> Result<()> {
        self.ship(quantity)?;
        if !cost_accounted {
            let legacy_amount =
                cumulative_cost_delta(self.quantity, quantity, self.total, CostAmounts::default())?;
            if !legacy_amount.net.to_decimal().is_zero() {
                self.unpriced_history =
                    Quantity::try_from(self.unpriced_history.to_decimal() + quantity.to_decimal())?;
            }
        }
        Ok(())
    }

    fn post_amounts(&mut self, quantity: Quantity) -> Result<CostAmounts> {
        self.ship(quantity)?;
        let mut accounted = self.booked;
        // 旧版没有过账的已发数量保留自己的份额，后续发货只登记本批成本。
        accounted.accumulate(cumulative_cost_delta(
            self.quantity,
            self.unpriced_history,
            self.total,
            CostAmounts::default(),
        )?);
        let amounts = cumulative_cost_delta(self.quantity, self.shipped, self.total, accounted)?;
        self.booked.accumulate(amounts);
        Ok(amounts)
    }

    fn cost_fact(
        &mut self,
        delivery: &Delivery,
        line: &DeliveryLine,
        occurred_at: Instant,
    ) -> Result<DeliveryActualCostFact> {
        let amounts = self.post_amounts(line.quantity)?;

        Ok(DeliveryActualCostFact {
            source_fact_type: "purchase_fulfillment".into(),
            source_document_id: self.purchase_id.clone(),
            source_line_id: self.allocation_id.clone(),
            source_version: delivery_cost_version(&line.base.id),
            delivered_quantity: line.quantity,
            gross_amount: amounts.gross,
            net_amount: amounts.net,
            input_tax_rate: self.tax_rate,
            supplier_id: Some(self.supplier_id.clone()),
            sales_order_id: delivery.sales_order_id.clone(),
            sales_order_line_id: line.sales_order_line_id.clone(),
            occurred_at,
        })
    }
}

async fn load_purchase_costs(
    db: &Database,
    allocation_ids: &[String],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, PurchaseShipmentCost>> {
    let allocations =
        db.purchase_line_sales_allocations().list_active_by_ids(allocation_ids, executor).await?;
    let line_ids =
        ids(allocations.iter().map(|allocation| allocation.purchase_order_revision_line_id.as_ref()));
    let lines = db.purchase_order_revision_lines().list_active_by_ids(&line_ids, executor).await?;
    let revision_ids = ids(lines.iter().map(|line| line.purchase_order_revision_id.as_ref()));
    let revisions = db.purchase_order_revisions().list_active_by_ids(&revision_ids, executor).await?;
    let purchase_ids = ids(revisions.iter().map(|revision| revision.purchase_order_id.as_ref()));
    let purchases = db.purchase_orders().list_active_by_ids(&purchase_ids, executor).await?;

    let lines: HashMap<_, _> = lines.iter().map(|line| (line.base.id.as_str(), line)).collect();
    let revisions: HashMap<_, _> =
        revisions.iter().map(|revision| (revision.base.id.as_str(), revision)).collect();
    let purchases: HashMap<_, _> =
        purchases.iter().map(|purchase| (purchase.base.id.as_str(), purchase)).collect();
    let zero_tax = Rate::from_str("0")?;
    let zero_quantity = Quantity::from_str("0")?;
    let mut result = HashMap::new();
    for allocation in allocations {
        let Some(line) = lines.get(allocation.purchase_order_revision_line_id.as_ref()) else {
            continue;
        };
        let Some(revision) = revisions.get(line.purchase_order_revision_id.as_ref()) else {
            continue;
        };
        let Some(purchase) = purchases.get(revision.purchase_order_id.as_ref()) else {
            continue;
        };
        result.insert(
            allocation.base.id.clone(),
            PurchaseShipmentCost {
                allocation_id: allocation.base.id,
                purchase_id: purchase.base.id.clone(),
                supplier_id: purchase.supplier_id.clone(),
                quantity: allocation.allocated_quantity,
                total: CostAmounts {
                    gross: allocation.allocated_cost_gross,
                    net: allocation.allocated_cost_net,
                },
                tax_rate: line.input_tax_rate.unwrap_or(zero_tax),
                shipped: zero_quantity,
                unpriced_history: zero_quantity,
                booked: CostAmounts::default(),
            },
        );
    }
    Ok(result)
}

async fn load_posted_shipments(
    db: &Database,
    current: &Delivery,
    purchase_costs: &mut HashMap<String, PurchaseShipmentCost>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let deliveries =
        db.fulfillment().list_acceptance_eligible_deliveries(&current.sales_order_id, executor).await?;
    let historical_ids: Vec<_> = deliveries
        .into_iter()
        .filter(|delivery| delivery.base.id != current.base.id && delivery.reship_return_case_id.is_none())
        .map(|delivery| DeliveryId::new(delivery.base.id))
        .collect();
    let historical = db.fulfillment().delivery_lines_by_delivery_ids(&historical_ids, executor).await?;
    let reservations = reservation_cost_sources(db, &historical, executor).await?;
    let sources: Vec<_> = purchase_costs
        .values()
        .map(|source| (source.purchase_id.clone(), source.allocation_id.clone()))
        .collect();
    let mut costed_versions: HashMap<String, HashSet<String>> = HashMap::new();
    for entry in db.cost().purchase_shipment_costs(&sources, executor).await? {
        if let Some(allocation) = purchase_costs.get_mut(&entry.source_line_id) {
            allocation.booked.accumulate(CostAmounts { gross: entry.gross_amount, net: entry.net_amount });
            costed_versions.entry(entry.source_line_id).or_default().insert(entry.source_version);
        }
    }
    for line in &historical {
        if let Some(id) = allocation_source(line, &reservations)
            && let Some(allocation) = purchase_costs.get_mut(id)
        {
            let cost_accounted = line.purchase_cost_rounded_to_zero
                || costed_versions.get(id).is_some_and(|versions| {
                    delivery_cost_versions(&line.base.id).iter().any(|version| versions.contains(version))
                });
            allocation.add_posted_line(line.quantity, cost_accounted)?;
        }
    }
    Ok(())
}

async fn reservation_cost_sources(
    db: &Database,
    lines: &[DeliveryLine],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, PurchaseLineSalesAllocationId>> {
    let ids = ids(lines.iter().filter_map(|line| line.stock_reservation_id.as_ref().map(AsRef::as_ref)));
    Ok(db
        .stock_reservations()
        .list_active_by_ids(&ids, executor)
        .await?
        .into_iter()
        .filter_map(|row| row.purchase_line_sales_allocation_id.map(|allocation| (row.base.id, allocation)))
        .collect())
}

fn allocation_source<'a>(
    line: &'a DeliveryLine,
    reservations: &'a HashMap<String, PurchaseLineSalesAllocationId>,
) -> Option<&'a str> {
    line.purchase_line_sales_allocation_id
        .as_ref()
        .or_else(|| line.stock_reservation_id.as_ref().and_then(|id| reservations.get(id.as_ref())))
        .map(AsRef::as_ref)
}

fn ids<'a>(values: impl Iterator<Item = &'a str>) -> Vec<String> {
    values.collect::<HashSet<_>>().into_iter().map(str::to_owned).collect()
}

// 无冻结采购分配的库存延续销售生效版本的采购供给价和税率。
async fn load_sales_prices(
    db: &Database,
    sales: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<HashMap<String, (UnitPrice, Rate)>> {
    let Some(order) = db.sales_orders().find_by_id(sales.as_ref(), executor).await? else {
        return Ok(HashMap::new());
    };
    let Some(revision) = order.stable.current_revision_id.as_deref() else {
        return Ok(HashMap::new());
    };
    let lines = db
        .sales_order_revision_lines()
        .list_lines_by_revision(&SalesOrderRevisionId::new(revision), executor)
        .await?;
    let ids: Vec<_> = lines.iter().map(|line| SalesOrderRevisionLineId::new(line.base.id.clone())).collect();
    let goods =
        db.sales_order_goods_service_line_revisions().list_by_revision_line_ids(&ids, executor).await?;
    let goods: HashMap<_, _> = goods
        .into_iter()
        .filter_map(|line| line.procurement_supply_price_gross.map(|price| (line.revision_line_id, price)))
        .collect();
    Ok(lines
        .into_iter()
        .filter_map(|line| {
            let price = goods.get(&SalesOrderRevisionLineId::new(line.base.id))?;
            (price.to_decimal().is_sign_positive() && !price.to_decimal().is_zero())
                .then(|| (line.sales_order_line_id.to_string(), (*price, line.sales_tax_rate)))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(quantity: &str, amount: &str) -> PurchaseShipmentCost {
        let zero = "0".parse().unwrap();
        let amount = amount.parse().unwrap();
        PurchaseShipmentCost {
            allocation_id: "allocation-1".into(),
            purchase_id: "purchase-1".into(),
            supplier_id: SupplierAccountId::new("supplier-1"),
            quantity: quantity.parse().unwrap(),
            total: CostAmounts { gross: amount, net: amount },
            tax_rate: "0".parse().unwrap(),
            shipped: zero,
            unpriced_history: zero,
            booked: CostAmounts::default(),
        }
    }

    #[test]
    fn later_shipment_does_not_backfill_unpriced_legacy_lines() {
        let mut cost = source("3", "90.00");
        let unit = "1".parse().unwrap();
        cost.add_posted_line(unit, false).unwrap();
        cost.add_posted_line(unit, false).unwrap();
        let current = cost.post_amounts(unit).unwrap();
        assert_eq!(current.gross, "30.00".parse().unwrap());
        assert_eq!(current.net, "30.00".parse().unwrap());
    }

    #[test]
    fn later_shipment_preserves_booked_legacy_cents() {
        let mut cost = source("3", "10.01");
        let unit = "1".parse().unwrap();
        cost.add_posted_line(unit, true).unwrap();
        cost.add_posted_line(unit, true).unwrap();
        let booked = "6.68".parse().unwrap();
        cost.booked = CostAmounts { gross: booked, net: booked };
        assert_eq!(cost.post_amounts(unit).unwrap().gross, "3.33".parse().unwrap());
    }

    #[test]
    fn unposted_legacy_zero_and_explicit_new_zero_remain_in_cost_basis() {
        let unit = "1".parse().unwrap();
        let mut legacy = source("3", "0.01");
        legacy.add_posted_line(unit, false).unwrap();
        assert_eq!(legacy.post_amounts(unit).unwrap().net, "0.01".parse().unwrap());

        let mut current = source("5", "0.03");
        assert_eq!(current.post_amounts(unit).unwrap().net, "0.01".parse().unwrap());
        current.add_posted_line(unit, true).unwrap();
        assert_eq!(current.post_amounts(unit).unwrap().net, "0.01".parse().unwrap());
        assert_eq!(current.unpriced_history, "0".parse().unwrap());
    }
}
