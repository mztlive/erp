//! 采购改单逐行数量范围的事实装配（第一期 §6.3“实物与服务采购改单执行规则”）。
//!
//! 改单下限使用跨版本累计合格入库、本采购直发，以及确认且未失败的电子交付和服务履约。
//! 原已履约数量保留为下限，采购退货另行影响净供给。

use std::collections::HashMap;

use erp_core::ids::{PurchaseOrderId, PurchaseOrderRevisionId, SalesOrderId, SalesOrderLineId};
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::electronic_delivery::FulfillmentResult;
use erp_fulfillment::entity::fulfillment::{ElectronicDelivery, ServiceFulfillment};
use erp_fulfillment::repository::FulfillmentExt;
use erp_procurement::entity::purchase_order::{
    ChangeQuantityBound, PurchaseLineType, PurchaseOrder, PurchaseOrderRevisionLine,
    build_change_quantity_bounds, rollup_by_stable_key,
};
use erp_procurement::ports::coverage::ProcurementCoveragePort;
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_sales::repository::SalesOrderExt;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use super::source_impact::{
    PurchaseSourceState, load_legacy_purchase_source_state, load_purchase_source_state,
};
use crate::{Error, Result};

mod legacy;

#[derive(Clone, Copy)]
enum QuantityBasis {
    OriginalFulfillment,
    LegacySettlement,
}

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
    coverage: &dyn ProcurementCoveragePort,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<ChangeQuantityFacts> {
    load_quantity_facts(db, coverage, order, QuantityBasis::OriginalFulfillment, executor).await
}

/// 历史采购直退方案的读取与执行复用旧结算数量口径。
pub(super) async fn load_legacy_quantity_facts(
    db: &Database,
    coverage: &dyn ProcurementCoveragePort,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<ChangeQuantityFacts> {
    load_quantity_facts(db, coverage, order, QuantityBasis::LegacySettlement, executor).await
}

async fn load_quantity_facts(
    db: &Database,
    coverage: &dyn ProcurementCoveragePort,
    order: &PurchaseOrder,
    basis: QuantityBasis,
    executor: &mut dyn Executor,
) -> Result<ChangeQuantityFacts> {
    let sales = db
        .sales_orders()
        .find_by_id(order.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(erp_sales::query_errors::source_sales_order_not_found)?;
    let state = match basis {
        QuantityBasis::OriginalFulfillment => load_purchase_source_state(coverage, &sales, executor).await?,
        QuantityBasis::LegacySettlement => {
            load_legacy_purchase_source_state(coverage, &sales, executor).await?
        },
    };

    let current = order
        .stable
        .current_revision_id
        .as_deref()
        .ok_or_else(crate::errors::purchase_order_not_effective_for_change)?;
    let base_lines =
        db.purchase_order().list_revision_lines(&PurchaseOrderRevisionId::new(current), executor).await?;
    let mut quantities = load_original_fulfillment(db, order, executor).await?;
    if matches!(basis, QuantityBasis::LegacySettlement) {
        legacy::deduct_historical_returns(db, order, &mut quantities, executor).await?;
    }

    let bounds = build_change_quantity_bounds(
        &base_lines,
        &state.coverage,
        state.impact_of(&order.base.id),
        &quantities.totals,
        &state.facts.purchase_returned,
    )
    .map_err(Error::Logic)?;
    Ok(ChangeQuantityFacts { state, base_lines, bounds })
}

struct PurchaseFulfillmentQuantities {
    totals: HashMap<String, Quantity>,
    all_lines: Vec<PurchaseOrderRevisionLine>,
    electronic: Vec<ElectronicDelivery>,
    services: Vec<ServiceFulfillment>,
}

// 汇总本采购原已入库、发货与交付的数量，保留历史已确认退货查证所需的原履约身份。
async fn load_original_fulfillment(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<PurchaseFulfillmentQuantities> {
    let order_id = PurchaseOrderId::new(&order.base.id);
    let all_lines = all_revision_lines(db, &order_id, executor).await?;
    let received =
        db.fulfillment().qualified_received_totals_by_purchase_revision_line(&order_id, executor).await?;
    let mut rows =
        rollup_by_stable_key(&all_lines, &received).map_err(Error::Logic)?.into_iter().collect::<Vec<_>>();

    let stable_ids = stable_line_ids(&all_lines);
    rows.extend(shipped_rows(db, order, executor).await?);
    let electronic = db
        .fulfillment()
        .list_confirmed_electronic_deliveries(&stable_ids, executor)
        .await?
        .into_iter()
        .filter(|row| row.purchase_order_id == order_id && row.result != FulfillmentResult::Failure)
        .collect::<Vec<_>>();
    rows.extend(
        electronic
            .iter()
            .filter(|row| row.fact.reason_code.as_deref() != Some("RESHIP"))
            .map(|row| (row.sales_order_line_id.to_string(), row.quantity)),
    );
    let services = db
        .fulfillment()
        .list_confirmed_service_fulfillments(&stable_ids, executor)
        .await?
        .into_iter()
        .filter(|row| row.purchase_order_id == order_id && row.result != FulfillmentResult::Failure)
        .collect::<Vec<_>>();
    rows.extend(
        services
            .iter()
            .filter(|row| row.fact.reason_code.as_deref() != Some("RESHIP"))
            .map(|row| (row.sales_order_line_id.to_string(), row.quantity)),
    );
    Ok(PurchaseFulfillmentQuantities { totals: sum_by_line(rows)?, all_lines, electronic, services })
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
            !row.is_reship()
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
        *total =
            total.checked_add(value.to_decimal()).ok_or_else(crate::errors::applied_quantity_overflow)?;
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
