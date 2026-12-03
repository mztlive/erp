//! 首次履约确认消费冻结的采购销售分配，形成实际成本与精确销售归属。

use erp_core::common::time::Instant;
use erp_core::ids::{FileAssetId, SalesOrderId, SalesOrderLineId, SupplierAccountId};
use erp_core::money::{Amount, Quantity, Rate, round_to_cent};
use rust_decimal::Decimal;

use super::{PreparedCostEntry, prepare_cost_entry};
use crate::Result;
use crate::dto::cost::{CostAllocationLineRequest, CreateCostEntryRequest};
use crate::entity::cost::{CostScope, CostStage, CostType};

/// 组合层已校验采购资格和销售关联的整笔履约成本事实。
pub struct FulfillmentCostFact {
    /// 来源采购单身份。
    pub purchase_order_id: String,
    /// 来源采购销售分配身份；同一分配只能形成一笔实际供货成本。
    pub allocation_id: String,
    /// 冻结分配版本。
    pub allocation_version: u64,
    /// 冻结分配数量。
    pub allocated_quantity: Quantity,
    /// 本次确认的履约数量。
    pub fulfilled_quantity: Quantity,
    /// 冻结分配含税成本。
    pub gross_amount: Amount,
    /// 冻结分配不含税成本。
    pub net_amount: Amount,
    /// 冻结采购行进项税率。
    pub input_tax_rate: Rate,
    /// 成本供应商。
    pub supplier_id: SupplierAccountId,
    /// 经营归属销售单。
    pub sales_order_id: SalesOrderId,
    /// 经营归属销售稳定明细。
    pub sales_order_line_id: SalesOrderLineId,
    /// 实际交付或服务完成时间。
    pub occurred_at: Instant,
    /// 已确认履约的业务凭证。
    pub evidence_attachment_id: Option<FileAssetId>,
}

/// 按冻结分配金额准备实际供货成本；不重算税额、不写入数据库。
/// 返回实际供货成本及唯一的销售明细分配；部分数量或零不含税成本返回 `None`。
/// 履约数量超出冻结分配或成本金额非法时返回错误。
///
/// 输入约定：
/// - `fact`：已校验外域关联的首次整笔履约事实
pub fn prepare(fact: FulfillmentCostFact) -> Result<Option<PreparedCostEntry>> {
    if incomplete_or_zero_cost(&fact)? {
        return Ok(None);
    }

    let tax_amount = Amount::try_from(
        fact.gross_amount
            .to_decimal()
            .checked_sub(fact.net_amount.to_decimal())
            .ok_or_else(crate::error::messages::cost::fulfillment_procurement_out_of_range)?,
    )?;
    let prepared = prepare_cost_entry(CreateCostEntryRequest {
        cost_type: CostType::Product,
        cost_stage: CostStage::Actual,
        cost_scope: CostScope::NonVoucherFulfillment,
        cost_basis: None,
        supplier_id: Some(fact.supplier_id),
        gross_amount: fact.gross_amount,
        net_amount: fact.net_amount,
        tax_amount,
        tax_inclusion: true,
        input_tax_rate: fact.input_tax_rate,
        occurred_at: fact.occurred_at,
        source_fact_type: "purchase_fulfillment".into(),
        source_document_id: fact.purchase_order_id,
        source_line_id: fact.allocation_id,
        source_version: fact.allocation_version.to_string(),
        evidence_attachment_id: fact.evidence_attachment_id,
        description: None,
        allocations: vec![CostAllocationLineRequest {
            sales_order_id: fact.sales_order_id,
            sales_order_line_id: Some(fact.sales_order_line_id),
            allocated_gross_amount: fact.gross_amount,
            allocated_net_amount: fact.net_amount,
            rounding_residual_flag: None,
        }],
    })?;
    Ok(Some(prepared))
}

// 覆盖实际供货成本未形成的两种情况：部分履约或不含税成本为零仍可保留履约事实，但不计整笔成本覆盖。
fn incomplete_or_zero_cost(fact: &FulfillmentCostFact) -> Result<bool> {
    if fact.fulfilled_quantity > fact.allocated_quantity {
        return Err(crate::error::messages::cost::fulfillment_quantity_disallowed());
    }
    if fact.gross_amount < fact.net_amount {
        return Err(crate::error::messages::cost::fulfillment_procurement_disallowed());
    }
    Ok(fact.fulfilled_quantity < fact.allocated_quantity || fact.net_amount.to_decimal().is_zero())
}

/// 实物发货单行（供应商直发或公司仓发）的实际供货成本事实，支持整批及分批发货。
pub struct DeliveryActualCostFact {
    /// 来源事实类型：采购关联发货为 `"purchase_fulfillment"`，既有库存仓发为 `"delivery_shipment"`。
    pub source_fact_type: String,
    /// 来源单据 ID：采购关联发货为采购单 ID，既有库存仓发为发货单 ID。
    pub source_document_id: String,
    /// 来源行 ID：采购关联发货为采购销售分配 ID，既有库存仓发为发货行 ID。
    pub source_line_id: String,
    /// 来源版本：携带发货行身份以保证同一采购分配分批发货幂等且不冲突。
    pub source_version: String,
    /// 本次实际发货数量。
    pub delivered_quantity: Quantity,
    /// 本次发货含税实际成本。
    pub gross_amount: Amount,
    /// 本次发货不含税实际成本。
    pub net_amount: Amount,
    /// 进项税率。
    pub input_tax_rate: Rate,
    /// 成本供应商（既有库存仓发无明确采购供应商时为 `None`）。
    pub supplier_id: Option<SupplierAccountId>,
    /// 经营归属销售单。
    pub sales_order_id: SalesOrderId,
    /// 经营归属销售稳定明细。
    pub sales_order_line_id: SalesOrderLineId,
    /// 实际发货时间。
    pub occurred_at: Instant,
}

/// 已入账或冻结的含税和不含税金额。
#[derive(Clone, Copy)]
pub struct CostAmounts {
    /// 含税金额。
    pub gross: Amount,
    /// 不含税金额。
    pub net: Amount,
}

impl Default for CostAmounts {
    fn default() -> Self {
        Self { gross: Amount::zero(), net: Amount::zero() }
    }
}

impl CostAmounts {
    /// 汇总已过账金额，避免把旧版逐笔舍入的结果按新规则重新计算。
    pub fn accumulate(&mut self, other: Self) {
        self.gross = self.gross.checked_add(other.gross);
        self.net = self.net.checked_add(other.net);
    }
}

/// 按累计数量折算冻结成本，减去实际入账额。旧成本已经用完的额度不会重复入账。
pub fn cumulative_cost_delta(
    total_quantity: Quantity,
    cumulative_quantity: Quantity,
    total: CostAmounts,
    booked: CostAmounts,
) -> Result<CostAmounts> {
    if total.gross < total.net {
        return Err(crate::error::messages::cost::fulfillment_procurement_disallowed());
    }
    let quantity = total_quantity.to_decimal();
    let cumulative = cumulative_quantity.to_decimal();
    if quantity <= Decimal::ZERO || cumulative <= Decimal::ZERO {
        return Ok(CostAmounts::default());
    }
    let prorate = |amount: Decimal| -> Result<Decimal> {
        if cumulative >= quantity {
            return Ok(amount);
        }
        amount
            .checked_mul(cumulative)
            .and_then(|value| value.checked_div(quantity))
            .map(round_to_cent)
            .ok_or_else(crate::error::messages::cost::shipment_overflow)
    };
    let remaining_gross = (total.gross.to_decimal() - booked.gross.to_decimal()).max(Decimal::ZERO);
    let net = total.net.to_decimal();
    let net_delta = (prorate(net)? - booked.net.to_decimal()).max(Decimal::ZERO).min(remaining_gross);
    if net_delta.is_zero() {
        return Ok(CostAmounts::default());
    }

    // 分配要求净额为正。最后一笔净额必须承接剩余税额，即使其后仍有零成本数量。
    let total_tax = total.gross.to_decimal() - net;
    let target_tax = if booked.net.to_decimal() + net_delta >= net { total_tax } else { prorate(total_tax)? };
    let booked_tax = booked.gross.to_decimal() - booked.net.to_decimal();
    let tax_delta = (target_tax - booked_tax).max(Decimal::ZERO).min(remaining_gross - net_delta);
    Ok(CostAmounts { gross: Amount::try_from(net_delta + tax_delta)?, net: Amount::try_from(net_delta)? })
}

/// 为实物发货单行准备 `CostStage::Actual` 实际供货成本及精确销售明细分配；零数量或零金额返回 `None`。
pub fn prepare_delivery_line(fact: DeliveryActualCostFact) -> Result<Option<PreparedCostEntry>> {
    if fact.gross_amount < fact.net_amount {
        return Err(crate::error::messages::cost::fulfillment_procurement_disallowed());
    }
    if fact.delivered_quantity.to_decimal() <= Decimal::ZERO
        || fact.gross_amount.to_decimal().is_zero()
        || fact.net_amount.to_decimal().is_zero()
    {
        return Ok(None);
    }

    let tax_amount = Amount::try_from(
        fact.gross_amount
            .to_decimal()
            .checked_sub(fact.net_amount.to_decimal())
            .ok_or_else(crate::error::messages::cost::fulfillment_procurement_out_of_range)?,
    )?;
    let prepared = prepare_cost_entry(CreateCostEntryRequest {
        cost_type: CostType::Product,
        cost_stage: CostStage::Actual,
        cost_scope: CostScope::NonVoucherFulfillment,
        cost_basis: None,
        supplier_id: fact.supplier_id,
        gross_amount: fact.gross_amount,
        net_amount: fact.net_amount,
        tax_amount,
        tax_inclusion: true,
        input_tax_rate: fact.input_tax_rate,
        occurred_at: fact.occurred_at,
        source_fact_type: fact.source_fact_type,
        source_document_id: fact.source_document_id,
        source_line_id: fact.source_line_id,
        source_version: fact.source_version,
        evidence_attachment_id: None,
        description: None,
        allocations: vec![CostAllocationLineRequest {
            sales_order_id: fact.sales_order_id,
            sales_order_line_id: Some(fact.sales_order_line_id),
            allocated_gross_amount: fact.gross_amount,
            allocated_net_amount: fact.net_amount,
            rounding_residual_flag: None,
        }],
    })?;
    Ok(Some(prepared))
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::Instant;
    use erp_core::ids::{FileAssetId, SalesOrderId, SalesOrderLineId, SupplierAccountId};
    use erp_core::money::{Amount, Quantity, Rate};

    use super::{CostAmounts, FulfillmentCostFact, cumulative_cost_delta, prepare};
    use crate::entity::cost::{CostStage, CostType};

    // 组装有尾差的冻结成本；准备过程必须逐分保持原分配金额。
    fn fact() -> FulfillmentCostFact {
        FulfillmentCostFact {
            purchase_order_id: "po-1".into(),
            allocation_id: "allocation-1".into(),
            allocation_version: 1,
            allocated_quantity: Quantity::from_str("3").unwrap(),
            fulfilled_quantity: Quantity::from_str("3").unwrap(),
            gross_amount: Amount::from_str("10.01").unwrap(),
            net_amount: Amount::from_str("8.70").unwrap(),
            input_tax_rate: Rate::from_str("0.13").unwrap(),
            supplier_id: SupplierAccountId::new("supplier-1"),
            sales_order_id: SalesOrderId::new("so-1"),
            sales_order_line_id: SalesOrderLineId::new("line-1"),
            occurred_at: Instant::from_unix_secs(1_700_000_000),
            evidence_attachment_id: Some(FileAssetId::new("file-1")),
        }
    }

    // 回归检查：实际成本采用冻结分配，不按最新报价或税率重新计算。
    #[test]
    fn exact_frozen_cost_and_sales_line_are_preserved() {
        let prepared = prepare(fact()).unwrap().unwrap();
        assert_eq!(prepared.entry.cost_stage, CostStage::Actual);
        assert_eq!(prepared.entry.cost_type, CostType::Product);
        assert_eq!(prepared.entry.gross_amount.to_string(), "10.01");
        assert_eq!(prepared.entry.net_amount.to_string(), "8.70");
        assert_eq!(prepared.entry.tax_amount.to_string(), "1.31");
        assert_eq!(prepared.entry.source_document_id, "po-1");
        assert_eq!(prepared.entry.source_line_id, "allocation-1");
        assert_eq!(prepared.entry.source_version, "1");
        assert_eq!(prepared.allocations.len(), 1);
        assert_eq!(prepared.allocations[0].allocated_net_amount, prepared.entry.net_amount);
        assert_eq!(prepared.allocations[0].sales_order_line_id.as_ref().unwrap().as_ref(), "line-1");
    }

    // 回归检查：首次确认不能把部分履约伪装成整笔成本，也不能产生负税额成本。
    #[test]
    fn inconsistent_quantity_and_amounts_are_rejected() {
        let mut partial = fact();
        partial.fulfilled_quantity = Quantity::from_str("1").unwrap();
        assert!(prepare(partial).unwrap().is_none());

        let mut excess = fact();
        excess.fulfilled_quantity = Quantity::from_str("4").unwrap();
        assert!(prepare(excess).is_err());

        let mut invalid = fact();
        invalid.net_amount = Amount::from_str("10.02").unwrap();
        assert!(prepare(invalid).is_err());
    }

    // 回归检查：没有实际金额时不创建非法的零金额成本分配。
    #[test]
    fn zero_cost_does_not_fail_fulfillment_confirmation() {
        let mut zero = fact();
        zero.gross_amount = Amount::from_str("0").unwrap();
        zero.net_amount = Amount::from_str("0").unwrap();
        assert!(prepare(zero).unwrap().is_none());
        let mut zero_net = fact();
        zero_net.net_amount = Amount::from_str("0").unwrap();
        assert!(prepare(zero_net).unwrap().is_none());
    }

    #[test]
    fn physical_delivery_prepares_full_and_partial_actual_cost_entries() {
        let total = amounts("113.00", "100.00");
        let first =
            cumulative_cost_delta("10".parse().unwrap(), "4".parse().unwrap(), total, CostAmounts::default())
                .unwrap();
        assert_amounts(first, "45.20", "40.00");
        let last = cumulative_cost_delta("10".parse().unwrap(), "10".parse().unwrap(), total, first).unwrap();
        assert_amounts(last, "67.80", "60.00");

        let prepared = super::prepare_delivery_line(super::DeliveryActualCostFact {
            source_fact_type: "purchase_fulfillment".into(),
            source_document_id: "po-1".into(),
            source_line_id: "alloc-1".into(),
            source_version: "dv:dvl-1".into(),
            delivered_quantity: Quantity::from_str("4").unwrap(),
            gross_amount: first.gross,
            net_amount: first.net,
            input_tax_rate: Rate::from_str("0.13").unwrap(),
            supplier_id: Some(SupplierAccountId::new("supplier-1")),
            sales_order_id: SalesOrderId::new("so-1"),
            sales_order_line_id: SalesOrderLineId::new("line-1"),
            occurred_at: Instant::from_unix_secs(1_700_000_000),
        })
        .unwrap()
        .unwrap();
        assert_eq!(prepared.entry.cost_stage, CostStage::Actual);
        assert_eq!(prepared.entry.cost_type, CostType::Product);
        assert_eq!(prepared.entry.gross_amount.to_string(), "45.20");
        assert_eq!(prepared.entry.net_amount.to_string(), "40.00");
        assert_eq!(prepared.entry.tax_amount.to_string(), "5.20");
        assert_eq!(prepared.entry.source_version, "dv:dvl-1");
        assert_eq!(prepared.allocations.len(), 1);
        assert_eq!(prepared.allocations[0].allocated_net_amount.to_string(), "40.00");
    }

    #[test]
    fn three_split_shipments_conserve_cost_and_read_legacy_amounts_as_booked() {
        let total = amounts("10.01", "8.70");
        let quantity = "3".parse().unwrap();
        let mut booked = CostAmounts::default();
        for progress in ["1", "2", "3"] {
            let delta = cumulative_cost_delta(quantity, progress.parse().unwrap(), total, booked).unwrap();
            booked.accumulate(delta);
        }
        assert_amounts(booked, "10.01", "8.70");

        let legacy = amounts("6.68", "5.80");
        let delta = cumulative_cost_delta(quantity, quantity, total, legacy).unwrap();
        assert_amounts(delta, "3.33", "2.90");
        let exhausted = cumulative_cost_delta(quantity, quantity, total, amounts("10.02", "8.70")).unwrap();
        assert_amounts(exhausted, "0.00", "0.00");
    }

    #[test]
    fn tax_remainder_survives_zero_net_partitions() {
        let total = amounts("0.03", "0.01");
        let quantity = "4".parse().unwrap();
        let mut booked = CostAmounts::default();
        for progress in ["1", "2", "3", "4"] {
            let delta = cumulative_cost_delta(quantity, progress.parse().unwrap(), total, booked).unwrap();
            assert!(delta.gross >= delta.net);
            assert!(delta.gross == Amount::zero() || delta.net > Amount::zero());
            booked.accumulate(delta);
        }
        assert_amounts(booked, "0.03", "0.01");
    }

    fn amounts(gross: &str, net: &str) -> CostAmounts {
        CostAmounts { gross: gross.parse().unwrap(), net: net.parse().unwrap() }
    }

    fn assert_amounts(cost: CostAmounts, gross: &str, net: &str) {
        assert_eq!(cost.gross, gross.parse().unwrap());
        assert_eq!(cost.net, net.parse().unwrap());
    }

    #[test]
    fn physical_delivery_skips_zero_cost_and_rejects_net_above_gross() {
        let zero = super::prepare_delivery_line(super::DeliveryActualCostFact {
            source_fact_type: "delivery_shipment".into(),
            source_document_id: "dv-1".into(),
            source_line_id: "dvl-1".into(),
            source_version: "1".into(),
            delivered_quantity: Quantity::from_str("2").unwrap(),
            gross_amount: Amount::zero(),
            net_amount: Amount::zero(),
            input_tax_rate: Rate::from_str("0").unwrap(),
            supplier_id: None,
            sales_order_id: SalesOrderId::new("so-1"),
            sales_order_line_id: SalesOrderLineId::new("line-1"),
            occurred_at: Instant::from_unix_secs(1_700_000_000),
        })
        .unwrap();
        assert!(zero.is_none());

        let invalid = super::prepare_delivery_line(super::DeliveryActualCostFact {
            source_fact_type: "delivery_shipment".into(),
            source_document_id: "dv-1".into(),
            source_line_id: "dvl-1".into(),
            source_version: "1".into(),
            delivered_quantity: Quantity::from_str("2").unwrap(),
            gross_amount: Amount::from_str("10.00").unwrap(),
            net_amount: Amount::from_str("11.00").unwrap(),
            input_tax_rate: Rate::from_str("0.13").unwrap(),
            supplier_id: None,
            sales_order_id: SalesOrderId::new("so-1"),
            sales_order_line_id: SalesOrderLineId::new("line-1"),
            occurred_at: Instant::from_unix_secs(1_700_000_000),
        });
        assert!(invalid.is_err());
    }
}
