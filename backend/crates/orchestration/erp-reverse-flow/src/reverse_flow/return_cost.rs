//! 退货、补发与采购退货出库的成本事实（`CostEntry` + `CostAllocation`）写入辅助。
mod no_physical;
use std::str::FromStr;

pub(super) use no_physical::{
    SALES_NO_PHYSICAL_COST, load_no_physical_reversed_cost, resolve_no_physical_sales_unit_cost,
};

use erp_core::common::time::Instant;
use erp_core::ids::{CostAllocationId, CostEntryId, SalesOrderId, SalesOrderLineId, SupplierAccountId};
use erp_core::money::{Quantity, Rate, UnitPrice, line_amounts};
use erp_finance::entity::cost::{
    CostAllocation, CostAllocationData, CostEntry, CostEntryData, CostScope, CostStage, CostType,
};
use erp_finance::repository::CostExt;
use erp_procurement::repository::PurchaseOrderExt;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

/// 写入单条商品成本或成本冲减分录，并按整额分配到来源销售单与销售明细。
/// 金额为零（或单价缺失/为零）时跳过写入，避免构造非法零金额成本事实。
#[allow(clippy::too_many_arguments)]
pub(super) async fn record_return_or_reship_cost(
    db: &Database,
    stage: CostStage,
    supplier_id: Option<SupplierAccountId>,
    sales_order_id: &SalesOrderId,
    sales_order_line_id: Option<&SalesOrderLineId>,
    unit_cost_gross: UnitPrice,
    quantity: Quantity,
    input_tax_rate: Rate,
    occurred_at: Instant,
    source_fact_type: &str,
    source_document_id: &str,
    source_line_id: &str,
    description: Option<String>,
    executor: &mut dyn Executor,
) -> Result<()> {
    if !unit_cost_gross.to_decimal().is_sign_positive()
        || unit_cost_gross.to_decimal().is_zero()
        || !quantity.to_decimal().is_sign_positive()
        || quantity.to_decimal().is_zero()
    {
        return Ok(());
    }
    let (gross_amount, net_amount, tax_amount) = line_amounts(unit_cost_gross, quantity, input_tax_rate);
    if !gross_amount.to_decimal().is_sign_positive()
        || gross_amount.to_decimal().is_zero()
        || !net_amount.to_decimal().is_sign_positive()
        || net_amount.to_decimal().is_zero()
    {
        return Ok(());
    }

    let entry_id = CostEntryId::new(next_id());
    let entry = CostEntry::new(
        entry_id.clone(),
        CostEntryData {
            cost_type: CostType::Product,
            cost_stage: stage,
            cost_scope: CostScope::NonVoucherFulfillment,
            cost_basis: None,
            supplier_id,
            gross_amount,
            net_amount,
            tax_amount,
            tax_inclusion: true,
            input_tax_rate,
            occurred_at,
            source_fact_type: source_fact_type.to_string(),
            source_document_id: source_document_id.to_string(),
            source_line_id: source_line_id.to_string(),
            source_version: "1".to_string(),
            adjusts_cost_entry_id: None,
            evidence_attachment_id: None,
            description,
        },
    )?;
    let allocation = CostAllocation::new(
        CostAllocationId::new(next_id()),
        CostAllocationData {
            cost_entry_id: entry_id,
            sales_order_id: Some(sales_order_id.clone()),
            sales_order_line_id: sales_order_line_id.cloned(),
            allocated_gross_amount: gross_amount,
            allocated_net_amount: net_amount,
            rounding_residual_flag: true,
        },
    )?;
    db.cost().create_cost_entry_with_allocations(&entry, vec![allocation], executor).await?;
    Ok(())
}

/// 按销售单当前生效版本为指定销售明细解析参考采购含税单价与进项税率（优先取关联采购生效行，其次取销售行供给价）。
pub(super) async fn resolve_sales_line_unit_cost(
    db: &Database,
    sales_order_id: &SalesOrderId,
    sales_order_line_id: &SalesOrderLineId,
    executor: &mut dyn Executor,
) -> Result<Option<(UnitPrice, Rate, Option<SupplierAccountId>)>> {
    // 1) 优先从关联采购单当前生效版本的对应商品行读取实际含税单价与进项税率
    use erp_procurement::repository::prelude::PurchaseOrderRepositoryExt;
    let pos = db.purchase_orders().find_covering_by_sales_order(sales_order_id, executor).await?;
    for po in pos {
        let Some(rev_id) = po.stable.current_revision_id.as_deref() else {
            continue;
        };
        let rev_lines = db
            .purchase_order()
            .list_revision_lines(&erp_core::ids::PurchaseOrderRevisionId::new(rev_id), executor)
            .await?;
        for line in rev_lines {
            if line.sales_order_line_id.as_ref() == Some(sales_order_line_id)
                && let Some(unit_cost) = line.unit_cost_gross
                && unit_cost.to_decimal().is_sign_positive()
                && !unit_cost.to_decimal().is_zero()
            {
                let rate = match line.input_tax_rate {
                    Some(rate) => rate,
                    None => resolve_sales_line_tax_rate(db, sales_order_id, sales_order_line_id, executor)
                        .await?
                        .unwrap_or_else(|| Rate::from_str("0").expect("零税率合法")),
                };
                return Ok(Some((unit_cost, rate, Some(po.supplier_id))));
            }
        }
    }

    // 2) 回退到销售生效版本的采购供给价（仓发既有库存或无关联采购单场景），并沿用销售明细实际税率（避免硬编码 0%）
    let Some(order) = db.sales_orders().find_by_id(sales_order_id.as_ref(), executor).await? else {
        return Ok(None);
    };
    let Some(rev_id) = order.stable.current_revision_id.as_deref() else {
        return Ok(None);
    };
    let rev_lines = db
        .sales_order_revision_lines()
        .list_lines_by_revision(&erp_core::ids::SalesOrderRevisionId::new(rev_id), executor)
        .await?;
    let Some(rev_line) = rev_lines.into_iter().find(|l| &l.sales_order_line_id == sales_order_line_id) else {
        return Ok(None);
    };
    let fallback_tax_rate = rev_line.sales_tax_rate;
    let goods_lines = db
        .sales_order_goods_service_line_revisions()
        .list_by_revision_line_ids(
            &[erp_core::ids::SalesOrderRevisionLineId::new(rev_line.base.id)],
            executor,
        )
        .await?;
    let Some(goods) = goods_lines.into_iter().next() else {
        return Ok(None);
    };
    let Some(unit_cost) = goods.procurement_supply_price_gross else {
        return Ok(None);
    };
    if !unit_cost.to_decimal().is_sign_positive() || unit_cost.to_decimal().is_zero() {
        return Ok(None);
    }
    Ok(Some((unit_cost, fallback_tax_rate, None)))
}

async fn resolve_sales_line_tax_rate(
    db: &Database,
    sales_order_id: &SalesOrderId,
    sales_order_line_id: &SalesOrderLineId,
    executor: &mut dyn Executor,
) -> Result<Option<Rate>> {
    let Some(order) = db.sales_orders().find_by_id(sales_order_id.as_ref(), executor).await? else {
        return Ok(None);
    };
    let Some(rev_id) = order.stable.current_revision_id.as_deref() else {
        return Ok(None);
    };
    let rev_lines = db
        .sales_order_revision_lines()
        .list_lines_by_revision(&erp_core::ids::SalesOrderRevisionId::new(rev_id), executor)
        .await?;
    Ok(rev_lines
        .into_iter()
        .find(|line| &line.sales_order_line_id == sales_order_line_id)
        .map(|line| line.sales_tax_rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_zero_fallback_tax_rate_splits_gross_into_net_and_tax() {
        let unit_cost = UnitPrice::from_str("113.00").unwrap();
        let qty = Quantity::from_str("2").unwrap();
        let rate = Rate::from_str("0.13").unwrap();
        let (gross, net, tax) = line_amounts(unit_cost, qty, rate);
        assert_eq!(gross.to_string(), "226.00");
        assert_eq!(net.to_string(), "196.62");
        assert_eq!(tax.to_string(), "29.38");
    }
}
