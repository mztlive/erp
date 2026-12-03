//! 仓发按预占和库存余额汇总写入，逐发货行保存不可变分录与流水。

use std::collections::{BTreeMap, BTreeSet};

use erp_core::common::source::SourceType;
use erp_core::common::time::Instant;
use erp_core::ids::{
    SalesOrderLineId, StockMovementId, StockReservationEntryId, StockReservationId, WarehouseId,
};
use erp_core::money::Quantity;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::entity::inventory::zero_quantity;
use crate::error::messages::fulfillment as messages;
use crate::repository::prelude::*;
use crate::{
    InventoryExt, MovementDirection, MovementType, ReservationEntryType, Result, StockMovement,
    StockMovementData, StockReservation, StockReservationEntry, StockReservationEntryData,
};

/// 库存消费的单条仓发事实。
pub struct WarehouseShipmentLine {
    /// 发货单身份，供预占流水和出库事实关联。
    pub delivery_id: String,
    /// 当前发货行身份。
    pub line_id: String,
    /// 冻结销售明细身份。
    pub sales_order_line_id: SalesOrderLineId,
    /// 原发货行预占引用；未提供时保留原业务错误。
    pub stock_reservation_id: Option<StockReservationId>,
    /// 发货表头仓库；在预占归属和数量校验后检查。
    pub warehouse_id: Option<WarehouseId>,
    /// 本行发货数量。
    pub quantity: Quantity,
}

/// 在发货根事务内批量核对库存来源，按预占和余额合并扣量，保留逐行库存事实。
/// 任一预占不足、归属错误、并发变化或事实保存失败均返回错误，调用方须回滚原事务。
pub async fn post_warehouse_ship_lines(
    db: &Database,
    executor: &mut dyn Executor,
    lines: &[WarehouseShipmentLine],
    occurred_at: Instant,
    actor_id: &str,
) -> Result<()> {
    let ids = lines
        .iter()
        .filter_map(|line| line.stock_reservation_id.as_ref().map(ToString::to_string))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let reservations = db.stock_reservations().list_active_by_ids(&ids, executor).await?;
    let plan = plan_shipments(lines, &reservations, occurred_at, actor_id)?;

    let balances = db.inventory().stock_balances_for_dimensions(plan.balances.keys(), executor).await?;
    let balances = balances
        .into_iter()
        .map(|row| ((row.warehouse_id.to_string(), row.sku_id.to_string()), row.base.id))
        .collect::<BTreeMap<_, _>>();
    let balance_changes = plan
        .balances
        .iter()
        .map(|(key, change)| {
            let id = balances.get(key).ok_or_else(messages::inventory_shipment_not_found)?;
            Ok((id, change))
        })
        .collect::<Result<Vec<_>>>()?;

    for (id, quantity) in plan.reservations {
        if !db.stock_reservations().consume_quantity(&id, quantity, executor).await? {
            return Err(messages::quantity_status_unavailable());
        }
    }
    for (id, change) in balance_changes {
        if !db.stock_balances().ship_reserved(id, change.quantity, &change.last_movement_id, executor).await?
        {
            return Err(messages::shipment_unavailable());
        }
    }
    db.inventory().create_reservation_entries(&plan.entries, executor).await?;
    db.inventory().create_stock_movements(&plan.movements, executor).await?;
    Ok(())
}

struct ShipmentPlan {
    reservations: BTreeMap<String, Quantity>,
    balances: BTreeMap<(String, String), BalanceChange>,
    entries: Vec<StockReservationEntry>,
    movements: Vec<StockMovement>,
}

struct BalanceChange {
    quantity: Quantity,
    last_movement_id: String,
}

fn plan_shipments(
    lines: &[WarehouseShipmentLine],
    reservations: &[StockReservation],
    occurred_at: Instant,
    actor_id: &str,
) -> Result<ShipmentPlan> {
    let reservation_by_id =
        reservations.iter().map(|row| (row.base.id.as_str(), row)).collect::<BTreeMap<_, _>>();
    let mut plan = ShipmentPlan {
        reservations: BTreeMap::new(),
        balances: BTreeMap::new(),
        entries: Vec::with_capacity(lines.len()),
        movements: Vec::with_capacity(lines.len()),
    };

    for line in lines {
        let id = line.stock_reservation_id.as_ref().ok_or_else(messages::post_with_store_blocked)?;
        let reservation = reservation_by_id.get(id.as_ref()).ok_or_else(messages::inventory_not_found)?;
        let consumed = plan.reservations.entry(id.to_string()).or_insert_with(zero_quantity);
        let total = add_quantity(*consumed, line.quantity)?;
        let warehouse =
            reservation.shipment_warehouse(&line.sales_order_line_id, total, line.warehouse_id.as_ref())?;
        *consumed = total;

        let entry = StockReservationEntry::new(
            StockReservationEntryId::new(next_id()),
            StockReservationEntryData {
                reservation_id: id.clone(),
                entry_type: ReservationEntryType::Consume,
                quantity: line.quantity,
                source_document_id: line.delivery_id.clone(),
            },
        )?;
        let movement = StockMovement::new(
            StockMovementId::new(next_id()),
            StockMovementData {
                warehouse_id: warehouse.clone(),
                sku_id: reservation.sku_id.clone(),
                movement_type: MovementType::WarehouseShipOut,
                direction: MovementDirection::Decrease,
                quantity: line.quantity,
                source_document_id: line.delivery_id.clone(),
                source_line_id: Some(line.line_id.clone()),
                reversal_of_movement_id: None,
                fact_no: next_id(),
                occurred_at,
                recorded_at: occurred_at,
                recorded_by: actor_id.into(),
                source_type: SourceType::Erp,
                source_reference: None,
                reason_code: None,
                reason_text: None,
            },
        )?;

        let balance = plan
            .balances
            .entry((warehouse.to_string(), reservation.sku_id.to_string()))
            .or_insert_with(|| BalanceChange { quantity: zero_quantity(), last_movement_id: String::new() });
        balance.quantity = add_quantity(balance.quantity, line.quantity)?;
        balance.last_movement_id = movement.base.id.clone();
        plan.entries.push(entry);
        plan.movements.push(movement);
    }
    Ok(plan)
}

fn add_quantity(lhs: Quantity, rhs: Quantity) -> Result<Quantity> {
    let total = lhs.to_decimal().checked_add(rhs.to_decimal()).ok_or_else(messages::shipment_unavailable)?;
    Ok(Quantity::try_from(total)?)
}

#[cfg(test)]
mod tests {
    use erp_core::ids::SkuId;

    use super::*;
    use crate::{ReservationStatus, StockReservationData, StockReservationSourceType};

    fn reservation(id: &str, quantity: &str) -> StockReservation {
        StockReservation::new(
            StockReservationId::new(id),
            StockReservationData {
                warehouse_id: WarehouseId::new("warehouse-1"),
                sku_id: SkuId::new("sku-1"),
                sales_order_line_id: SalesOrderLineId::new("sales-line-1"),
                source_type: StockReservationSourceType::ExistingStock,
                purchase_line_sales_allocation_id: None,
                source_receipt_line_id: None,
                source_allocation_id: Some(format!("allocation-{id}")),
                reserved_quantity: quantity.parse().unwrap(),
                consumed_quantity: zero_quantity(),
                released_quantity: zero_quantity(),
                status: ReservationStatus::Active,
            },
        )
        .unwrap()
    }

    fn shipping_line(index: usize, id: &str) -> WarehouseShipmentLine {
        WarehouseShipmentLine {
            delivery_id: "delivery-1".into(),
            line_id: format!("line-{index}"),
            sales_order_line_id: SalesOrderLineId::new("sales-line-1"),
            stock_reservation_id: Some(StockReservationId::new(id)),
            warehouse_id: Some(WarehouseId::new("warehouse-1")),
            quantity: "1".parse().unwrap(),
        }
    }

    #[test]
    fn many_address_lines_keep_facts_and_share_quantity_updates() {
        let lines = (0..500)
            .map(|index| shipping_line(index, if index % 2 == 0 { "first" } else { "second" }))
            .collect::<Vec<_>>();
        let plan = plan_shipments(
            &lines,
            &[reservation("first", "250"), reservation("second", "250")],
            Instant::now(),
            "actor-1",
        )
        .unwrap();
        assert_eq!(plan.reservations.len(), 2);
        assert_eq!(plan.reservations["first"], "250".parse().unwrap());
        assert_eq!(plan.reservations["second"], "250".parse().unwrap());
        assert_eq!(plan.entries.len(), 500);
        assert_eq!(plan.movements.len(), 500);
        assert!(plan.movements.iter().zip(&lines).all(|(movement, line)| {
            movement.source_line_id.as_deref() == Some(line.line_id.as_str())
                && movement.quantity == line.quantity
        }));
        assert_eq!(plan.balances.len(), 1);
        let balance = plan.balances.values().next().unwrap();
        assert_eq!(balance.quantity, "500".parse().unwrap());
        assert_eq!(balance.last_movement_id, plan.movements.last().unwrap().base.id);
    }

    #[test]
    fn separate_address_lines_cannot_consume_more_than_the_same_reservation() {
        let lines = [shipping_line(1, "first"), shipping_line(2, "first")];
        let result = plan_shipments(&lines, &[reservation("first", "1")], Instant::now(), "actor-1");
        assert!(matches!(result, Err(crate::Error::BusinessLogicError(_))));
    }
}
