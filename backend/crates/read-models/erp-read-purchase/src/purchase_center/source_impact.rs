//! 销售单下采购的当前覆盖与受影响判定（第一期 §6.3“销售变更对采购的影响”）。
//!
//! 覆盖与受影响采购使用同一批事实计算，供销售详情、任务同步与命令复验共用。

use erp_core::ids::{SalesOrderId, SalesOrderRevisionId};
pub use erp_procurement::entity::purchase_order::PurchaseSourceState;
use erp_sales::entity::sales_order::SalesOrder;
use persistence_core::Executor;

use crate::{Error, Result};

/// 为采购来源影响取数时，读取销售单当前覆盖并判定受影响采购。
///
/// # 参数
/// * `order` - 已加载的销售单
/// * `executor` - 调用方执行器；事务内重验必须复用
///
/// # 返回
/// 返回同一批事实计算出的覆盖与受影响采购。
///
/// # 错误
/// 销售单缺少当前版本、来源事实不完整、履约期限无法换算或仓储读取失败时返回错误。
pub async fn load_purchase_source_state(
    db: &mongodb::Database,
    order: &SalesOrder,
    executor: &mut dyn Executor,
) -> Result<PurchaseSourceState> {
    source_state(db, order, false, executor).await
}

// 历史直退处置的确认金额基于销售与采购正式版本的原数量。
pub(super) async fn load_legacy_purchase_source_state(
    db: &mongodb::Database,
    order: &SalesOrder,
    executor: &mut dyn Executor,
) -> Result<PurchaseSourceState> {
    source_state(db, order, true, executor).await
}

async fn source_state(
    db: &mongodb::Database,
    order: &SalesOrder,
    legacy_settlement: bool,
    executor: &mut dyn Executor,
) -> Result<PurchaseSourceState> {
    let revision_id =
        order.current_revision_id().ok_or_else(crate::errors::purchase_remaining_sales_revision_missing)?;
    let mut facts = crate::purchase_center::coverage::load_procurement_coverage_facts(
        db,
        &SalesOrderRevisionId::new(revision_id),
        &SalesOrderId::new(&order.base.id),
        executor,
    )
    .await?;
    if legacy_settlement {
        facts.sales_returned.clear();
        facts.purchase_returned.clear();
    }

    PurchaseSourceState::from_facts(facts).map_err(Error::Logic)
}

pub async fn load_sales_procurement_coverage(
    db: &mongodb::Database,
    order: &SalesOrder,
    executor: &mut dyn Executor,
) -> Result<erp_procurement::entity::purchase_order::SalesProcurementCoverage> {
    let revision =
        order.current_revision_id().ok_or_else(crate::errors::purchase_remaining_sales_revision_missing)?;
    let facts = super::coverage::load_procurement_coverage_facts(
        db,
        &SalesOrderRevisionId::new(revision),
        &SalesOrderId::new(&order.base.id),
        executor,
    )
    .await?;
    Ok(erp_procurement::entity::purchase_order::build_procurement_coverage(facts)?)
}
