//! 履约确认与实物发货后的实际采购成本；与履约事实复用同一个事务。

use std::str::FromStr;

use erp_core::common::time::Instant;
use erp_core::ids::{
    FileAssetId, PurchaseLineSalesAllocationId, SalesOrderId, SalesOrderLineId, SalesOrderRevisionId,
    SalesOrderRevisionLineId,
};
use erp_core::money::{Quantity, Rate, line_amounts};
use erp_finance::service::cost::fulfillment_actual::{
    DeliveryActualCostFact, FulfillmentCostFact, prepare, prepare_delivery_line,
    proportional_allocation_amounts,
};
use erp_finance::service::cost::persist_cost_entry;
use erp_fulfillment::entity::fulfillment::{Delivery, DeliveryLine, DeliveryType};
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

// 为实物发货过账（供应商直发及公司仓发，不含补发单）逐行写入 `CostStage::Actual` 实际供货成本，
// 使实物退货写入 `CostStage::Reduction` 时与实际成本保持对称，不触发误报 `EXCESS_REDUCTION`。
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

    match delivery.delivery_type {
        DeliveryType::SupplierDirect => {
            let po = match delivery.purchase_order_id.as_ref() {
                Some(po_id) => db.purchase_orders().find_by_id(po_id.as_ref(), executor).await?,
                None => None,
            };
            for line in lines {
                if let (Some(purchase), Some(alloc_id)) = (&po, &line.purchase_line_sales_allocation_id) {
                    if !post_allocation_delivery_cost(
                        db,
                        purchase,
                        alloc_id,
                        &delivery.sales_order_id,
                        line,
                        occurred_at,
                        executor,
                    )
                    .await?
                    {
                        post_sales_supply_delivery_cost(db, delivery, line, occurred_at, executor).await?;
                    }
                } else {
                    post_sales_supply_delivery_cost(db, delivery, line, occurred_at, executor).await?;
                }
            }
        },
        DeliveryType::WarehouseShip => {
            for line in lines {
                let mut posted = false;
                if let Some(reservation_id) = &line.stock_reservation_id
                    && let Some(reservation) =
                        db.stock_reservations().find_by_id(reservation_id.as_ref(), executor).await?
                    && let Some(alloc_id) = reservation.purchase_line_sales_allocation_id
                {
                    posted = post_reservation_allocation_cost(
                        db,
                        &alloc_id,
                        &delivery.sales_order_id,
                        line,
                        occurred_at,
                        executor,
                    )
                    .await?;
                }
                if !posted {
                    post_sales_supply_delivery_cost(db, delivery, line, occurred_at, executor).await?;
                }
            }
        },
    }
    Ok(())
}

// 仓发预占来源于采购入库时，沿 `PurchaseLineSalesAllocation → RevisionLine → Revision → PurchaseOrder`
// 解析冻结采购成本并记入实际供货成本。
async fn post_reservation_allocation_cost(
    db: &Database,
    allocation_id: &PurchaseLineSalesAllocationId,
    sales_order_id: &SalesOrderId,
    line: &DeliveryLine,
    occurred_at: Instant,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let Some(allocation) =
        db.purchase_line_sales_allocations().find_by_id(allocation_id.as_ref(), executor).await?
    else {
        return Ok(false);
    };
    let Some(rev_line) = db
        .purchase_order_revision_lines()
        .find_by_id(allocation.purchase_order_revision_line_id.as_ref(), executor)
        .await?
    else {
        return Ok(false);
    };
    let Some(revision) = db
        .purchase_order_revisions()
        .find_by_id(rev_line.purchase_order_revision_id.as_ref(), executor)
        .await?
    else {
        return Ok(false);
    };
    let Some(purchase) =
        db.purchase_orders().find_by_id(revision.purchase_order_id.as_ref(), executor).await?
    else {
        return Ok(false);
    };
    let (gross_amount, net_amount) = proportional_allocation_amounts(
        allocation.allocated_quantity,
        line.quantity,
        allocation.allocated_cost_gross,
        allocation.allocated_cost_net,
    )?;
    let input_tax_rate = rev_line.input_tax_rate.unwrap_or(Rate::from_str("0")?);
    let prepared = prepare_delivery_line(DeliveryActualCostFact {
        source_fact_type: "purchase_fulfillment".into(),
        source_document_id: purchase.base.id.clone(),
        source_line_id: allocation.base.id.clone(),
        source_version: delivery_cost_version(&line.base.id),
        delivered_quantity: line.quantity,
        gross_amount,
        net_amount,
        input_tax_rate,
        supplier_id: Some(purchase.supplier_id.clone()),
        sales_order_id: sales_order_id.clone(),
        sales_order_line_id: line.sales_order_line_id.clone(),
        occurred_at,
    })?;
    if let Some(prepared) = prepared {
        persist_cost_entry(db, prepared, executor).await?;
    }
    Ok(true)
}

// 供应商直发按冻结采购销售分配写入实际供货成本；使用 `source_fact_type = "purchase_fulfillment"`
// 与 `source_line_id = allocation.id`，与 API 供应商退款核验链路保持一致。
async fn post_allocation_delivery_cost(
    db: &Database,
    purchase: &PurchaseOrder,
    allocation_id: &PurchaseLineSalesAllocationId,
    sales_order_id: &SalesOrderId,
    line: &DeliveryLine,
    occurred_at: Instant,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let Some(allocation) =
        db.purchase_line_sales_allocations().find_by_id(allocation_id.as_ref(), executor).await?
    else {
        return Ok(false);
    };
    let Some(rev_line) = db
        .purchase_order_revision_lines()
        .find_by_id(allocation.purchase_order_revision_line_id.as_ref(), executor)
        .await?
    else {
        return Ok(false);
    };
    let (gross_amount, net_amount) = proportional_allocation_amounts(
        allocation.allocated_quantity,
        line.quantity,
        allocation.allocated_cost_gross,
        allocation.allocated_cost_net,
    )?;
    let input_tax_rate = rev_line.input_tax_rate.unwrap_or(Rate::from_str("0")?);
    let prepared = prepare_delivery_line(DeliveryActualCostFact {
        source_fact_type: "purchase_fulfillment".into(),
        source_document_id: purchase.base.id.clone(),
        source_line_id: allocation.base.id.clone(),
        source_version: delivery_cost_version(&line.base.id),
        delivered_quantity: line.quantity,
        gross_amount,
        net_amount,
        input_tax_rate,
        supplier_id: Some(purchase.supplier_id.clone()),
        sales_order_id: sales_order_id.clone(),
        sales_order_line_id: line.sales_order_line_id.clone(),
        occurred_at,
    })?;
    if let Some(prepared) = prepared {
        persist_cost_entry(db, prepared, executor).await?;
    }
    Ok(true)
}

// 既有库存仓发无关联采购分配时，回退至销售生效版本的采购供给价与明细税率写入实际供货成本。
async fn post_sales_supply_delivery_cost(
    db: &Database,
    delivery: &Delivery,
    line: &DeliveryLine,
    occurred_at: Instant,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(order) = db.sales_orders().find_by_id(delivery.sales_order_id.as_ref(), executor).await? else {
        return Ok(());
    };
    let Some(rev_id) = order.stable.current_revision_id.as_deref() else {
        return Ok(());
    };
    let rev_lines = db
        .sales_order_revision_lines()
        .list_lines_by_revision(&SalesOrderRevisionId::new(rev_id), executor)
        .await?;
    let Some(rev_line) =
        rev_lines.into_iter().find(|row| row.sales_order_line_id == line.sales_order_line_id)
    else {
        return Ok(());
    };
    let goods_lines = db
        .sales_order_goods_service_line_revisions()
        .list_by_revision_line_ids(&[SalesOrderRevisionLineId::new(rev_line.base.id)], executor)
        .await?;
    let Some(unit_cost) = goods_lines.into_iter().next().and_then(|g| g.procurement_supply_price_gross)
    else {
        return Ok(());
    };
    if !unit_cost.to_decimal().is_sign_positive() || unit_cost.to_decimal().is_zero() {
        return Ok(());
    }
    let (gross_amount, net_amount, _) = line_amounts(unit_cost, line.quantity, rev_line.sales_tax_rate);
    let prepared = prepare_delivery_line(DeliveryActualCostFact {
        source_fact_type: "delivery_shipment".into(),
        source_document_id: delivery.base.id.clone(),
        source_line_id: line.base.id.clone(),
        source_version: "1".into(),
        delivered_quantity: line.quantity,
        gross_amount,
        net_amount,
        input_tax_rate: rev_line.sales_tax_rate,
        supplier_id: None,
        sales_order_id: delivery.sales_order_id.clone(),
        sales_order_line_id: line.sales_order_line_id.clone(),
        occurred_at,
    })?;
    if let Some(prepared) = prepared {
        persist_cost_entry(db, prepared, executor).await?;
    }
    Ok(())
}

// 为发货行构造不超过 `cost_entry.source_version` 64 字符上限的唯一版本标识。
fn delivery_cost_version(delivery_line_id: &str) -> String {
    const MAX_LEN: usize = 64;
    let prefixed = format!("dv:{delivery_line_id}");
    if prefixed.len() <= MAX_LEN { prefixed } else { prefixed.chars().take(MAX_LEN).collect() }
}

#[cfg(test)]
mod tests {
    use super::delivery_cost_version;

    #[test]
    fn delivery_cost_version_prefixes_and_bounds_length() {
        assert_eq!(delivery_cost_version("line-123"), "dv:line-123");
        let long_id = "x".repeat(80);
        let version = delivery_cost_version(&long_id);
        assert_eq!(version.len(), 64);
        assert!(version.starts_with("dv:"));
    }
}
