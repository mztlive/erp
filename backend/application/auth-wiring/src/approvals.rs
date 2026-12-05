//! 审批实例的拥有领域实现绑定。
use std::collections::BTreeMap;
use std::sync::Arc;

use erp_approval_runtime::workflow::approval_subject_facts;
use erp_identity::{AccessMapping, Result};
use erp_permissions::{
    approval_instance, internal, inventory, payable, purchase_order, purchase_payment_request, receivable,
    sales_order,
};
use erp_workflow::authorization::approval_instances;
use erp_workflow::authorization::approval_management::{ApprovalManagementMapping, ApprovalSourceFields};
use mongodb::Database;

use super::{FactsBindings, MappingBindings};

// 连接审批实例唯一事实读取器及列表查询映射。
// 审批实例的资源绑定与固定查询入口。
// 拥有领域模型构造错误原样返回，不使用占位实现。
pub(super) fn bindings(
    db: Database,
    roots: &FactsBindings,
    mappings: &MappingBindings,
) -> Result<(FactsBindings, MappingBindings)> {
    let subjects = approval_subject_facts(db.clone(), roots);
    let (facts, mapping) = approval_instances::bindings(db, subjects)?;
    let sources = source_mappings(mappings)?;
    let management = Arc::new(ApprovalManagementMapping::new(mapping.clone(), &sources, &source_fields())?);
    Ok((
        vec![("approval_instance".into(), facts)],
        vec![
            (approval_instance::INSTANCE_LIST, mapping.clone()),
            (internal::APPROVAL_STARTED_LIST, mapping.clone()),
            (internal::APPROVAL_MINE_LIST, mapping),
            (internal::APPROVAL_MANAGEMENT_READ, management),
        ],
    ))
}

// 所属领域提供每类来源的集合与外键。
fn source_fields() -> ApprovalSourceFields {
    ApprovalSourceFields {
        sales_change: erp_sales::repository::approval_sources::SALES_CHANGE,
        purchase_change: erp_procurement::repository::approval_sources::PURCHASE_CHANGE,
        sales_return_case: erp_returns::repository::approval_sources::SALES_RETURN_CASE,
        purchase_return_order: erp_returns::repository::approval_sources::PURCHASE_RETURN_ORDER,
        receipt_reversal: erp_returns::repository::approval_sources::RECEIPT_REVERSAL,
        payment_reversal: erp_returns::repository::approval_sources::PAYMENT_REVERSAL,
        customer_refund: erp_returns::repository::approval_sources::CUSTOMER_REFUND,
        supplier_refund: erp_returns::repository::approval_sources::SUPPLIER_REFUND,
        receivable_entry: erp_finance::repository::approval_sources::RECEIVABLE_ENTRY,
        payable_entry: erp_finance::repository::approval_sources::PAYABLE_ENTRY,
    }
}

// 订单详情使用业务对象的固定查询实现。
fn source_mappings(mappings: &MappingBindings) -> Result<BTreeMap<String, Arc<dyn AccessMapping>>> {
    [
        sales_order::DETAIL,
        purchase_order::DETAIL,
        inventory::STOCK_ADJUSTMENT_DETAIL,
        receivable::INVOICE_REQUEST_INVOICE_REQUEST_DETAIL,
        purchase_payment_request::DETAIL,
        receivable::CUSTOMER_RECEIPT_DETAIL,
        payable::SUPPLIER_PAYMENT_DETAIL,
        receivable::ACCOUNT_DETAIL,
        payable::ACCOUNT_DETAIL,
    ]
    .into_iter()
    .map(|permission| {
        let mapping = super::mapping(mappings, &permission)?;
        Ok((permission.resource().into(), mapping))
    })
    .collect()
}

#[cfg(test)]
mod mapping_tests;
