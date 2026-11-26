//! 履约异常补发、销售退回入库与采购退货出库的库存余额与流水写入；复用调用方唯一执行器。

use erp_core::common::source::SourceType;
use erp_core::common::time::Instant;
use erp_core::ids::{SkuId, StockBalanceId, StockMovementId, WarehouseId};
use erp_core::money::Quantity;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use super::fulfillment::{InventoryWriteStore, MongoInventoryStore};
use crate::entity::inventory::zero_quantity;
use crate::{
    Error, MovementDirection, MovementType, Result, StockBalance, StockBalanceData, StockMovement,
    StockMovementData,
};

/// 仓发补发出库输入（从目标仓可用库存直接扣减，库存不足时阻断，不产生负库存）。
pub struct WarehouseReshipLine {
    /// 补发发货单主键。
    pub delivery_id: String,
    /// 补发发货行主键。
    pub delivery_line_id: String,
    /// 关联的销售异常/退货处理单号（写入流水原因说明）。
    pub return_case_no: String,
    /// 出库仓库。
    pub warehouse_id: WarehouseId,
    /// 商品 SKU。
    pub sku_id: SkuId,
    /// 本次补发数量（正数）。
    pub quantity: Quantity,
}

/// 销售退回公司仓验收合格入库输入（增加目标仓现存与可用库存）。
pub struct SalesReturnInLine {
    /// 销售退货处理单主键。
    pub sales_return_case_id: String,
    /// 销售退货明细行主键。
    pub sales_return_line_id: String,
    /// 退入仓库。
    pub warehouse_id: WarehouseId,
    /// 商品 SKU。
    pub sku_id: SkuId,
    /// 合格可重新入库数量（正数）。
    pub quantity: Quantity,
}

/// 采购退货出库输入（从公司仓可用库存扣减并写采购退货出库流水）。
pub struct PurchaseReturnOutLine {
    /// 采购退货单主键。
    pub purchase_return_order_id: String,
    /// 采购退货明细行主键。
    pub purchase_return_line_id: String,
    /// 出库仓库。
    pub warehouse_id: WarehouseId,
    /// 商品 SKU。
    pub sku_id: SkuId,
    /// 退货出库数量（正数）。
    pub quantity: Quantity,
}

/// 仓发补发出库：原子校验目标仓可用库存并扣减，写入 `WarehouseShipOut` 流水；库存不足直接阻断。
pub async fn post_warehouse_reship_line(
    db: &Database,
    executor: &mut dyn Executor,
    input: &WarehouseReshipLine,
    occurred_at: Instant,
    actor_id: &str,
) -> Result<()> {
    post_reship_with_store(&mut MongoInventoryStore(db), executor, input, occurred_at, actor_id).await
}

/// 销售退回入库：向目标仓原子增加现存与可用库存（无余额行时新建），写入 `SalesReturnIn` 流水。
pub async fn post_sales_return_in_line(
    db: &Database,
    executor: &mut dyn Executor,
    input: &SalesReturnInLine,
    occurred_at: Instant,
    actor_id: &str,
) -> Result<()> {
    post_sales_return_in_with_store(&mut MongoInventoryStore(db), executor, input, occurred_at, actor_id)
        .await
}

/// 采购退货出库：从目标仓可用库存原子扣减并写入 `PurchaseReturnOut` 流水；库存不足时阻断。
pub async fn post_purchase_return_out_line(
    db: &Database,
    executor: &mut dyn Executor,
    input: &PurchaseReturnOutLine,
    occurred_at: Instant,
    actor_id: &str,
) -> Result<()> {
    post_purchase_return_out_with_store(&mut MongoInventoryStore(db), executor, input, occurred_at, actor_id)
        .await
}

async fn post_reship_with_store(
    store: &mut impl InventoryWriteStore,
    executor: &mut dyn Executor,
    input: &WarehouseReshipLine,
    occurred_at: Instant,
    actor_id: &str,
) -> Result<()> {
    ensure_positive(input.quantity, "补发数量必须大于 0")?;
    let balance = store.balance(&input.warehouse_id, &input.sku_id, executor).await?.ok_or_else(|| {
        Error::BusinessLogicError("目标仓库无该商品可用库存，无法补发；请先处理库存或改走其他方式".into())
    })?;
    if !store.deduct_available(&balance, input.quantity, executor).await? {
        return Err(Error::BusinessLogicError(
            "目标仓库可用库存不足，无法补发；请先处理库存或改走其他方式".into(),
        ));
    }

    let movement = StockMovement::new(
        StockMovementId::new(next_id()),
        StockMovementData {
            warehouse_id: input.warehouse_id.clone(),
            sku_id: input.sku_id.clone(),
            movement_type: MovementType::WarehouseShipOut,
            direction: MovementDirection::Decrease,
            quantity: input.quantity,
            source_document_id: input.delivery_id.clone(),
            source_line_id: Some(input.delivery_line_id.clone()),
            reversal_of_movement_id: None,
            fact_no: next_id(),
            occurred_at,
            recorded_at: occurred_at,
            recorded_by: actor_id.to_string(),
            source_type: SourceType::Erp,
            source_reference: Some(input.return_case_no.clone()),
            reason_code: Some("RESHIP".to_string()),
            reason_text: Some(format!("履约异常补发（{}）", input.return_case_no)),
        },
    )?;
    store.movement(&movement, executor).await?;
    if !store.last_movement(&balance, &movement.base.id, executor).await? {
        return Err(Error::BusinessLogicError("库存余额行不存在".to_string()));
    }
    Ok(())
}

async fn post_sales_return_in_with_store(
    store: &mut impl InventoryWriteStore,
    executor: &mut dyn Executor,
    input: &SalesReturnInLine,
    occurred_at: Instant,
    actor_id: &str,
) -> Result<()> {
    ensure_positive(input.quantity, "入库数量必须大于 0")?;
    let balance_id = match store.balance(&input.warehouse_id, &input.sku_id, executor).await? {
        Some(existing) => {
            if !store.increase(&existing, input.quantity, executor).await? {
                return Err(Error::BusinessLogicError("库存余额行不存在".to_string()));
            }
            existing
        },
        None => {
            let new_id = StockBalanceId::new(next_id());
            let balance = StockBalance::new(
                new_id.clone(),
                StockBalanceData {
                    warehouse_id: input.warehouse_id.clone(),
                    sku_id: input.sku_id.clone(),
                    on_hand_quantity: input.quantity,
                    reserved_quantity: zero_quantity(),
                    available_quantity: input.quantity,
                    last_movement_id: None,
                },
            )?;
            store.create_balance(&balance, executor).await?;
            new_id.to_string()
        },
    };

    let movement = StockMovement::new(
        StockMovementId::new(next_id()),
        StockMovementData {
            warehouse_id: input.warehouse_id.clone(),
            sku_id: input.sku_id.clone(),
            movement_type: MovementType::SalesReturnIn,
            direction: MovementDirection::Increase,
            quantity: input.quantity,
            source_document_id: input.sales_return_case_id.clone(),
            source_line_id: Some(input.sales_return_line_id.clone()),
            reversal_of_movement_id: None,
            fact_no: next_id(),
            occurred_at,
            recorded_at: occurred_at,
            recorded_by: actor_id.to_string(),
            source_type: SourceType::Erp,
            source_reference: None,
            reason_code: None,
            reason_text: None,
        },
    )?;
    store.movement(&movement, executor).await?;
    if !store.last_movement(&balance_id, &movement.base.id, executor).await? {
        return Err(Error::BusinessLogicError("库存余额行不存在".to_string()));
    }
    Ok(())
}

async fn post_purchase_return_out_with_store(
    store: &mut impl InventoryWriteStore,
    executor: &mut dyn Executor,
    input: &PurchaseReturnOutLine,
    occurred_at: Instant,
    actor_id: &str,
) -> Result<()> {
    ensure_positive(input.quantity, "退货出库数量必须大于 0")?;
    let balance = store
        .balance(&input.warehouse_id, &input.sku_id, executor)
        .await?
        .ok_or_else(|| Error::BusinessLogicError("目标仓库库存余额不存在，无法执行采购退货出库".into()))?;
    if !store.deduct_available(&balance, input.quantity, executor).await? {
        return Err(Error::BusinessLogicError("目标仓库可用库存不足，无法执行采购退货出库".into()));
    }

    let movement = StockMovement::new(
        StockMovementId::new(next_id()),
        StockMovementData {
            warehouse_id: input.warehouse_id.clone(),
            sku_id: input.sku_id.clone(),
            movement_type: MovementType::PurchaseReturnOut,
            direction: MovementDirection::Decrease,
            quantity: input.quantity,
            source_document_id: input.purchase_return_order_id.clone(),
            source_line_id: Some(input.purchase_return_line_id.clone()),
            reversal_of_movement_id: None,
            fact_no: next_id(),
            occurred_at,
            recorded_at: occurred_at,
            recorded_by: actor_id.to_string(),
            source_type: SourceType::Erp,
            source_reference: None,
            reason_code: None,
            reason_text: None,
        },
    )?;
    store.movement(&movement, executor).await?;
    if !store.last_movement(&balance, &movement.base.id, executor).await? {
        return Err(Error::BusinessLogicError("库存余额行不存在".to_string()));
    }
    Ok(())
}

fn ensure_positive(quantity: Quantity, message: &str) -> Result<()> {
    if quantity.to_decimal() <= rust_decimal::Decimal::ZERO {
        return Err(Error::ValidationError(message.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use async_trait::async_trait;
    use persistence_core::ReadExecutor;

    use super::*;
    use crate::entity::inventory::reservation_shipment::ReservationFact;
    use crate::{StockReservation, StockReservationEntry};

    #[derive(Default)]
    struct StubStore {
        balance_id: Option<String>,
        deduct_ok: bool,
        increase_ok: bool,
        created_balance: Option<StockBalance>,
        movements: Vec<StockMovement>,
        last_movements: Vec<(String, String)>,
    }

    #[async_trait]
    impl InventoryWriteStore for StubStore {
        async fn balance(
            &mut self,
            _: &WarehouseId,
            _: &SkuId,
            _: &mut dyn Executor,
        ) -> Result<Option<String>> {
            Ok(self.balance_id.clone())
        }
        async fn increase(&mut self, _: &str, _: Quantity, _: &mut dyn Executor) -> Result<bool> {
            Ok(self.increase_ok)
        }
        async fn create_balance(&mut self, balance: &StockBalance, _: &mut dyn Executor) -> Result<()> {
            self.created_balance = Some(balance.clone());
            Ok(())
        }
        async fn movement(&mut self, movement: &StockMovement, _: &mut dyn Executor) -> Result<()> {
            self.movements.push(movement.clone());
            Ok(())
        }
        async fn last_movement(
            &mut self,
            balance_id: &str,
            movement_id: &str,
            _: &mut dyn Executor,
        ) -> Result<bool> {
            self.last_movements.push((balance_id.to_string(), movement_id.to_string()));
            Ok(true)
        }
        async fn create_reservation(&mut self, _: &StockReservation, _: &mut dyn Executor) -> Result<()> {
            Ok(())
        }
        async fn reserve(&mut self, _: &str, _: Quantity, _: &mut dyn Executor) -> Result<bool> {
            Ok(true)
        }
        async fn create_entry(&mut self, _: &StockReservationEntry, _: &mut dyn Executor) -> Result<()> {
            Ok(())
        }
        async fn find_reservation(
            &mut self,
            _: &str,
            _: &mut dyn Executor,
        ) -> Result<Option<ReservationFact>> {
            Ok(None)
        }
        async fn consume_reservation(&mut self, _: &str, _: Quantity, _: &mut dyn Executor) -> Result<bool> {
            Ok(true)
        }
        async fn release_reserved(&mut self, _: &str, _: Quantity, _: &mut dyn Executor) -> Result<bool> {
            Ok(true)
        }
        async fn deduct_available(&mut self, _: &str, _: Quantity, _: &mut dyn Executor) -> Result<bool> {
            Ok(self.deduct_ok)
        }
    }

    #[tokio::test]
    async fn warehouse_reship_blocks_when_stock_is_insufficient_and_posts_ship_out_when_available() {
        let input = WarehouseReshipLine {
            delivery_id: "del-reship-1".into(),
            delivery_line_id: "dl-reship-1".into(),
            return_case_no: "SR-1".into(),
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new("sku-1"),
            quantity: Quantity::from_str("2").unwrap(),
        };
        let mut ex = ReadExecutor::default();

        let mut missing = StubStore::default();
        assert!(
            post_reship_with_store(&mut missing, &mut ex, &input, Instant::now(), "wh-user").await.is_err()
        );

        let mut insufficient =
            StubStore { balance_id: Some("bal-1".into()), deduct_ok: false, ..Default::default() };
        let err = post_reship_with_store(&mut insufficient, &mut ex, &input, Instant::now(), "wh-user")
            .await
            .unwrap_err();
        assert!(err.to_string().contains("可用库存不足"));
        assert!(insufficient.movements.is_empty());

        let mut ok = StubStore { balance_id: Some("bal-1".into()), deduct_ok: true, ..Default::default() };
        post_reship_with_store(&mut ok, &mut ex, &input, Instant::now(), "wh-user").await.unwrap();
        assert_eq!(ok.movements.len(), 1);
        assert_eq!(ok.movements[0].movement_type, MovementType::WarehouseShipOut);
        assert_eq!(ok.movements[0].direction, MovementDirection::Decrease);
        assert_eq!(ok.movements[0].fact.reason_code.as_deref(), Some("RESHIP"));
    }

    #[tokio::test]
    async fn sales_return_in_creates_balance_if_missing_and_purchase_return_out_deducts() {
        let mut ex = ReadExecutor::default();
        let in_line = SalesReturnInLine {
            sales_return_case_id: "src-1".into(),
            sales_return_line_id: "srl-1".into(),
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new("sku-1"),
            quantity: Quantity::from_str("3").unwrap(),
        };
        let mut store = StubStore::default();
        post_sales_return_in_with_store(&mut store, &mut ex, &in_line, Instant::now(), "wh-user")
            .await
            .unwrap();
        assert!(store.created_balance.is_some());
        assert_eq!(store.movements[0].movement_type, MovementType::SalesReturnIn);
        assert_eq!(store.movements[0].direction, MovementDirection::Increase);

        let out_line = PurchaseReturnOutLine {
            purchase_return_order_id: "pro-1".into(),
            purchase_return_line_id: "prl-1".into(),
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new("sku-1"),
            quantity: Quantity::from_str("2").unwrap(),
        };
        let mut out_store =
            StubStore { balance_id: Some("bal-1".into()), deduct_ok: true, ..Default::default() };
        post_purchase_return_out_with_store(&mut out_store, &mut ex, &out_line, Instant::now(), "wh-user")
            .await
            .unwrap();
        assert_eq!(out_store.movements[0].movement_type, MovementType::PurchaseReturnOut);
        assert_eq!(out_store.movements[0].direction, MovementDirection::Decrease);
    }
}
