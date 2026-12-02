//! 履约入库的库存余额、流水与销售预占写入；复用调用方唯一执行器。
pub mod delivery;

use async_trait::async_trait;
use erp_core::common::source::SourceType;
use erp_core::common::time::Instant;
use erp_core::ids::{
    PurchaseLineSalesAllocationId, PurchaseReceiptLineId, SalesOrderLineId, SkuId, StockBalanceId,
    StockMovementId, StockReservationEntryId, StockReservationId, WarehouseId,
};
use erp_core::money::Quantity;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::entity::inventory::reservation_shipment::ReservationFact;
use crate::entity::inventory::zero_quantity;
use crate::repository::prelude::*;
use crate::{
    InventoryExt, MovementDirection, MovementType, ReservationEntryType, ReservationStatus, Result,
    StockBalance, StockBalanceData, StockMovement, StockMovementData, StockReservation, StockReservationData,
    StockReservationEntry, StockReservationEntryData, StockReservationSourceType,
};
/// 收货与仓发共用的库存写入仓储边界；事实构造与数量规则由库存服务唯一持有。
#[async_trait]
pub(crate) trait InventoryWriteStore: Send {
    // 按仓库与 SKU 查找未删除余额主键。
    // 命中时返回余额主键；不存在时返回 `None`。
    // `warehouse` 为仓库，`sku` 为 SKU，沿用调用方执行器 `ex`。
    // 查询失败时返回对应错误。
    async fn balance(
        &mut self,
        warehouse: &WarehouseId,
        sku: &SkuId,
        ex: &mut dyn Executor,
    ) -> Result<Option<String>>;

    // 原子增加账面现存与可用量。
    // 命中并增加时返回 `true`；余额行不存在时返回 `false`。
    // `id` 为余额主键，`quantity` 为增加数量，沿用调用方执行器 `ex`。
    // 传播写入错误。
    async fn increase(&mut self, id: &str, quantity: Quantity, ex: &mut dyn Executor) -> Result<bool>;

    // 插入新的库存余额。
    // `balance` 为已构造的余额；沿用调用方执行器 `ex`。
    // 传播写入错误。
    async fn create_balance(&mut self, balance: &StockBalance, ex: &mut dyn Executor) -> Result<()>;

    // 插入库存流水。
    // `movement` 为已构造的流水；沿用调用方执行器 `ex`。
    // 传播写入错误。
    async fn movement(&mut self, movement: &StockMovement, ex: &mut dyn Executor) -> Result<()>;

    // 把余额的最后流水登记为指定流水。
    // 命中并更新时返回 `true`；余额行不存在时返回 `false`。
    // `balance_id` 为余额主键，`movement_id` 为流水主键，沿用调用方执行器 `ex`。
    // 传播写入错误。
    async fn last_movement(
        &mut self,
        balance_id: &str,
        movement_id: &str,
        ex: &mut dyn Executor,
    ) -> Result<bool>;

    // 插入库存预占。
    // `reservation` 为已构造的预占；沿用调用方执行器 `ex`。
    // 传播写入错误。
    async fn create_reservation(
        &mut self,
        reservation: &StockReservation,
        ex: &mut dyn Executor,
    ) -> Result<()>;

    // 原子预占可用量。
    // 可用量充足且命中时返回 `true`；不足或余额不存在时返回 `false`。
    // `id` 为余额主键，`quantity` 为预占数量，沿用调用方执行器 `ex`。
    // 传播写入错误。
    async fn reserve(&mut self, id: &str, quantity: Quantity, ex: &mut dyn Executor) -> Result<bool>;

    // 插入预占流水。
    // `entry` 为已构造的预占流水；沿用调用方执行器 `ex`。
    // 传播写入错误。
    async fn create_entry(&mut self, entry: &StockReservationEntry, ex: &mut dyn Executor) -> Result<()>;

    // 按主键读取预占消费事实。
    // 命中时返回预占事实；不存在时返回 `None`。
    // `id` 为预占主键；沿用调用方执行器 `ex`。
    // 查询失败时返回对应错误。
    async fn find_reservation(&mut self, id: &str, ex: &mut dyn Executor) -> Result<Option<ReservationFact>>;

    // 原子消耗预占。
    // 预占充足且状态可操作时返回 `true`；否则返回 `false` 且不改文档。
    // `id` 为预占主键，`quantity` 为消耗数量，沿用调用方执行器 `ex`。
    // 传播写入错误。
    async fn consume_reservation(
        &mut self,
        id: &str,
        quantity: Quantity,
        ex: &mut dyn Executor,
    ) -> Result<bool>;

    // 原子释放余额上的预占。
    // 预占充足且命中时返回 `true`；不足或余额不存在时返回 `false`。
    // `id` 为余额主键，`quantity` 为释放数量，沿用调用方执行器 `ex`。
    // 传播写入错误。
    async fn release_reserved(&mut self, id: &str, quantity: Quantity, ex: &mut dyn Executor)
    -> Result<bool>;

    // 原子扣减账面现存与可用量。
    // 可用量充足且命中时返回 `true`；不足或余额不存在时返回 `false`。
    // `id` 为余额主键，`quantity` 为扣减数量，沿用调用方执行器 `ex`。
    // 传播写入错误。
    async fn deduct_available(&mut self, id: &str, quantity: Quantity, ex: &mut dyn Executor)
    -> Result<bool>;

    // 按仓库与 SKU 读取未删除余额主键与不合格隔离数量。
    async fn balance_defective(
        &mut self,
        warehouse: &WarehouseId,
        sku: &SkuId,
        ex: &mut dyn Executor,
    ) -> Result<Option<(String, Quantity)>>;

    // 原子增加不合格/退货隔离库存数量（不影响可用量）。
    async fn increase_defective(
        &mut self,
        id: &str,
        quantity: Quantity,
        ex: &mut dyn Executor,
    ) -> Result<bool>;

    // 原子扣减不合格/退货隔离库存数量。
    async fn deduct_defective(&mut self, id: &str, quantity: Quantity, ex: &mut dyn Executor)
    -> Result<bool>;
}

pub(crate) struct MongoInventoryStore<'a>(pub(crate) &'a Database);

#[async_trait]
impl InventoryWriteStore for MongoInventoryStore<'_> {
    async fn balance(
        &mut self,
        warehouse: &WarehouseId,
        sku: &SkuId,
        ex: &mut dyn Executor,
    ) -> Result<Option<String>> {
        Ok(self
            .0
            .stock_balances()
            .find_by_dimensions(warehouse, sku, ex)
            .await?
            .map(|balance| balance.base.id))
    }
    async fn increase(&mut self, id: &str, quantity: Quantity, ex: &mut dyn Executor) -> Result<bool> {
        Ok(self.0.stock_balances().increase_on_hand(id, quantity, ex).await?)
    }
    async fn create_balance(&mut self, balance: &StockBalance, ex: &mut dyn Executor) -> Result<()> {
        self.0.stock_balances().create(balance, ex).await?;
        Ok(())
    }
    async fn movement(&mut self, movement: &StockMovement, ex: &mut dyn Executor) -> Result<()> {
        self.0.stock_movements().create(movement, ex).await?;
        Ok(())
    }
    async fn last_movement(
        &mut self,
        balance_id: &str,
        movement_id: &str,
        ex: &mut dyn Executor,
    ) -> Result<bool> {
        Ok(self.0.stock_balances().apply_last_movement(balance_id, movement_id, ex).await?)
    }
    async fn create_reservation(
        &mut self,
        reservation: &StockReservation,
        ex: &mut dyn Executor,
    ) -> Result<()> {
        self.0.stock_reservations().create(reservation, ex).await?;
        Ok(())
    }
    async fn reserve(&mut self, id: &str, quantity: Quantity, ex: &mut dyn Executor) -> Result<bool> {
        Ok(self.0.stock_balances().reserve_quantity(id, quantity, ex).await?)
    }
    async fn create_entry(&mut self, entry: &StockReservationEntry, ex: &mut dyn Executor) -> Result<()> {
        self.0.stock_reservation_entries().create(entry, ex).await?;
        Ok(())
    }
    async fn find_reservation(&mut self, id: &str, ex: &mut dyn Executor) -> Result<Option<ReservationFact>> {
        Ok(self.0.stock_reservations().find_by_id(id, ex).await?.map(|reservation| ReservationFact {
            id: reservation.base.id,
            sales_order_line_id: reservation.sales_order_line_id,
            reserved_quantity: reservation.reserved_quantity,
            warehouse_id: reservation.warehouse_id,
            sku_id: reservation.sku_id,
        }))
    }
    async fn consume_reservation(
        &mut self,
        id: &str,
        quantity: Quantity,
        ex: &mut dyn Executor,
    ) -> Result<bool> {
        Ok(self.0.stock_reservations().consume_quantity(id, quantity, ex).await?)
    }
    async fn release_reserved(
        &mut self,
        id: &str,
        quantity: Quantity,
        ex: &mut dyn Executor,
    ) -> Result<bool> {
        Ok(self.0.stock_balances().release_reserved(id, quantity, ex).await?)
    }
    async fn deduct_available(
        &mut self,
        id: &str,
        quantity: Quantity,
        ex: &mut dyn Executor,
    ) -> Result<bool> {
        Ok(self.0.stock_balances().deduct_available(id, quantity, ex).await?)
    }
    async fn balance_defective(
        &mut self,
        warehouse: &WarehouseId,
        sku: &SkuId,
        ex: &mut dyn Executor,
    ) -> Result<Option<(String, Quantity)>> {
        Ok(self
            .0
            .stock_balances()
            .find_by_dimensions(warehouse, sku, ex)
            .await?
            .map(|balance| (balance.base.id, balance.defective_quantity)))
    }
    async fn increase_defective(
        &mut self,
        id: &str,
        quantity: Quantity,
        ex: &mut dyn Executor,
    ) -> Result<bool> {
        Ok(self.0.stock_balances().increase_defective(id, quantity, ex).await?)
    }
    async fn deduct_defective(
        &mut self,
        id: &str,
        quantity: Quantity,
        ex: &mut dyn Executor,
    ) -> Result<bool> {
        Ok(self.0.stock_balances().deduct_defective(id, quantity, ex).await?)
    }
}
/// 入库库存增加所需的消费事实；不携带履约或采购实体。
pub struct ReceiptStockFact<'a> {
    /// 入库仓。
    pub warehouse_id: &'a WarehouseId,
    /// 实物 SKU。
    pub sku_id: &'a SkuId,
    /// 本行合格数量。
    pub quantity: Quantity,
    /// 入库单身份。
    pub receipt_id: &'a str,
    /// 入库行身份。
    pub receipt_line_id: &'a str,
}

/// 在调用方事务内按余额、库存流水、最后流水顺序入账；失败立即返回根事务。
/// 返回入账后的余额主键。
/// `db` 为库存数据库；`executor` 为调用方事务执行器，不得另开事务。
/// `fact` 为本行合格入库事实；`occurred_at` 为业务发生时间，同时作为记录时间。
/// `actor_id` 为记录人身份。
/// 余额不存在却无法增加、最后流水未命中时返回 `Error::BusinessLogicError`。数量、来源或流水构造不合法时返回 `Error::Logic`。仓储写入失败时返回对应错误。
pub async fn post_receipt_stock(
    db: &Database,
    executor: &mut dyn Executor,
    fact: ReceiptStockFact<'_>,
    occurred_at: Instant,
    actor_id: &str,
) -> Result<String> {
    post_receipt_stock_with_store(&mut MongoInventoryStore(db), executor, fact, occurred_at, actor_id).await
}

// 实际入库过账算法；库存仓储和失败注入替身均从此入口执行。
async fn post_receipt_stock_with_store(
    store: &mut impl InventoryWriteStore,
    executor: &mut dyn Executor,
    fact: ReceiptStockFact<'_>,
    occurred_at: Instant,
    actor_id: &str,
) -> Result<String> {
    let balance_id =
        ensure_or_create_balance(store, executor, fact.warehouse_id, fact.sku_id, fact.quantity).await?;

    let movement = StockMovement::new(
        StockMovementId::new(next_id()),
        StockMovementData {
            warehouse_id: fact.warehouse_id.clone(),
            sku_id: fact.sku_id.clone(),
            movement_type: MovementType::PurchaseReceiptIn,
            direction: MovementDirection::Increase,
            quantity: fact.quantity,
            source_document_id: fact.receipt_id.to_string(),
            source_line_id: Some(fact.receipt_line_id.to_string()),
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

    // 余额记录最后流水（台账「最后变动」列），与数量增减同事务
    if !store.last_movement(&balance_id, &movement.base.id, executor).await? {
        return Err(crate::error::messages::shared::inventory_not_found());
    }
    Ok(balance_id)
}
// 建立/更新库存余额并返回余额主键（位于调用方事务内）。
// `store` 为库存写入仓储边界；沿用调用方当前事务的执行器 `session`。
// `warehouse_id` 为仓库；`sku_id` 为 SKU。
// `quantity` 为本次入库数量。
// 余额写入失败时返回错误。
async fn ensure_or_create_balance(
    store: &mut impl InventoryWriteStore,
    session: &mut dyn Executor,
    warehouse_id: &erp_core::ids::WarehouseId,
    sku_id: &erp_core::ids::SkuId,
    quantity: erp_core::money::Quantity,
) -> Result<String> {
    if let Some(balance_id) = store.balance(warehouse_id, sku_id, session).await? {
        if !store.increase(&balance_id, quantity, session).await? {
            return Err(crate::error::messages::shared::inventory_not_found());
        }
        return Ok(balance_id);
    }

    let balance = StockBalance::new(
        StockBalanceId::new(next_id()),
        StockBalanceData {
            warehouse_id: warehouse_id.clone(),
            sku_id: sku_id.clone(),
            on_hand_quantity: quantity,
            reserved_quantity: zero_quantity(),
            available_quantity: quantity,
            last_movement_id: None,
        },
    )?;
    store.create_balance(&balance, session).await?;
    Ok(balance.base.id)
}
/// 采购收货单行的一条分配对应的库存预占消费事实。
pub struct ReceiptReservationFact<'a> {
    /// 入库仓。
    pub warehouse_id: &'a WarehouseId,
    /// 实物 SKU。
    pub sku_id: &'a SkuId,
    /// 归属稳定销售行。
    pub sales_order_line_id: SalesOrderLineId,
    /// 采购销售分配身份。
    pub allocation_id: PurchaseLineSalesAllocationId,
    /// 入库行身份。
    pub receipt_line_id: PurchaseReceiptLineId,
    /// 入库单身份。
    pub receipt_id: &'a str,
    /// 当前余额身份。
    pub balance_id: &'a str,
    /// 本分配预占数量。
    pub quantity: Quantity,
}
/// 逐条建立库存预占、冻结可用量、写预占分录；不预检下一条分配。
/// 预占、余额冻结和建立分录都写入完成。
/// `db` 为库存数据库；`executor` 为调用方事务执行器，不得另开事务。
/// `fact` 为一条采购分配对应的预占事实。
/// 可用量不足或余额不存在时返回 `Error::BusinessLogicError`。预占或分录构造不合法时返回 `Error::Logic`。仓储写入失败时返回对应错误。
pub async fn establish_receipt_reservation(
    db: &Database,
    executor: &mut dyn Executor,
    fact: ReceiptReservationFact<'_>,
) -> Result<()> {
    establish_receipt_reservation_with_store(&mut MongoInventoryStore(db), executor, fact).await
}

// 实际预占建立算法；库存仓储和失败注入替身均从此入口执行。
async fn establish_receipt_reservation_with_store(
    store: &mut impl InventoryWriteStore,
    executor: &mut dyn Executor,
    fact: ReceiptReservationFact<'_>,
) -> Result<()> {
    let reservation = StockReservation::new(
        StockReservationId::new(next_id()),
        StockReservationData {
            warehouse_id: fact.warehouse_id.clone(),
            sku_id: fact.sku_id.clone(),
            sales_order_line_id: fact.sales_order_line_id,
            source_type: StockReservationSourceType::PurchaseReceipt,
            purchase_line_sales_allocation_id: Some(fact.allocation_id),
            source_receipt_line_id: Some(fact.receipt_line_id),
            source_allocation_id: None,
            reserved_quantity: fact.quantity,
            consumed_quantity: zero_quantity(),
            released_quantity: zero_quantity(),
            status: ReservationStatus::Active,
        },
    )?;
    store.create_reservation(&reservation, executor).await?;

    if !store.reserve(fact.balance_id, fact.quantity, executor).await? {
        return Err(crate::error::messages::fulfillment::inventory_unavailable());
    }

    let entry = StockReservationEntry::new(
        StockReservationEntryId::new(next_id()),
        StockReservationEntryData {
            reservation_id: reservation.base.id.into(),
            entry_type: ReservationEntryType::Establish,
            quantity: fact.quantity,
            source_document_id: fact.receipt_id.to_string(),
        },
    )?;
    store.create_entry(&entry, executor).await?;
    Ok(())
}

#[cfg(test)]
mod receipt_store_tests {
    use std::str::FromStr;

    use persistence_core::ReadExecutor;

    use super::*;
    use crate::Error;
    struct RecordingStore {
        calls: Vec<&'static str>,
        executor: usize,
        existing: bool,
        fail_at: Option<&'static str>,
        false_at: Option<&'static str>,
        balance: Option<StockBalance>,
        movement: Option<StockMovement>,
        reservation: Option<StockReservation>,
        entry: Option<StockReservationEntry>,
    }
    impl RecordingStore {
        fn new(ex: &mut ReadExecutor, existing: bool) -> Self {
            Self {
                calls: vec![],
                executor: ex as *mut ReadExecutor as usize,
                existing,
                fail_at: None,
                false_at: None,
                balance: None,
                movement: None,
                reservation: None,
                entry: None,
            }
        }
        fn visit(&mut self, call: &'static str, ex: &mut dyn Executor) -> Result<()> {
            assert_eq!(ex as *mut dyn Executor as *mut () as usize, self.executor);
            self.calls.push(call);
            if self.fail_at == Some(call) {
                return Err(Error::ConflictError("原库存仓储冲突".into()));
            }
            Ok(())
        }
        fn balance_id(&self) -> &str {
            self.balance.as_ref().map(|balance| balance.base.id.as_str()).unwrap_or("balance-1")
        }
    }
    #[async_trait]
    impl InventoryWriteStore for RecordingStore {
        async fn balance(
            &mut self,
            warehouse: &WarehouseId,
            sku: &SkuId,
            ex: &mut dyn Executor,
        ) -> Result<Option<String>> {
            self.visit("balance", ex)?;
            assert_eq!(warehouse.as_ref(), "warehouse-1");
            assert_eq!(sku.as_ref(), "sku-1");
            Ok(self.existing.then(|| "balance-1".into()))
        }
        async fn increase(&mut self, id: &str, quantity: Quantity, ex: &mut dyn Executor) -> Result<bool> {
            self.visit("increase", ex)?;
            assert_eq!(id, "balance-1");
            assert_eq!(quantity, q("2"));
            Ok(self.false_at != Some("increase"))
        }
        async fn create_balance(&mut self, balance: &StockBalance, ex: &mut dyn Executor) -> Result<()> {
            self.visit("create_balance", ex)?;
            self.balance = Some(balance.clone());
            Ok(())
        }
        async fn movement(&mut self, movement: &StockMovement, ex: &mut dyn Executor) -> Result<()> {
            self.visit("movement", ex)?;
            self.movement = Some(movement.clone());
            Ok(())
        }
        async fn last_movement(
            &mut self,
            balance_id: &str,
            movement_id: &str,
            ex: &mut dyn Executor,
        ) -> Result<bool> {
            self.visit("lastmovement", ex)?;
            assert_eq!(balance_id, self.balance_id());
            assert_eq!(movement_id, self.movement.as_ref().unwrap().base.id);
            Ok(self.false_at != Some("lastmovement"))
        }
        async fn create_reservation(
            &mut self,
            reservation: &StockReservation,
            ex: &mut dyn Executor,
        ) -> Result<()> {
            self.visit("reservation", ex)?;
            self.reservation = Some(reservation.clone());
            Ok(())
        }
        async fn reserve(&mut self, id: &str, quantity: Quantity, ex: &mut dyn Executor) -> Result<bool> {
            self.visit("reserve", ex)?;
            assert_eq!(id, self.balance_id());
            assert_eq!(quantity, q("2"));
            Ok(self.false_at != Some("reserve"))
        }
        async fn create_entry(&mut self, entry: &StockReservationEntry, ex: &mut dyn Executor) -> Result<()> {
            self.visit("entry", ex)?;
            self.entry = Some(entry.clone());
            Ok(())
        }
        async fn find_reservation(
            &mut self,
            _id: &str,
            ex: &mut dyn Executor,
        ) -> Result<Option<ReservationFact>> {
            self.visit("find_reservation", ex)?;
            Ok(None)
        }
        async fn consume_reservation(
            &mut self,
            _id: &str,
            _quantity: Quantity,
            ex: &mut dyn Executor,
        ) -> Result<bool> {
            self.visit("consume_reservation", ex)?;
            Ok(false)
        }
        async fn release_reserved(
            &mut self,
            _id: &str,
            _quantity: Quantity,
            ex: &mut dyn Executor,
        ) -> Result<bool> {
            self.visit("release_reserved", ex)?;
            Ok(false)
        }
        async fn deduct_available(
            &mut self,
            _id: &str,
            _quantity: Quantity,
            ex: &mut dyn Executor,
        ) -> Result<bool> {
            self.visit("deduct_available", ex)?;
            Ok(false)
        }
        async fn balance_defective(
            &mut self,
            _warehouse: &WarehouseId,
            _sku: &SkuId,
            ex: &mut dyn Executor,
        ) -> Result<Option<(String, Quantity)>> {
            self.visit("balance_defective", ex)?;
            Ok(None)
        }
        async fn increase_defective(
            &mut self,
            _id: &str,
            _quantity: Quantity,
            ex: &mut dyn Executor,
        ) -> Result<bool> {
            self.visit("increase_defective", ex)?;
            Ok(false)
        }
        async fn deduct_defective(
            &mut self,
            _id: &str,
            _quantity: Quantity,
            ex: &mut dyn Executor,
        ) -> Result<bool> {
            self.visit("deduct_defective", ex)?;
            Ok(false)
        }
    }
    fn q(value: &str) -> Quantity {
        Quantity::from_str(value).unwrap()
    }
    fn order(existing: bool) -> [&'static str; 7] {
        [
            "balance",
            if existing { "increase" } else { "create_balance" },
            "movement",
            "lastmovement",
            "reservation",
            "reserve",
            "entry",
        ]
    }
    async fn apply(store: &mut RecordingStore, ex: &mut dyn Executor) -> Result<()> {
        let warehouse = WarehouseId::new("warehouse-1");
        let sku = SkuId::new("sku-1");
        let balance_id = post_receipt_stock_with_store(
            store,
            ex,
            ReceiptStockFact {
                warehouse_id: &warehouse,
                sku_id: &sku,
                quantity: q("2"),
                receipt_id: "receipt-1",
                receipt_line_id: "receipt-line-1",
            },
            Instant::from_unix_secs(12345),
            "actor-1",
        )
        .await?;

        establish_receipt_reservation_with_store(
            store,
            ex,
            ReceiptReservationFact {
                warehouse_id: &warehouse,
                sku_id: &sku,
                sales_order_line_id: SalesOrderLineId::new("sales-line-1"),
                allocation_id: PurchaseLineSalesAllocationId::new("allocation-1"),
                receipt_line_id: PurchaseReceiptLineId::new("receipt-line-1"),
                receipt_id: "receipt-1",
                balance_id: &balance_id,
                quantity: q("2"),
            },
        )
        .await
    }
    // 验证新建和已有余额均使用生产构造器，冻结相同库存来源、数量、时间与预占引用。
    #[tokio::test]
    async fn receipt_existing_and_new_balance_preserve_stock_and_reservation_facts() {
        for existing in [false, true] {
            let mut ex = ReadExecutor::default();
            let mut store = RecordingStore::new(&mut ex, existing);
            apply(&mut store, &mut ex).await.unwrap();
            assert_eq!(store.calls, order(existing));
            if let Some(balance) = store.balance.as_ref() {
                assert_eq!(balance.on_hand_quantity, q("2"));
                assert_eq!(balance.available_quantity, q("2"));
                assert_eq!(balance.reserved_quantity, q("0"));
                assert!(balance.last_movement_id.is_none());
            }

            let movement = store.movement.unwrap();
            assert_eq!(movement.source_document_id, "receipt-1");
            assert_eq!(movement.source_line_id.as_deref(), Some("receipt-line-1"));
            assert_eq!(movement.movement_type, MovementType::PurchaseReceiptIn);
            assert_eq!(movement.direction, MovementDirection::Increase);
            assert_eq!(movement.quantity, q("2"));
            assert_eq!(movement.fact.occurred_at, Instant::from_unix_secs(12345));
            assert_eq!(movement.fact.recorded_at, movement.fact.occurred_at);
            assert_eq!(movement.fact.recorded_by, "actor-1");
            assert_eq!(movement.fact.source_type, SourceType::Erp);
            assert!(movement.reversal_of_movement_id.is_none());
            assert!(!movement.base.id.is_empty());
            assert!(!movement.fact.fact_no.is_empty());

            let reservation = store.reservation.unwrap();
            assert_eq!(reservation.sales_order_line_id.as_ref(), "sales-line-1");
            assert_eq!(
                reservation.purchase_line_sales_allocation_id.as_ref().unwrap().as_ref(),
                "allocation-1"
            );
            assert_eq!(reservation.source_receipt_line_id.as_ref().unwrap().as_ref(), "receipt-line-1");
            assert_eq!(reservation.source_type, StockReservationSourceType::PurchaseReceipt);
            assert_eq!(reservation.reserved_quantity, q("2"));
            assert_eq!(reservation.consumed_quantity, q("0"));
            assert_eq!(reservation.released_quantity, q("0"));
            assert_eq!(reservation.status, ReservationStatus::Active);

            let entry = store.entry.unwrap();
            assert_eq!(entry.reservation_id.as_ref(), reservation.base.id);
            assert_eq!(entry.entry_type, ReservationEntryType::Establish);
            assert_eq!(entry.quantity, q("2"));
            assert_eq!(entry.source_document_id, "receipt-1");
            assert_ne!(entry.base.id, reservation.base.id);
        }
    }
    // 验证逐个注入真实仓储读写失败，保留原错并停止后续库存写入。
    #[tokio::test]
    async fn receipt_store_failures_stop_all_later_writes() {
        for existing in [false, true] {
            let expected = order(existing);
            for (index, call) in expected.iter().enumerate() {
                let mut ex = ReadExecutor::default();
                let mut store = RecordingStore::new(&mut ex, existing);
                store.fail_at = Some(call);
                assert!(
                    matches!(apply(&mut store,&mut ex).await,Err(Error::ConflictError(message)) if message=="原库存仓储冲突")
                );
                assert_eq!(store.calls, expected[..=index]);
            }
        }
    }
    // 验证条件写入false必须保持旧错误分类和文案，不执行后续库存事实写入。
    #[tokio::test]
    async fn receipt_conditional_write_failures_keep_original_messages() {
        for (call, message) in [
            ("increase", "库存余额行不存在"),
            ("lastmovement", "库存余额行不存在"),
            ("reserve", "可用库存不足，无法建立销售预占"),
        ] {
            let mut ex = ReadExecutor::default();
            let mut store = RecordingStore::new(&mut ex, true);
            store.false_at = Some(call);
            assert!(
                matches!(apply(&mut store,&mut ex).await,Err(Error::BusinessLogicError(found)) if found==message)
            );
            let expected = order(true);
            let index = expected.iter().position(|step| *step == call).unwrap();
            assert_eq!(store.calls, expected[..=index]);
        }
    }
}
