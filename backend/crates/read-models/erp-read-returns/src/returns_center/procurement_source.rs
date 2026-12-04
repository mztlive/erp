//! 审批指派读取售后单上已经确认的原采购单。

use erp_procurement::repository::PurchaseOrderExt;
use erp_returns::repository::procurement_source::source_purchase_order_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

/// 审批指派使用的原采购单事实，不授予采购单读取权限。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesReturnProcurementSource {
    pub purchase_order_id: String,
    pub purchase_order_no: String,
    pub owner_user_id: Option<String>,
}

/// 沿用调用方的执行器读取售后单和原采购单。仅已确认无采购来源（BSON null）返回 `None`；旧单须先确认来源。
pub async fn resolve_sales_return_procurement_source(
    db: &Database,
    case_id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<SalesReturnProcurementSource>> {
    let Some(purchase_id) = source_purchase_order_id(db, case_id, executor).await? else {
        return Ok(None);
    };
    let order = db
        .purchase_orders()
        .find_by_id(&purchase_id, executor)
        .await?
        .ok_or_else(crate::errors::return_source_purchase_order_not_found)?;
    Ok(Some(SalesReturnProcurementSource {
        purchase_order_id: order.base.id,
        purchase_order_no: order.purchase_no,
        owner_user_id: order.owner_user_id,
    }))
}
