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
use crate::error::messages::returns::{
    REPLACEMENT_QUANTITY_NOT_POSITIVE, RETURN_ISSUE_QUANTITY_NOT_POSITIVE,
};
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

/// 销售退回公司仓验收结果入库输入（合格部分增加现存与可用库存；不合格部分进入隔离区 `defective_quantity`）。
pub struct SalesReturnInLine {
    /// 销售退货处理单主键。
    pub sales_return_case_id: String,
    /// 销售退货明细行主键。
    pub sales_return_line_id: String,
    /// 退入仓库。
    pub warehouse_id: WarehouseId,
    /// 商品 SKU。
    pub sku_id: SkuId,
    /// 合格可重新入库数量（>= 0；与 `unqualified_quantity` 之和须 > 0）。
    pub quantity: Quantity,
    /// 不合格进入隔离区的数量（>= 0；不增加 `available_quantity`）。
    pub unqualified_quantity: Quantity,
    /// 多包裹分批验收时的批次序号（首次传 `None` 或 `Some(1)`；二次起传 `Some(2..)` 避免唯一流水键冲突）。
    pub inspection_batch_seq: Option<u32>,
}

/// 采购退货出库输入（关联销售退货单时优先扣减不合格隔离区库存，余量再扣减可用库存并写采购退货出库流水）。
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
    /// 是否优先从不合格/退货隔离库存扣减（关联销售退货单时为 `true`）。
    pub prefer_defective_first: bool,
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
    ensure_positive(input.quantity, REPLACEMENT_QUANTITY_NOT_POSITIVE)?;
    let balance = store
        .balance(&input.warehouse_id, &input.sku_id, executor)
        .await?
        .ok_or_else(crate::error::messages::returns::warehouse_product_unavailable)?;
    if !store.deduct_available(&balance, input.quantity, executor).await? {
        return Err(crate::error::messages::returns::post_reship_with_store_warehouse_inventory_unavailable());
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
        return Err(crate::error::messages::shared::inventory_not_found());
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
    let zero = rust_decimal::Decimal::ZERO;
    let restock_dec = input.quantity.to_decimal();
    let defective_dec = input.unqualified_quantity.to_decimal();
    if restock_dec < zero || defective_dec < zero {
        return Err(crate::error::messages::returns::quantity_disallowed());
    }
    if restock_dec + defective_dec <= zero {
        return Err(crate::error::messages::returns::quantity_must_be_positive());
    }

    let balance_id = match store.balance(&input.warehouse_id, &input.sku_id, executor).await? {
        Some(existing) => {
            if restock_dec > zero && !store.increase(&existing, input.quantity, executor).await? {
                return Err(crate::error::messages::shared::inventory_not_found());
            }
            if defective_dec > zero
                && !store.increase_defective(&existing, input.unqualified_quantity, executor).await?
            {
                return Err(crate::error::messages::shared::inventory_not_found());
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
            )?
            .with_defective_quantity(input.unqualified_quantity)?;
            store.create_balance(&balance, executor).await?;
            new_id.to_string()
        },
    };

    let batch_seq = input.inspection_batch_seq.unwrap_or(1);
    let mut latest_movement_id: Option<String> = None;

    if restock_dec > zero {
        let source_line_id = if batch_seq <= 1 {
            input.sales_return_line_id.clone()
        } else {
            format!("{}:parcel-{}", input.sales_return_line_id, batch_seq)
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
                source_line_id: Some(source_line_id),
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
        latest_movement_id = Some(movement.base.id);
    }

    if defective_dec > zero {
        let source_line_id = if batch_seq <= 1 {
            format!("{}:defective", input.sales_return_line_id)
        } else {
            format!("{}:defective:parcel-{}", input.sales_return_line_id, batch_seq)
        };
        let movement = StockMovement::new(
            StockMovementId::new(next_id()),
            StockMovementData {
                warehouse_id: input.warehouse_id.clone(),
                sku_id: input.sku_id.clone(),
                movement_type: MovementType::SalesReturnIn,
                direction: MovementDirection::Increase,
                quantity: input.unqualified_quantity,
                source_document_id: input.sales_return_case_id.clone(),
                source_line_id: Some(source_line_id),
                reversal_of_movement_id: None,
                fact_no: next_id(),
                occurred_at,
                recorded_at: occurred_at,
                recorded_by: actor_id.to_string(),
                source_type: SourceType::Erp,
                source_reference: None,
                reason_code: Some("DEFECTIVE_QUARANTINE".to_string()),
                reason_text: Some("销售退货不合格入隔离区".to_string()),
            },
        )?;
        store.movement(&movement, executor).await?;
        latest_movement_id = Some(movement.base.id);
    }

    if let Some(movement_id) = latest_movement_id
        && !store.last_movement(&balance_id, &movement_id, executor).await?
    {
        return Err(crate::error::messages::shared::inventory_not_found());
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
    ensure_positive(input.quantity, RETURN_ISSUE_QUANTITY_NOT_POSITIVE)?;
    let zero = rust_decimal::Decimal::ZERO;
    let (balance, defective_available) = if input.prefer_defective_first {
        store
            .balance_defective(&input.warehouse_id, &input.sku_id, executor)
            .await?
            .ok_or_else(crate::error::messages::returns::warehouse_inventory_not_found)?
    } else {
        let id = store
            .balance(&input.warehouse_id, &input.sku_id, executor)
            .await?
            .ok_or_else(crate::error::messages::returns::warehouse_inventory_not_found)?;
        (id, zero_quantity())
    };

    let total_dec = input.quantity.to_decimal();
    let defective_take_dec = if input.prefer_defective_first && defective_available.to_decimal() > zero {
        total_dec.min(defective_available.to_decimal())
    } else {
        zero
    };
    let available_take_dec = total_dec - defective_take_dec;

    if defective_take_dec > zero {
        let defective_take = Quantity::try_from(defective_take_dec)?;
        if !store.deduct_defective(&balance, defective_take, executor).await? {
            return Err(crate::error::messages::returns::warehouse_inventory_blocked());
        }
    }
    if available_take_dec > zero {
        let available_take = Quantity::try_from(available_take_dec)?;
        if !store.deduct_available(&balance, available_take, executor).await? {
            return Err(crate::error::messages::returns::warehouse_inventory_unavailable());
        }
    }

    let (reason_code, reason_text) = if defective_take_dec > zero && available_take_dec > zero {
        (
            Some("MIXED_RETURN_OUT".to_string()),
            Some(format!(
                "采购退货出库（不合格隔离区 {defective_take_dec} + 可用库存 {available_take_dec}）"
            )),
        )
    } else if defective_take_dec > zero {
        (
            Some("DEFECTIVE_RETURN_OUT".to_string()),
            Some(format!("采购退货出库（不合格隔离区 {defective_take_dec}）")),
        )
    } else {
        (None, None)
    };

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
            reason_code,
            reason_text,
        },
    )?;
    store.movement(&movement, executor).await?;
    if !store.last_movement(&balance, &movement.base.id, executor).await? {
        return Err(crate::error::messages::shared::inventory_not_found());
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
        available: rust_decimal::Decimal,
        defective: rust_decimal::Decimal,
        deduct_ok: bool,
        increase_ok: bool,
        created_balance: Option<StockBalance>,
        increased_available: Vec<Quantity>,
        increased_defective: Vec<Quantity>,
        deducted_available: Vec<Quantity>,
        deducted_defective: Vec<Quantity>,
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
        async fn increase(&mut self, _: &str, quantity: Quantity, _: &mut dyn Executor) -> Result<bool> {
            if self.increase_ok {
                self.available += quantity.to_decimal();
                self.increased_available.push(quantity);
            }
            Ok(self.increase_ok)
        }
        async fn create_balance(&mut self, balance: &StockBalance, _: &mut dyn Executor) -> Result<()> {
            self.balance_id = Some(balance.base.id.clone());
            self.available = balance.available_quantity.to_decimal();
            self.defective = balance.defective_quantity.to_decimal();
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
        async fn deduct_available(
            &mut self,
            _: &str,
            quantity: Quantity,
            _: &mut dyn Executor,
        ) -> Result<bool> {
            if !self.deduct_ok {
                return Ok(false);
            }
            if self.available > rust_decimal::Decimal::ZERO || !self.deducted_available.is_empty() {
                if self.available < quantity.to_decimal() {
                    return Ok(false);
                }
                self.available -= quantity.to_decimal();
            }
            self.deducted_available.push(quantity);
            Ok(true)
        }
        async fn balance_defective(
            &mut self,
            _: &WarehouseId,
            _: &SkuId,
            _: &mut dyn Executor,
        ) -> Result<Option<(String, Quantity)>> {
            Ok(self
                .balance_id
                .clone()
                .map(|id| (id, Quantity::try_from(self.defective).unwrap_or_else(|_| zero_quantity()))))
        }
        async fn increase_defective(
            &mut self,
            _: &str,
            quantity: Quantity,
            _: &mut dyn Executor,
        ) -> Result<bool> {
            if self.increase_ok {
                self.defective += quantity.to_decimal();
                self.increased_defective.push(quantity);
            }
            Ok(self.increase_ok)
        }
        async fn deduct_defective(
            &mut self,
            _: &str,
            quantity: Quantity,
            _: &mut dyn Executor,
        ) -> Result<bool> {
            if self.defective < quantity.to_decimal() {
                return Ok(false);
            }
            self.defective -= quantity.to_decimal();
            self.deducted_defective.push(quantity);
            Ok(true)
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
            unqualified_quantity: zero_quantity(),
            inspection_batch_seq: None,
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
            prefer_defective_first: false,
        };
        let mut out_store =
            StubStore { balance_id: Some("bal-1".into()), deduct_ok: true, ..Default::default() };
        post_purchase_return_out_with_store(&mut out_store, &mut ex, &out_line, Instant::now(), "wh-user")
            .await
            .unwrap();
        assert_eq!(out_store.movements[0].movement_type, MovementType::PurchaseReturnOut);
        assert_eq!(out_store.movements[0].direction, MovementDirection::Decrease);
    }

    // 验证全量不合格退货入隔离区，再退供应商时仅扣减隔离区库存，不触发可用库存不足死锁，也不窃取良品库存。
    #[tokio::test]
    async fn unqualified_only_return_records_defective_bucket_and_supplier_return_deducts_defective_only() {
        let mut ex = ReadExecutor::default();
        let mut store = StubStore {
            balance_id: Some("bal-1".into()),
            available: rust_decimal::Decimal::ZERO,
            defective: rust_decimal::Decimal::ZERO,
            increase_ok: true,
            deduct_ok: true,
            ..Default::default()
        };

        let in_line = SalesReturnInLine {
            sales_return_case_id: "src-unq".into(),
            sales_return_line_id: "srl-unq".into(),
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new("sku-1"),
            quantity: zero_quantity(),
            unqualified_quantity: Quantity::from_str("5").unwrap(),
            inspection_batch_seq: Some(1),
        };
        post_sales_return_in_with_store(&mut store, &mut ex, &in_line, Instant::now(), "wh-user")
            .await
            .unwrap();
        assert_eq!(store.available, rust_decimal::Decimal::ZERO);
        assert_eq!(store.defective, rust_decimal::Decimal::from(5));
        assert_eq!(store.movements.len(), 1);
        assert_eq!(store.movements[0].source_line_id.as_deref(), Some("srl-unq:defective"));
        assert_eq!(store.movements[0].fact.reason_code.as_deref(), Some("DEFECTIVE_QUARANTINE"));

        // 即使可用库存为 0，关联售后单的采购退货出库仍从隔离区成功扣减 5 件
        let out_line = PurchaseReturnOutLine {
            purchase_return_order_id: "pro-unq".into(),
            purchase_return_line_id: "prl-unq".into(),
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new("sku-1"),
            quantity: Quantity::from_str("5").unwrap(),
            prefer_defective_first: true,
        };
        post_purchase_return_out_with_store(&mut store, &mut ex, &out_line, Instant::now(), "wh-user")
            .await
            .unwrap();
        assert_eq!(store.defective, rust_decimal::Decimal::ZERO);
        assert_eq!(store.available, rust_decimal::Decimal::ZERO);
        assert!(store.deducted_available.is_empty(), "全量次品退供应商不得扣减可用良品库存");
        assert_eq!(store.deducted_defective, vec![Quantity::from_str("5").unwrap()]);
        assert_eq!(store.movements.last().unwrap().fact.reason_code.as_deref(), Some("DEFECTIVE_RETURN_OUT"));
    }

    // 验证混合（良品 + 次品）退货入仓与退供应商出库：优先扣减次品隔离区，余量再扣减可用库存，且分批验收生成唯一流水行键。
    #[tokio::test]
    async fn mixed_restockable_and_defective_return_deducts_defective_first_then_available() {
        let mut ex = ReadExecutor::default();
        let mut store = StubStore {
            balance_id: Some("bal-mix".into()),
            available: rust_decimal::Decimal::from(10),
            defective: rust_decimal::Decimal::ZERO,
            increase_ok: true,
            deduct_ok: true,
            ..Default::default()
        };

        // 第 1 批退回：2 件合格可入库 + 3 件不合格入隔离区
        let parcel_1 = SalesReturnInLine {
            sales_return_case_id: "src-mix".into(),
            sales_return_line_id: "srl-mix".into(),
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new("sku-1"),
            quantity: Quantity::from_str("2").unwrap(),
            unqualified_quantity: Quantity::from_str("3").unwrap(),
            inspection_batch_seq: Some(1),
        };
        post_sales_return_in_with_store(&mut store, &mut ex, &parcel_1, Instant::now(), "wh-user")
            .await
            .unwrap();
        assert_eq!(store.available, rust_decimal::Decimal::from(12));
        assert_eq!(store.defective, rust_decimal::Decimal::from(3));
        assert_eq!(store.movements.len(), 2);
        assert_eq!(store.movements[0].source_line_id.as_deref(), Some("srl-mix"));
        assert_eq!(store.movements[1].source_line_id.as_deref(), Some("srl-mix:defective"));

        // 第 2 批分批退回：1 件不合格入隔离区（带 parcel-2 键不冲突）
        let parcel_2 = SalesReturnInLine {
            sales_return_case_id: "src-mix".into(),
            sales_return_line_id: "srl-mix".into(),
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new("sku-1"),
            quantity: zero_quantity(),
            unqualified_quantity: Quantity::from_str("1").unwrap(),
            inspection_batch_seq: Some(2),
        };
        post_sales_return_in_with_store(&mut store, &mut ex, &parcel_2, Instant::now(), "wh-user")
            .await
            .unwrap();
        assert_eq!(store.defective, rust_decimal::Decimal::from(4));
        assert_eq!(store.movements[2].source_line_id.as_deref(), Some("srl-mix:defective:parcel-2"));

        // 退供应商 6 件：应先扣 4 件次品隔离区，再扣 2 件可用库存（原 10 件良品毫发无损）
        let out_line = PurchaseReturnOutLine {
            purchase_return_order_id: "pro-mix".into(),
            purchase_return_line_id: "prl-mix".into(),
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new("sku-1"),
            quantity: Quantity::from_str("6").unwrap(),
            prefer_defective_first: true,
        };
        post_purchase_return_out_with_store(&mut store, &mut ex, &out_line, Instant::now(), "wh-user")
            .await
            .unwrap();
        assert_eq!(store.defective, rust_decimal::Decimal::ZERO);
        assert_eq!(store.available, rust_decimal::Decimal::from(10));
        assert_eq!(store.deducted_defective, vec![Quantity::from_str("4").unwrap()]);
        assert_eq!(store.deducted_available, vec![Quantity::from_str("2").unwrap()]);
        assert_eq!(store.movements.last().unwrap().fact.reason_code.as_deref(), Some("MIXED_RETURN_OUT"));
    }
}
