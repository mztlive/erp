//! 将付款申请冻结的销售来源转为审批简报。
use erp_finance::entity::payable::PaymentRequestSalesSource;
use erp_workflow::entity::approval_integration::display_snapshot::{
    ApprovalBriefSource, ApprovalRelatedSalesSnapshot,
};

use super::super::brief::{BRIEF_LINE_LIMIT, BriefLine, push_section};
use crate::Result;

/// 返回付款申请引用的精确销售版本简报。
pub fn sales_display(source: &PaymentRequestSalesSource) -> Result<ApprovalRelatedSalesSnapshot> {
    let preview = &source.preview;
    let document_no = preview
        .get("sales_order_no")
        .and_then(|value| value.as_str())
        .ok_or_else(crate::errors::payment_sales_preview_number_missing)?;
    let revision_no = preview
        .get("revision_no")
        .and_then(|value| value.as_u64())
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(crate::errors::payment_sales_preview_revision_missing)?;
    let all_lines = preview
        .get("lines")
        .and_then(|value| value.as_array())
        .ok_or_else(crate::errors::payment_sales_preview_lines_missing)?;

    let mut sections = Vec::new();
    push_section(&mut sections, "我方结算主体", Some(&source.payer_party_name), false);
    let lines = all_lines
        .iter()
        .take(BRIEF_LINE_LIMIT)
        .map(|line| BriefLine {
            title: line.get("item_name").and_then(|value| value.as_str()).unwrap_or("商品名称未保存").into(),
            quantity: line
                .get("gross_amount")
                .and_then(|value| value.as_str())
                .map(|amount| format!("销售成交金额 ¥{amount}")),
            due_label: None,
        })
        .collect();

    Ok(ApprovalRelatedSalesSnapshot {
        document_id: source.sales_order_id.clone(),
        document_no: document_no.into(),
        revision_id: source.sales_revision_id.clone(),
        revision_no,
        source: ApprovalBriefSource {
            customer: preview.get("customer_name").and_then(|value| value.as_str()).map(str::to_owned),
            amount_label: preview
                .pointer("/totals/gross")
                .and_then(|value| value.as_str())
                .map(|value| format!("¥{value}")),
            lines,
            more_count: u32::try_from(all_lines.len().saturating_sub(BRIEF_LINE_LIMIT)).unwrap_or(u32::MAX),
            submitter_name: None,
            list_summary: format!("销售正式版本 {revision_no}"),
            extra_sections: sections,
        },
    })
}
