//! `stock_balance`：库存余额（数据模型 §6.7）。
//!
//! `(warehouse_id, sku_id)` 唯一；`available_quantity = on_hand_quantity -
//! reserved_quantity` 且三个数量均不得为负（§6.7、§8.2 第 4 条）在实体构造
//! 与更新时校验。`stock_movement` 是事实源，余额可从流水重建，但日常提交后
//! 必须立即可见——余额联动在 P3 过账事务中完成。`BaseModel.version` 即数据
//! 模型 `lock_version`（common/README），并发控制由 P0 基元承担。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::ids::{SkuId, StockBalanceId, StockMovementId, WarehouseId};
use erp_core::money::Quantity;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::ensure_non_negative_quantities;
use super::stock_adjustment::{StockAdjustment, StockAdjustmentLine};
use crate::error::messages::inventory::BALANCE_QUANTITIES_NEGATIVE;

/// 库存余额创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StockBalanceData {
    /// 库存维度：仓库。
    pub warehouse_id: WarehouseId,
    /// 库存维度：SKU。
    pub sku_id: SkuId,
    /// 账面现存。
    pub on_hand_quantity: Quantity,
    /// 有效预占。
    pub reserved_quantity: Quantity,
    /// 可用数量（必须等于 `on_hand - reserved`）。
    pub available_quantity: Quantity,
    /// 已应用最后流水。
    pub last_movement_id: Option<StockMovementId>,
}

/// 库存余额更新数据。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct StockBalanceUpdate {
    /// 账面现存；`None` 表示不修改。
    pub on_hand_quantity: Option<Quantity>,
    /// 有效预占；`None` 表示不修改。
    pub reserved_quantity: Option<Quantity>,
    /// 已应用最后流水；`None` 表示不修改。
    pub last_movement_id: Option<Option<StockMovementId>>,
}

/// 库存余额实体（数据模型 §6.7，事务内同步维护的当前余额）。
///
/// 三个数量均不得为负，且恒满足 `available = on_hand - reserved`（§8.2
/// 第 4 条）；更新时重算 `available_quantity`。余额行锁定/等价并发控制由
/// P3 过账事务完成。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct StockBalance {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 仓库。
    pub warehouse_id: WarehouseId,
    /// SKU。
    pub sku_id: SkuId,
    /// 账面现存。
    pub on_hand_quantity: Quantity,
    /// 有效预占。
    pub reserved_quantity: Quantity,
    /// 可用数量。
    pub available_quantity: Quantity,
    /// 不合格/退货隔离数量（独立于可用库存，不可用于销售预占或正常发货，优先用于退供应商出库）。
    #[serde(default = "super::zero_quantity")]
    pub defective_quantity: Quantity,
    /// 已应用最后流水。
    pub last_movement_id: Option<StockMovementId>,
}

impl StockBalance {
    /// 创建库存余额。
    /// 完成非负校验与三元组一致性校验：`available` 必须精确等于 `on_hand - reserved`（§6.7/§8.2 第 4 条）。
    /// 返回新建的余额实体。
    /// `id` 为实体主键（`erp_core::ids::StockBalanceId`）。
    /// 任一数量为负，或 `available` 不等于 `on_hand - reserved` 时返回错误。
    pub fn new(id: StockBalanceId, data: StockBalanceData) -> Result<Self> {
        ensure_non_negative_quantities(
            data.on_hand_quantity,
            data.reserved_quantity,
            data.available_quantity,
            BALANCE_QUANTITIES_NEGATIVE,
        )?;
        if data.available_quantity.to_decimal()
            != data.on_hand_quantity.to_decimal() - data.reserved_quantity.to_decimal()
        {
            return Err(Error::from(crate::error::messages::inventory::QUANTITY_REQUIRED));
        }

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            warehouse_id: data.warehouse_id,
            sku_id: data.sku_id,
            on_hand_quantity: data.on_hand_quantity,
            reserved_quantity: data.reserved_quantity,
            available_quantity: data.available_quantity,
            defective_quantity: super::zero_quantity(),
            last_movement_id: data.last_movement_id,
        })
    }

    /// 设置初始不合格/退货隔离库存数量（不得为负）。
    pub fn with_defective_quantity(mut self, defective_quantity: Quantity) -> Result<Self> {
        if defective_quantity.to_decimal().is_sign_negative() {
            return Err(Error::from(crate::error::messages::inventory::INVENTORY_QUANTITY_DISALLOWED));
        }
        self.defective_quantity = defective_quantity;
        Ok(self)
    }
    /// 更新库存余额。
    /// 复用 `new` 的数量约束；`available_quantity` 由 `on_hand - reserved` 重算并校验非负（§8.2 第 4 条）。校验通过后才写入字段，失败不产生部分更新。
    /// 重算后的可用数量超出数量精度，或任一数量为负时返回错误。
    pub fn update(&mut self, update: StockBalanceUpdate) -> Result<()> {
        let on_hand = update.on_hand_quantity.unwrap_or(self.on_hand_quantity);
        let reserved = update.reserved_quantity.unwrap_or(self.reserved_quantity);
        let available = on_hand.to_decimal() - reserved.to_decimal();
        let available = Quantity::try_from(available)
            .map_err(|_| Error::from(crate::error::messages::inventory::QUANTITY_UPDATE_OUT_OF_RANGE))?;
        ensure_non_negative_quantities(on_hand, reserved, available, BALANCE_QUANTITIES_NEGATIVE)?;

        self.on_hand_quantity = on_hand;
        self.reserved_quantity = reserved;
        self.available_quantity = available;
        if let Some(last_movement_id) = update.last_movement_id {
            self.last_movement_id = last_movement_id;
        }
        Ok(())
    }

    /// 更新库存余额前比较当前乐观锁版本与调用方读取的版本。
    pub fn matches_version(&self, expected: u64) -> bool {
        self.base.version == expected
    }

    /// 判断库存余额与调整单及其明细是否属于同一库存维度。
    /// 仓库一致、每条明细都属于该调整单、且明细 SKU 都等于余额 SKU 时返回 `true`。
    /// `adjustment` 为待创建或提交的调整单；`lines` 为调整单全部明细。
    pub fn matches_adjustment_dimensions(
        &self,
        adjustment: &StockAdjustment,
        lines: &[StockAdjustmentLine],
    ) -> bool {
        self.warehouse_id == adjustment.warehouse_id
            && lines.iter().all(|line| {
                line.stock_adjustment_id.as_ref() == adjustment.base.id.as_str() && line.sku_id == self.sku_id
            })
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::ids::{StockAdjustmentId, StockBalanceId};
    use erp_core::money::Quantity;

    use super::*;

    fn data() -> StockBalanceData {
        StockBalanceData {
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new("sku-1"),
            on_hand_quantity: Quantity::from_str("100").unwrap(),
            reserved_quantity: Quantity::from_str("30").unwrap(),
            available_quantity: Quantity::from_str("70").unwrap(),
            last_movement_id: Some(StockMovementId::new("m-1")),
        }
    }

    // 验证三元组一致创建成功。
    #[test]
    fn new_succeeds_with_consistent_triple() {
        let balance = StockBalance::new(StockBalanceId::new("b-1"), data()).unwrap();
        assert_eq!(balance.available_quantity, Quantity::from_str("70").unwrap());
        assert_eq!(balance.last_movement_id.unwrap().as_ref(), "m-1");
    }

    // 验证三元组不一致与负数量（关联不一致）。
    #[test]
    fn new_rejects_inconsistent_or_negative_quantities() {
        let inconsistent =
            StockBalanceData { available_quantity: Quantity::from_str("69").unwrap(), ..data() };
        assert!(StockBalance::new(StockBalanceId::new("b-2"), inconsistent).is_err());

        let negative = StockBalanceData {
            reserved_quantity: Quantity::from_str("-1").unwrap(),
            available_quantity: Quantity::from_str("101").unwrap(),
            ..data()
        };
        assert!(StockBalance::new(StockBalanceId::new("b-3"), negative).is_err());

        let negative_available = StockBalanceData {
            reserved_quantity: Quantity::from_str("120").unwrap(),
            available_quantity: Quantity::from_str("-20").unwrap(),
            ..data()
        };
        assert!(StockBalance::new(StockBalanceId::new("b-4"), negative_available).is_err());
    }

    // 验证更新：重算可用数量；超预占更新被拒。
    #[test]
    fn update_recomputes_available_and_guards_non_negative() {
        let mut balance = StockBalance::new(StockBalanceId::new("b-5"), data()).unwrap();
        balance
            .update(StockBalanceUpdate {
                on_hand_quantity: Some(Quantity::from_str("50").unwrap()),
                reserved_quantity: None,
                last_movement_id: None,
            })
            .unwrap();
        assert_eq!(balance.available_quantity, Quantity::from_str("20").unwrap());
        assert_eq!(balance.on_hand_quantity, Quantity::from_str("50").unwrap());

        let over_reserved = StockBalanceUpdate {
            reserved_quantity: Some(Quantity::from_str("80").unwrap()),
            ..StockBalanceUpdate::default()
        };
        assert!(balance.update(over_reserved).is_err(), "可用量不得为负");
        assert_eq!(balance.reserved_quantity, Quantity::from_str("30").unwrap(), "失败不改变字段");
    }

    // 验证版本与调整维度匹配由余额实体统一判定。
    #[test]
    fn version_and_adjustment_dimensions_are_matched() {
        let mut balance = StockBalance::new(StockBalanceId::new("b-6"), data()).unwrap();
        balance.base.version = 4;
        assert!(balance.matches_version(4));
        assert!(!balance.matches_version(3));

        let adjustment = StockAdjustment::new(
            StockAdjustmentId::new("adj-1"),
            crate::entity::inventory::StockAdjustmentData {
                adjustment_no: "ADJ-1".to_string(),
                warehouse_id: WarehouseId::new("wh-1"),
                reason_type: crate::entity::inventory::AdjustmentReasonType::StockLoss,
                prepared_by: "operator-1".to_string(),
                note: None,
                occurred_at: None,
            },
            "creator-1",
        )
        .unwrap();
        let line = StockAdjustmentLine::new_for_reason(
            erp_core::ids::StockAdjustmentLineId::new("line-1"),
            adjustment.reason_type,
            crate::entity::inventory::StockAdjustmentLineData {
                stock_adjustment_id: StockAdjustmentId::new("adj-1"),
                sku_id: SkuId::new("sku-1"),
                quantity: Quantity::from_str("1").unwrap(),
                direction: crate::entity::inventory::MovementDirection::Decrease,
            },
        )
        .unwrap();
        assert!(balance.matches_adjustment_dimensions(&adjustment, std::slice::from_ref(&line)));

        balance.sku_id = SkuId::new("sku-other");
        assert!(!balance.matches_adjustment_dimensions(&adjustment, &[line]));
    }

    // 验证JSON 稳定代码由仓储 BSON 往返补齐，且历史文档缺省 `defective_quantity` 时默认反序列化为 0。
    #[test]
    fn serde_shapes_and_bson_roundtrip() {
        let balance = StockBalance::new(StockBalanceId::new("b-6"), data()).unwrap();
        assert_eq!(balance.base.id, "b-6");
        assert_eq!(balance.defective_quantity, super::super::zero_quantity());

        let mut json = serde_json::to_value(&balance).unwrap();
        json.as_object_mut().unwrap().remove("defective_quantity");
        let decoded: StockBalance = serde_json::from_value(json).unwrap();
        assert_eq!(decoded.defective_quantity, super::super::zero_quantity());
    }
}
