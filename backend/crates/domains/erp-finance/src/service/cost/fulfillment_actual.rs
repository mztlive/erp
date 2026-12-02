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

/// 按冻结采购销售分配按比例折算单次发货的含税与不含税成本；整笔发货直接复用冻结金额，避免舍入漂移。
pub fn proportional_allocation_amounts(
    allocated_quantity: Quantity,
    delivered_quantity: Quantity,
    allocated_gross: Amount,
    allocated_net: Amount,
) -> Result<(Amount, Amount)> {
    if allocated_gross < allocated_net {
        return Err(crate::error::messages::cost::fulfillment_procurement_disallowed());
    }
    let alloc_qty = allocated_quantity.to_decimal();
    let deliv_qty = delivered_quantity.to_decimal();
    if alloc_qty <= Decimal::ZERO || deliv_qty <= Decimal::ZERO {
        return Ok((Amount::zero(), Amount::zero()));
    }
    if deliv_qty == alloc_qty {
        return Ok((allocated_gross, allocated_net));
    }
    let gross = round_to_cent(
        allocated_gross
            .to_decimal()
            .checked_mul(deliv_qty)
            .and_then(|v| v.checked_div(alloc_qty))
            .ok_or_else(crate::error::messages::cost::proportional_allocation_amounts_shipment_overflow)?,
    );
    let net = round_to_cent(
        allocated_net
            .to_decimal()
            .checked_mul(deliv_qty)
            .and_then(|v| v.checked_div(alloc_qty))
            .ok_or_else(crate::error::messages::cost::shipment_overflow)?,
    )
    .min(gross);
    Ok((Amount::try_from(gross)?, Amount::try_from(net)?))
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

    use super::{FulfillmentCostFact, prepare};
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
        // 整批发货保留冻结尾差金额
        let (full_gross, full_net) = super::proportional_allocation_amounts(
            Quantity::from_str("3").unwrap(),
            Quantity::from_str("3").unwrap(),
            Amount::from_str("10.01").unwrap(),
            Amount::from_str("8.70").unwrap(),
        )
        .unwrap();
        assert_eq!(full_gross.to_string(), "10.01");
        assert_eq!(full_net.to_string(), "8.70");

        // 分批发货按比例折算（4/10 与 6/10 之和精确等于整批金额）
        let (p1_gross, p1_net) = super::proportional_allocation_amounts(
            Quantity::from_str("10").unwrap(),
            Quantity::from_str("4").unwrap(),
            Amount::from_str("113.00").unwrap(),
            Amount::from_str("100.00").unwrap(),
        )
        .unwrap();
        let (p2_gross, p2_net) = super::proportional_allocation_amounts(
            Quantity::from_str("10").unwrap(),
            Quantity::from_str("6").unwrap(),
            Amount::from_str("113.00").unwrap(),
            Amount::from_str("100.00").unwrap(),
        )
        .unwrap();
        assert_eq!(p1_gross.to_string(), "45.20");
        assert_eq!(p1_net.to_string(), "40.00");
        assert_eq!(p2_gross.to_string(), "67.80");
        assert_eq!(p2_net.to_string(), "60.00");

        let prepared = super::prepare_delivery_line(super::DeliveryActualCostFact {
            source_fact_type: "purchase_fulfillment".into(),
            source_document_id: "po-1".into(),
            source_line_id: "alloc-1".into(),
            source_version: "dv:dvl-1".into(),
            delivered_quantity: Quantity::from_str("4").unwrap(),
            gross_amount: p1_gross,
            net_amount: p1_net,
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
