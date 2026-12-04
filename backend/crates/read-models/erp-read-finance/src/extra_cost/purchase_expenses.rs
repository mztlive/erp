use erp_core::money::Amount;
use erp_finance::dto::extra_cost::{ExtraCostSource, ExtraCostStatus, SalesExtraCostView};
use erp_finance::entity::cost::{ExtraCostCategory, business_day_start};
use erp_procurement::entity::purchase_order::{
    PurchaseExpenseCategory, PurchaseExpenseOccurrence, PurchaseOrder, PurchaseOrderRevisionLine,
};
use erp_procurement::service::purchase_order::expense_lines::{ExpenseLine, PurchaseExpenseFacts};

pub(super) fn purchase_expense_views(facts: &PurchaseExpenseFacts) -> Vec<SalesExtraCostView> {
    facts
        .active_lines()
        .map(|(order, line)| match line {
            ExpenseLine::Pending(line) => pending_view(order, line),
            ExpenseLine::Occurred(row) => occurred_view(order, row),
        })
        .collect()
}

fn pending_view(order: &PurchaseOrder, line: &PurchaseOrderRevisionLine) -> SalesExtraCostView {
    let expense = line.expense.as_ref().expect("调用方已筛选费用行");
    SalesExtraCostView {
        source: ExtraCostSource::PurchaseExpense,
        id: expense.expense_line_id.clone(),
        category: extra_cost_category(expense.category),
        description: expense.description.clone(),
        gross_amount: line.gross_amount,
        net_amount: line.net_amount,
        input_tax_rate: line.input_tax_rate.unwrap_or_else(|| "0".parse().expect("零税率合法")),
        status: ExtraCostStatus::Pending,
        occurred_at: None,
        sales_order_line_id: expense.sales_order_line_id.as_ref().map(ToString::to_string),
        supplier_id: Some(order.supplier_id.to_string()),
        purchase_order_id: Some(order.base.id.clone()),
        purchase_no: Some(order.purchase_no.clone()),
        evidence_attachment_id: None,
        reduced_gross_amount: Amount::zero(),
        remaining_gross_amount: line.gross_amount,
        reductions: Vec::new(),
    }
}

fn occurred_view(order: &PurchaseOrder, occurrence: &PurchaseExpenseOccurrence) -> SalesExtraCostView {
    SalesExtraCostView {
        source: ExtraCostSource::PurchaseExpense,
        id: occurrence.expense_line_id.clone(),
        category: extra_cost_category(occurrence.expense.category),
        description: occurrence.expense.description.clone(),
        gross_amount: occurrence.gross_amount,
        net_amount: occurrence.net_amount,
        input_tax_rate: occurrence.input_tax_rate,
        status: ExtraCostStatus::Occurred,
        occurred_at: Some(business_day_start(occurrence.occurred_on)),
        sales_order_line_id: occurrence.expense.sales_order_line_id.as_ref().map(ToString::to_string),
        supplier_id: Some(order.supplier_id.to_string()),
        purchase_order_id: Some(order.base.id.clone()),
        purchase_no: Some(order.purchase_no.clone()),
        evidence_attachment_id: Some(occurrence.evidence_attachment_id.to_string()),
        reduced_gross_amount: Amount::zero(),
        remaining_gross_amount: occurrence.gross_amount,
        reductions: Vec::new(),
    }
}

/// 处理销售附加费用时，采购费用类别映射为成本费用类别（稳定代码一致）。
///
/// # 参数
/// * `category` - 采购费用类别
///
/// # 返回
/// 返回同代码的附加费用类别。
pub fn extra_cost_category(category: PurchaseExpenseCategory) -> ExtraCostCategory {
    match category {
        PurchaseExpenseCategory::Logistics => ExtraCostCategory::Logistics,
        PurchaseExpenseCategory::Printing => ExtraCostCategory::Printing,
        PurchaseExpenseCategory::Storage => ExtraCostCategory::Storage,
        PurchaseExpenseCategory::Delivery => ExtraCostCategory::Delivery,
        PurchaseExpenseCategory::PlatformTech => ExtraCostCategory::PlatformTech,
        PurchaseExpenseCategory::OfflineService => ExtraCostCategory::OfflineService,
        PurchaseExpenseCategory::Other => ExtraCostCategory::Other,
    }
}

#[cfg(test)]
mod tests;
