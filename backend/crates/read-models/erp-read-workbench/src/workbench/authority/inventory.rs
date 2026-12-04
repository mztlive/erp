//! 库存调整与供应商结算的对象事实。

use std::collections::HashMap;

use erp_supply::entity::supplier_settlement::{SupplierSettlementDifference, SupplierSettlementItem};

use super::ObjectFact;

// 汇总库存调整与结算工作项事实时，按结算单分组冻结明细。
//
// 调用参数：
// * `items` - 已读结算明细。
//
// 返回结算单 ID 到其明细的映射；不排序。
pub(in crate::workbench) fn group_settlement_items(
    items: Vec<SupplierSettlementItem>,
) -> HashMap<String, Vec<SupplierSettlementItem>> {
    let mut grouped: HashMap<String, Vec<SupplierSettlementItem>> = HashMap::new();
    for item in items {
        grouped.entry(item.statement_id.to_string()).or_default().push(item);
    }
    grouped
}

// 汇总库存调整与结算工作项事实时，按结算明细分组正式差异。
//
// 调用参数：
// * `differences` - 已读结算差异。
//
// 返回结算明细 ID 到其差异的映射；不排序。
pub(in crate::workbench) fn group_settlement_differences(
    differences: Vec<SupplierSettlementDifference>,
) -> HashMap<String, Vec<SupplierSettlementDifference>> {
    let mut grouped: HashMap<String, Vec<SupplierSettlementDifference>> = HashMap::new();
    for difference in differences {
        grouped.entry(difference.statement_item_id.to_string()).or_default().push(difference);
    }
    grouped
}

// 处理库存调整与结算工作项事实时，给出供应商结算复核的服务端判断条件。
//
// 调用参数：
// * `total` - 差异总数。
// * `pending` - 尚未形成正式结论的差异数。
//
// `pending` 大于 0 时说明不得确认；否则在有差异或金额一致两种文案中选择。
pub(in crate::workbench) fn settlement_review_instruction(total: usize, pending: usize) -> String {
    if pending > 0 {
        format!("仍有 {pending} 项差异未形成正式结论，不得确认结算")
    } else if total > 0 {
        "全部差异已有正式结论；复核来源证据后方可确认结算".to_string()
    } else {
        "双方金额一致；复核冻结来源证据后方可确认结算".to_string()
    }
}

// 从已读取的 stock_adjustment 来源组装唯一权威字段。
//
// 调用参数：
// * `adjustment` - 库存调整单。
//
// 返回调整单号标题与编制人，影响为不审批则不能入账。
pub(in crate::workbench) fn stock_adjustment_fact(adjustment: &erp_inventory::StockAdjustment) -> ObjectFact {
    let mut fact = ObjectFact::new(
        adjustment.base.id.clone(),
        format!("库存调整单 {}", adjustment.adjustment_no),
        adjustment.prepared_by.clone(),
    );
    fact.impact_summary = Some("不审批则库存调整不能入账".to_string());
    fact
}

// 从已读取的 settlement 来源组装唯一权威字段。
//
// 调用参数：
// * `statement` - 供应商结算单。
// * `supplier` - 供应商显示名；缺失时往来方为空。
// * `difference_count` - 差异总数。
// * `pending_count` - 未决差异数。
//
// 返回结算单号标题与编制人，影响由 `settlement_review_instruction` 生成。
pub(in crate::workbench) fn settlement_fact(
    statement: &erp_supply::entity::supplier_settlement::SupplierSettlementStatement,
    supplier: Option<String>,
    difference_count: usize,
    pending_count: usize,
) -> ObjectFact {
    let mut fact = ObjectFact::new(
        statement.base.id.clone(),
        format!("供应商结算单 {}", statement.statement_no),
        statement.prepared_by.clone(),
    );
    fact.push_counterparty_id(statement.supplier_id.to_string());
    fact.counterparty_label = supplier;
    fact.impact_summary = Some(settlement_review_instruction(difference_count, pending_count));
    fact
}
