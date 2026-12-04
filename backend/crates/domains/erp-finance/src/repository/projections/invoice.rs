//! 发票主表的查询条件和结果字段。
use mongodb::bson::{Document, doc};
use persistence_core::QueryFilter;

use crate::repository::InvoiceFilter;

/// 生成发票授权分页展示时，当前页保留原票面字段；完整分配仅解码当前页，再执行原金额裁剪。
pub fn item_projection() -> Document {
    let mut projection = doc! { "_id": 0, "sales": "$_sales", "purchase": "$_purchase", "whole": "$_whole",
    "sales_matched": "$_sales_sources.key", "purchase_matched": "$_purchase_sources.key" };
    for field in [
        "id",
        "status",
        "current_revision_id",
        "created_by",
        "updated_by",
        "invoice_direction",
        "invoice_kind",
        "party_id",
        "invoice_code",
        "invoice_no",
        "invoice_date",
        "gross_amount",
        "net_amount",
        "tax_amount",
        "rounding_adjustment_amount",
        "rounding_reason",
        "sales_invoice_request_id",
        "original_invoice_id",
        "version",
        "created_at",
    ] {
        projection.insert(field, 1);
    }
    projection
}

/// 应用发票授权分页筛选时，登记人直接收窄发票主表，未命中的发票不读取分配与真实来源。
pub fn header_filter(filter: &InvoiceFilter, operators: Option<&[String]>) -> Document {
    let mut document = filter.to_doc();
    if let Some(ids) = operators {
        document.insert("created_by", doc! { "$in": ids });
    }
    document
}
