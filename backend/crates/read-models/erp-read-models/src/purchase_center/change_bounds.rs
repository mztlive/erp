//! 采购改单逐行数量范围的事实装配（第一期 §6.3“实物与服务采购改单执行规则”）。
//!
//! 净履约数量 = 跨版本累计合格入库 + 本采购供应商直发已发货 + 已确认且未失败的
//! 电子交付和服务履约 − 已核实客户直退。可填上限由销售当前覆盖与本采购受影响原因确定。

use std::collections::{HashMap, HashSet};

use erp_core::ids::{
    PurchaseOrderId, PurchaseOrderRevisionId, PurchaseReturnOrderId, SalesOrderId, SalesOrderLineId,
    SalesReturnCaseId,
};
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::electronic_delivery::FulfillmentResult;
use erp_fulfillment::repository::FulfillmentExt;
use erp_procurement::entity::purchase_order::{
    ChangeQuantityBound, PurchaseLineType, PurchaseOrder, PurchaseOrderRevisionLine,
    build_change_quantity_bounds, rollup_by_stable_key,
};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_returns::entity::returns::{CaseType, ResolutionMode, ReturnRoute, net_fulfilled};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::direct_return::{confirmed_direct_returns, returned_warehouse_returns};
use erp_returns::repository::prelude::*;
use erp_sales::repository::SalesOrderExt;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use super::source_impact::{PurchaseSourceState, load_purchase_source_state};
use crate::{Error, Result};

/// 采购改单所需的销售覆盖状态与逐行数量范围。
pub struct ChangeQuantityFacts {
    /// 销售当前覆盖与受影响状态。
    pub state: PurchaseSourceState,
    /// 采购当前生效版本全部行。
    pub base_lines: Vec<PurchaseOrderRevisionLine>,
    /// 采购当前生效版本商品行的数量范围。
    pub bounds: Vec<ChangeQuantityBound>,
}

/// 为采购变更数量边界取数时，读取采购当前生效版本商品行的改单数量范围。
///
/// # 参数
/// * `order` - 已证明可见的已生效采购单
/// * `executor` - 调用方执行器；生效事务内必须传入同一会话
///
/// # 返回
/// 返回销售覆盖状态与按采购行号排列的数量范围。
///
/// # 错误
/// 来源销售或当前版本缺失、覆盖事实不一致或仓储失败时返回错误。
pub async fn load_change_quantity_facts(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<ChangeQuantityFacts> {
    let sales = db
        .sales_orders()
        .find_by_id(order.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("来源销售单不存在".into()))?;
    let state = load_purchase_source_state(db, &sales, executor).await?;

    let current = order
        .stable
        .current_revision_id
        .as_deref()
        .ok_or_else(|| Error::BusinessLogicError("采购单尚未生效，不能改单".into()))?;
    let base_lines =
        db.purchase_order().list_revision_lines(&PurchaseOrderRevisionId::new(current), executor).await?;
    let fulfilled = load_purchase_fulfilled_quantities(db, order, executor).await?;

    let bounds = build_change_quantity_bounds(
        &base_lines,
        &state.coverage,
        state.impact_of(&order.base.id),
        &fulfilled,
    )
    .map_err(Error::Logic)?;
    Ok(ChangeQuantityFacts { state, base_lines, bounds })
}

/// 读取采购变更数量边界时，汇总本采购在各稳定销售行已发生的入库、发货与交付数量。
///
/// # 参数
/// * `order` - 采购单
///
/// # 返回
/// 返回稳定销售行到已发生数量；没有事实的行不出现。
///
/// # 错误
/// 仓储读取失败或累计数量越界时返回错误。
pub async fn load_purchase_fulfilled_quantities(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<HashMap<String, Quantity>> {
    let order_id = PurchaseOrderId::new(&order.base.id);
    let all_lines = all_revision_lines(db, &order_id, executor).await?;
    let received =
        db.fulfillment().qualified_received_totals_by_purchase_revision_line(&order_id, executor).await?;
    let mut rows =
        rollup_by_stable_key(&all_lines, &received).map_err(Error::Logic)?.into_iter().collect::<Vec<_>>();

    let stable_ids = stable_line_ids(&all_lines);
    rows.extend(shipped_rows(db, order, executor).await?);
    let electronic_records = db
        .fulfillment()
        .list_confirmed_electronic_deliveries(&stable_ids, executor)
        .await?
        .into_iter()
        .filter(|row| {
            row.purchase_order_id == order_id
                && row.result != FulfillmentResult::Failure
                && row.fact.reason_code.as_deref() != Some("RESHIP")
        })
        .collect::<Vec<_>>();
    rows.extend(electronic_records.iter().map(|row| (row.sales_order_line_id.to_string(), row.quantity)));
    let service_records = db
        .fulfillment()
        .list_confirmed_service_fulfillments(&stable_ids, executor)
        .await?
        .into_iter()
        .filter(|row| {
            row.purchase_order_id == order_id
                && row.result != FulfillmentResult::Failure
                && row.fact.reason_code.as_deref() != Some("RESHIP")
        })
        .collect::<Vec<_>>();
    rows.extend(service_records.iter().map(|row| (row.sales_order_line_id.to_string(), row.quantity)));

    let mut totals = sum_by_line(rows)?;
    // 1) 扣除已核实客户直退供应商数量
    for returned in confirmed_direct_returns(db, &order.base.id, executor).await? {
        if let Some(evidence) = returned.direct_return {
            for (line, quantity) in evidence.returned_lines {
                deduct_net_fulfilled(&mut totals, &line, quantity)?;
            }
        }
    }
    // 2) 扣除已完成公司仓退供应商出库的采购退货数量
    let warehouse_returns = returned_warehouse_returns(db, &order.base.id, executor).await?;
    if !warehouse_returns.is_empty() {
        let sales_line_by_po_rev: HashMap<&str, String> = all_lines
            .iter()
            .filter_map(|line| {
                line.sales_order_line_id.as_ref().map(|so_line| (line.base.id.as_str(), so_line.to_string()))
            })
            .collect();
        let wh_return_ids: Vec<PurchaseReturnOrderId> =
            warehouse_returns.into_iter().map(|row| PurchaseReturnOrderId::new(row.base.id)).collect();
        let wh_return_lines =
            db.purchase_return_lines().find_lines_by_orders(&wh_return_ids, executor).await?;
        for return_line in wh_return_lines {
            if let Some(so_line_id) = sales_line_by_po_rev.get(return_line.purchase_order_revision_line_id.as_ref()) {
                deduct_net_fulfilled(&mut totals, so_line_id, return_line.return_quantity)?;
            }
        }
    }
    // 3) 扣除与本采购单关联的「短少 + 退货减量 + 无实物退回」确认短发数量，使采购改单减量不被原发货量锁死
    let shortage_cases: Vec<SalesReturnCaseId> = db
        .sales_return_cases()
        .find_active_by_sales_order(&order.sales_order_id, executor)
        .await?
        .into_iter()
        .filter(|case| {
            case.case_type == CaseType::Shortage
                && case.resolution_mode == ResolutionMode::ReturnRefund
                && case.return_route == ReturnRoute::NoPhysicalReturn
        })
        .map(|case| SalesReturnCaseId::new(case.base.id))
        .collect();
    if !shortage_cases.is_empty() {
        let direct_delivery_ids: HashSet<String> = db
            .fulfillment()
            .list_acceptance_eligible_deliveries(&SalesOrderId::new(order.sales_order_id.as_ref()), executor)
            .await?
            .into_iter()
            .filter(|row| {
                row.reship_return_case_id.is_none()
                    && row.purchase_order_id.as_ref().map(AsRef::as_ref) == Some(order.base.id.as_str())
            })
            .map(|row| row.base.id)
            .collect();
        let electronic_ids: HashSet<&str> =
            electronic_records.iter().map(|row| row.base.id.as_str()).collect();
        let service_ids: HashSet<&str> = service_records.iter().map(|row| row.base.id.as_str()).collect();
        let shortage_lines = db.sales_return_lines().find_lines_by_cases(&shortage_cases, executor).await?;
        for line in shortage_lines {
            let belongs_to_order = match line.source_fulfillment_fact_type.as_deref() {
                Some("ELECTRONIC_DELIVERY") => {
                    line.source_fulfillment_line_id.as_deref().is_some_and(|id| electronic_ids.contains(id))
                },
                Some("SERVICE_FULFILLMENT") => {
                    line.source_fulfillment_line_id.as_deref().is_some_and(|id| service_ids.contains(id))
                },
                _ => line.source_delivery_id.as_deref().is_some_and(|id| direct_delivery_ids.contains(id)),
            };
            if belongs_to_order {
                deduct_net_fulfilled(&mut totals, line.sales_order_line_id.as_ref(), line.requested_quantity)?;
            }
        }
    }
    Ok(totals)
}

fn deduct_net_fulfilled(totals: &mut HashMap<String, Quantity>, line: &str, quantity: Quantity) -> Result<()> {
    let gross = totals
        .get(line)
        .copied()
        .unwrap_or(Quantity::try_from(Decimal::ZERO).map_err(Error::Logic)?);
    totals.insert(line.to_string(), net_fulfilled(gross, quantity).map_err(Error::Logic)?);
    Ok(())
}

// 处理采购变更数量边界的版本事实时，本采购全部版本的版本行，供已授权的改单和详情数量跨版本归集。
//
// 调用参数：
// `db`、`order_id` 为已经核验的采购范围；执行器由调用方提供。
//
// 仅属于本采购各版本的有效行。
//
// 失败边界：
// 仓储读取失败返回原错误。
pub(crate) async fn all_revision_lines(
    db: &Database,
    order_id: &PurchaseOrderId,
    executor: &mut dyn Executor,
) -> Result<Vec<PurchaseOrderRevisionLine>> {
    let revisions = db.purchase_order().list_revisions_by_order(order_id, executor).await?;
    let ids = revisions.into_iter().map(|row| PurchaseOrderRevisionId::new(row.base.id)).collect::<Vec<_>>();
    Ok(db.purchase_order_revision_lines().find_lines_by_revision_ids(&ids, executor).await?)
}

/// 读取本采购已发货或已签收的供应商直发行及数量，保留稳定销售行。
pub async fn shipped_rows(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<Vec<(String, Quantity)>> {
    let deliveries = db
        .fulfillment()
        .list_acceptance_eligible_deliveries(&SalesOrderId::new(order.sales_order_id.as_ref()), executor)
        .await?
        .into_iter()
        .filter(|row| {
            row.reship_return_case_id.is_none()
                && row.purchase_order_id.as_ref().map(AsRef::as_ref) == Some(order.base.id.as_str())
        })
        .map(|row| row.base.id.into())
        .collect::<Vec<_>>();
    if deliveries.is_empty() {
        return Ok(Vec::new());
    }
    Ok(db
        .fulfillment()
        .delivery_lines_by_delivery_ids(&deliveries, executor)
        .await?
        .into_iter()
        .map(|line| (line.sales_order_line_id.to_string(), line.quantity))
        .collect())
}

// 定位采购变更数量边界关联时，采购各版本商品行引用的稳定销售行。
fn stable_line_ids(lines: &[PurchaseOrderRevisionLine]) -> Vec<SalesOrderLineId> {
    let mut ids = lines
        .iter()
        .filter(|line| line.line_type == PurchaseLineType::ItemService)
        .filter_map(|line| line.sales_order_line_id.clone())
        .collect::<Vec<_>>();
    ids.sort_by(|left, right| left.as_ref().cmp(right.as_ref()));
    ids.dedup();
    ids
}

// 计算采购变更数量边界金额时，按稳定销售行累加数量。
fn sum_by_line(rows: impl IntoIterator<Item = (String, Quantity)>) -> Result<HashMap<String, Quantity>> {
    let mut totals: HashMap<String, Decimal> = HashMap::new();
    for (line, value) in rows {
        let total = totals.entry(line).or_default();
        *total = total
            .checked_add(value.to_decimal())
            .ok_or_else(|| Error::BusinessLogicError("累计数量超出范围".into()))?;
    }

    totals
        .into_iter()
        .map(|(line, value)| Ok((line, Quantity::try_from(value).map_err(Error::Logic)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn qty(value: &str) -> Quantity {
        Quantity::from_str(value).unwrap()
    }

    // 验证采购变更数量边界：入库、发货与交付按稳定销售行合并累计。
    #[test]
    fn rows_are_summed_per_stable_line() {
        let totals = sum_by_line([
            ("sol-a".to_string(), qty("2")),
            ("sol-a".to_string(), qty("1.5")),
            ("sol-b".to_string(), qty("4")),
        ])
        .unwrap();

        assert_eq!(totals.get("sol-a"), Some(&qty("3.5")));
        assert_eq!(totals.get("sol-b"), Some(&qty("4")));
        assert!(sum_by_line(Vec::new()).unwrap().is_empty());
    }
}
