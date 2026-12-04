//! 销售变更与采购变更的对象事实，供其余领域授权使用。

use erp_procurement::entity::purchase_order::{
    PurchaseChangeOrder, PurchaseChangeSubmission, PurchaseOrderRevision,
};
use erp_sales::entity::sales_order::SalesOrderRevision;
use erp_sales::entity::sales_review::{SalesChangeOrder, SalesChangeSubmission};
use erp_workflow::ports::OrderTaskSource;

use super::ObjectFact;

// 从已读取的变更单、基准与当前提交组装唯一权威投影。
//
// 调用参数：
// * `change` - 销售变更单。
// * `sales_no` - 来源销售单号；缺失时标题标明待补全。
// * `base` - 基准销售修订；提交没有客户名时回退它。
// * `submission` - 当前提交；优先提供客户名。
//
// 返回变更单事实。订单范围来源为所属销售单，影响固定为不审批则变更不能生效。
pub(in crate::workbench) fn sales_change_fact(
    change: &SalesChangeOrder,
    sales_no: Option<&str>,
    base: Option<&SalesOrderRevision>,
    submission: Option<&SalesChangeSubmission>,
) -> ObjectFact {
    let mut fact = ObjectFact::new(
        change.base.id.clone(),
        sales_no
            .map(|no| format!("销售变更单 {no}"))
            .unwrap_or_else(|| "销售变更单（来源单号待补全）".to_string()),
        change.stable.created_by.clone(),
    );
    fact.order_scope_source = Some(OrderTaskSource::Sales(change.sales_order_id.to_string()));
    fact.counterparty_label = submission
        .map(|item| item.customer_snapshot.customer_name.clone())
        .or_else(|| base.map(|item| item.customer_snapshot.customer_name.clone()));
    fact.impact_summary = Some("不审批则销售变更不能生效；通过后按目标提交形成新版本".to_string());
    fact
}

// 从已读取的变更单、基准与当前提交组装唯一权威投影。
//
// 调用参数：
// * `change` - 采购变更单。
// * `purchase_no` - 来源采购单号；缺失时标题标明待补全。
// * `base` - 基准采购修订；提交没有供应商名时回退它。
// * `submission` - 当前提交；优先提供供应商名。
//
// 返回变更单事实。订单范围来源为所属采购单，影响固定为不审批则变更不能生效。
pub(in crate::workbench) fn purchase_change_fact(
    change: &PurchaseChangeOrder,
    purchase_no: Option<&str>,
    base: Option<&PurchaseOrderRevision>,
    submission: Option<&PurchaseChangeSubmission>,
) -> ObjectFact {
    let mut fact = ObjectFact::new(
        change.base.id.clone(),
        purchase_no
            .map(|no| format!("采购变更单 {no}"))
            .unwrap_or_else(|| "采购变更单（来源单号待补全）".to_string()),
        change.stable.created_by.clone(),
    );
    fact.order_scope_source = Some(OrderTaskSource::Purchase(change.purchase_order_id.to_string()));
    if let Some(submission) = submission {
        fact.push_counterparty_id(submission.supplier_id.to_string());
    }
    fact.counterparty_label = submission
        .map(|item| item.supplier_snapshot.supplier_name.clone())
        .or_else(|| base.map(|item| item.supplier_snapshot.supplier_name.clone()));
    fact.impact_summary = Some("不审批则采购变更不能生效；通过后按目标提交形成新版本".to_string());
    fact
}
