//! 销售事实与固定查询权限的装配。
use std::sync::Arc;

use erp_approval_runtime::commerce_authorization::sales_objects;
use erp_identity::{AccessFactsPort, AccessMapping, Result};
use erp_permissions::{internal, sales_order};
use erp_sales::repository::sales_order::authorization::{QualitySalesMapping, SalesMapping};
use mongodb::Database;

// 复用销售与客户实现绑定固定销售查询入口。
// 根事实、固定查询绑定及供资金来源复用的销售 Mapping。
// 查询模型或真实来源描述不匹配时拒绝。
pub(super) fn bindings(
    db: Database,
    customers: Arc<dyn AccessFactsPort>,
    customer_mapping: Arc<dyn AccessMapping>,
) -> Result<(super::FactsBindings, super::MappingBindings, Arc<dyn AccessMapping>)> {
    let sales: Arc<dyn AccessMapping> = Arc::new(SalesMapping::new(
        erp_workflow::repository::document_registry::history_participant_filter,
        "sales_order",
        "sales_orders",
    )?);
    let facts: super::FactsBindings = vec![("sales_order".into(), sales_objects(db, customers))];
    let mut mappings: super::MappingBindings = [
        sales_order::LIST,
        sales_order::DETAIL,
        internal::PURCHASE_EXPENSE_SOURCE,
        internal::SALES_ORDER_PROFIT_LOSS_READ,
        internal::SALES_ORDER_EXTRA_COST_READ,
        internal::SALES_CHANGE_DRAFT_READ,
        internal::CUSTOMER_QUALITY_HISTORY,
    ]
    .into_iter()
    .map(|p| (p, sales.clone()))
    .collect();
    mappings.push((internal::CUSTOMER_QUALITY_CUSTOMERS, customer_mapping.clone()));
    mappings.push((
        internal::CUSTOMER_QUALITY_CURRENT,
        Arc::new(QualitySalesMapping::new(sales.clone(), customer_mapping)?),
    ));
    Ok((facts, mappings, sales))
}
