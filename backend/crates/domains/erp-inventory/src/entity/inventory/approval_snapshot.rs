//! 库存调整审批快照（FUL-E11）。
//!
//! 快照责任组织、对手方、数量合计、行数与空行拒绝的唯一规则源。

use erp_core::common::time::Instant;
use erp_core::ids::WarehouseId;
use erp_core::money::Quantity;
use erp_core::{Error, Result};

use crate::entity::inventory::{StockAdjustment, StockAdjustmentLine};

/// 库存调整本域审批快照事实；不含工作流聚合。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockAdjustmentSnapshotFact {
    /// 调整单号。
    pub document_no: String,
    /// 责任组织（仓库）。
    pub responsible_org_id: String,
    /// 提交人。
    pub submitted_by: String,
    /// 提交时间。
    pub submitted_at: Instant,
    /// 仓库身份。
    pub warehouse_id: WarehouseId,
    /// 数量合计。
    pub total_quantity: Quantity,
    /// 明细行数。
    pub line_count: u32,
}

/// 库存调整审批快照构造入口。
pub struct StockAdjustmentApprovalSnapshot;

impl StockAdjustmentApprovalSnapshot {
    /// 冻结库存调整审批快照。
    /// 返回本域冻结快照事实；工作流 payload 由组合层 adapter 映射。
    /// `adjustment` 为已冻结提交版本的调整单；`lines` 为当前已加载的调整明细。
    /// `submitted_by` 为提交人；`submitted_at` 为提交时间（Service 注入时钟事实）。
    /// 空行、数量合计溢出、行数溢出或组织/提交人空白时返回错误。
    /// 无 I/O、无时钟、无 ID 生成；不接受客户端定义 ID 或审批人。
    pub fn build(
        adjustment: &StockAdjustment,
        lines: &[StockAdjustmentLine],
        submitted_by: &str,
        submitted_at: Instant,
    ) -> Result<StockAdjustmentSnapshotFact> {
        let Some((first, remaining)) = lines.split_first() else {
            return Err(Error::from(crate::error::messages::inventory::INVENTORY_LINE_UNAVAILABLE));
        };
        if adjustment.warehouse_id.as_ref().trim().is_empty() {
            return Err(Error::from(crate::error::messages::inventory::INVENTORY_SELECTION_INVALID));
        }
        if submitted_by.trim().is_empty() {
            return Err(Error::from(crate::error::messages::inventory::SUBMISSION_REQUIRED));
        }

        Ok(StockAdjustmentSnapshotFact {
            document_no: adjustment.adjustment_no.clone(),
            responsible_org_id: adjustment.warehouse_id.to_string(),
            submitted_by: submitted_by.to_string(),
            submitted_at,
            warehouse_id: adjustment.warehouse_id.clone(),
            total_quantity: sum_line_quantity(first, remaining)?,
            line_count: u32::try_from(lines.len())
                .map_err(|_| Error::from(crate::error::messages::inventory::LINE_OVERFLOW))?,
        })
    }
}

// 受检数量合计（十进制累加后一次性转 `Quantity`）。
// 返回合计数量。
// `first` 为首条明细，调用方已检查非空；`remaining` 为其余明细。
// 十进制累加溢出或合计超出数量标度时返回错误。
fn sum_line_quantity(first: &StockAdjustmentLine, remaining: &[StockAdjustmentLine]) -> Result<Quantity> {
    let mut total = first.quantity.to_decimal();
    for line in remaining {
        total = total
            .checked_add(line.quantity.to_decimal())
            .ok_or_else(|| Error::from(crate::error::messages::inventory::INVENTORY_QUANTITY_OVERFLOW))?;
    }
    Quantity::try_from(total).map_err(|error| Error::from(error.to_string()))
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::ids::{SkuId, StockAdjustmentId, StockAdjustmentLineId};

    use super::*;
    use crate::entity::inventory::{MovementDirection, StockAdjustmentData, StockAdjustmentLineData};

    fn adjustment() -> StockAdjustment {
        StockAdjustment::new(
            StockAdjustmentId::new("adj-1"),
            StockAdjustmentData {
                adjustment_no: "ADJ-1".to_string(),
                warehouse_id: WarehouseId::new("wh-1"),
                reason_type: crate::entity::inventory::AdjustmentReasonType::StockGain,
                prepared_by: "u-1".to_string(),
                note: None,
                occurred_at: None,
            },
            "creator-1",
        )
        .unwrap()
    }

    fn line(id: &str, quantity: &str) -> StockAdjustmentLine {
        StockAdjustmentLine::new(
            StockAdjustmentLineId::new(id),
            StockAdjustmentLineData {
                stock_adjustment_id: StockAdjustmentId::new("adj-1"),
                sku_id: SkuId::new("sku-1"),
                quantity: Quantity::from_str(quantity).unwrap(),
                direction: MovementDirection::Increase,
            },
        )
        .unwrap()
    }

    // 验证仓库责任组织与 counterparty 精确冻结，合计/行数/编号/提交人正确。
    #[test]
    fn snapshot_freezes_org_counterparty_and_totals() {
        let payload = StockAdjustmentApprovalSnapshot::build(
            &adjustment(),
            &[line("l-1", "1"), line("l-2", "2")],
            "user-1",
            Instant::from_unix_secs(10),
        )
        .unwrap();
        assert_eq!(payload.document_no, "ADJ-1");
        assert_eq!(payload.responsible_org_id, "wh-1");
        assert_eq!(payload.total_quantity.to_string(), "3");
        assert_eq!(payload.line_count, 2);
        assert_eq!(payload.submitted_by, "user-1");
        assert_eq!(payload.warehouse_id.to_string(), "wh-1");
    }

    #[test]
    fn snapshot_keeps_single_line_precision_and_validation_order() {
        let payload = StockAdjustmentApprovalSnapshot::build(
            &adjustment(),
            &[line("only", "1.000001")],
            "user-1",
            Instant::from_unix_secs(10),
        )
        .unwrap();
        assert_eq!(payload.total_quantity.to_string(), "1.000001");
        assert_eq!(payload.line_count, 1);

        let mut missing_warehouse = adjustment();
        missing_warehouse.warehouse_id = WarehouseId::new("");
        for (adjustment, lines, expected) in [
            (&missing_warehouse, vec![], "库存调整单没有明细，无法启动审批"),
            (&missing_warehouse, vec![line("one", "1")], "请为库存调整单选择仓库后再提交审批"),
            (&adjustment(), vec![line("one", "1")], "提交人不能为空"),
        ] {
            let error =
                StockAdjustmentApprovalSnapshot::build(adjustment, &lines, " ", Instant::from_unix_secs(10))
                    .unwrap_err();
            assert!(matches!(error, Error::LogicError(message) if message == expected));
        }
    }

    // 验证空行失败；数量合计溢出失败。
    #[test]
    fn empty_and_overflow_fail() {
        assert!(StockAdjustmentApprovalSnapshot::build(
            &adjustment(),
            &[],
            "user-1",
            Instant::from_unix_secs(10),
        )
        .is_err());

        let huge = Quantity::try_from(rust_decimal::Decimal::MAX).unwrap();
        let overflow = StockAdjustmentLine::new(
            StockAdjustmentLineId::new("huge-2"),
            StockAdjustmentLineData {
                stock_adjustment_id: StockAdjustmentId::new("adj-1"),
                sku_id: SkuId::new("sku-1"),
                quantity: huge,
                direction: MovementDirection::Increase,
            },
        )
        .unwrap();
        assert!(
            StockAdjustmentApprovalSnapshot::build(
                &adjustment(),
                &[overflow.clone(), overflow],
                "user-1",
                Instant::from_unix_secs(10),
            )
            .is_err()
        );
    }
}
