//! 销售售后处理单与采购退货单的工作项授权对象事实。

use erp_returns::entity::returns::{PurchaseReturnOrder, SalesReturnCase};
use erp_workflow::entity::work_item::WorkItemSubjectVersions;
use erp_workflow::ports::OrderTaskSource;

use super::ObjectFact;
use crate::Result;

pub(in crate::workbench) fn sales_return_case_fact(
    case: &SalesReturnCase,
    sales_no: Option<&str>,
    customer_name: Option<&str>,
) -> Result<ObjectFact> {
    let mut fact = ObjectFact::new(
        case.sales_order_id.to_string(),
        format!("售后处理单 {}", case.return_no),
        case.stable.created_by.clone(),
    );
    fact.order_scope_source = Some(OrderTaskSource::Sales(case.sales_order_id.to_string()));
    fact.subject_versions = WorkItemSubjectVersions::return_approval(case.approval_subject_version)?;
    fact.counterparty_label = customer_name.map(ToOwned::to_owned);
    fact.impact_summary = Some(match sales_no {
        Some(no) => format!("关联销售单 {no} · 审批通过后方可执行退换货或财务退款/红字冲减"),
        None => "审批通过后方可执行退换货或财务退款/红字冲减".to_string(),
    });
    Ok(fact)
}

pub(in crate::workbench) fn purchase_return_order_fact(
    order: &PurchaseReturnOrder,
    purchase_no: Option<&str>,
    supplier_name: Option<&str>,
) -> Result<ObjectFact> {
    let mut fact = ObjectFact::new(
        order.purchase_order_id.to_string(),
        format!("采购退货单 {}", order.purchase_return_no),
        order.stable.created_by.clone(),
    );
    fact.order_scope_source = Some(OrderTaskSource::Purchase(order.purchase_order_id.to_string()));
    fact.subject_versions = WorkItemSubjectVersions::return_approval(order.approval_subject_version)?;
    fact.counterparty_label = supplier_name.map(ToOwned::to_owned);
    fact.impact_summary = Some(match purchase_no {
        Some(no) => format!("关联采购单 {no} · 审批通过后方可执行退货出库或扣款结算"),
        None => "审批通过后方可执行退货出库或扣款结算".to_string(),
    });
    Ok(fact)
}
