//! 资金子账的列表条件和最小分页字段。
use mongodb::bson::{Document, doc};

use crate::dto::payable::PayableAccountListQuery;
use crate::dto::receivable::ReceivableAccountListQuery;
use crate::repository::{PayableAccountFilter, ReceivableAccountFilter};

/// 应用应收与应付子账筛选时，保留应收领域原业务条件，分页由最终范围管道执行。
pub fn receivable_filter(
    query: &ReceivableAccountListQuery,
    keyword_ids: Option<Vec<String>>,
) -> ReceivableAccountFilter {
    ReceivableAccountFilter {
        keyword_ids,
        account_id: query.account_id.clone(),
        customer_id: query.customer_id.clone(),
        counterparty_party_id: query.counterparty_party_id.clone(),
        status: query.status,
        sales_order_id: query.sales_order_id.clone(),
        sort_by: Some(query.paging.sort_by.to_string()),
        sort_ascending: matches!(query.paging.sort_dir, application_core::SortDir::Asc),
        ..Default::default()
    }
}

/// 应用应收与应付子账筛选时，保留应付领域业务条件，不把来源授权解释放入财务领域仓储。
pub fn payable_filter(
    query: &PayableAccountListQuery,
    keyword_ids: Option<Vec<String>>,
) -> PayableAccountFilter {
    PayableAccountFilter {
        source_document_id: query.source_document_id.clone(),
        keyword_ids,
        supplier_id: query.supplier_id.clone(),
        source_type: query.source_type,
        status: query.status,
        page: query.paging.page,
        page_size: query.paging.page_size,
        sort_by: Some(query.paging.sort_by.to_string()),
        sort_ascending: matches!(query.paging.sort_dir, application_core::SortDir::Asc),
    }
}

/// 组装应收与应付子账的聚合管道时，当前页投影沿用财务领域列表字段，附带最小真实来源事实。
pub fn account_projection() -> Document {
    doc! { "_id": 0, "id": 1, "status": 1, "current_revision_id": 1,
    "created_by": 1, "updated_by": 1, "sales_order_id": 1, "account_seq": 1,
    "source_document_id": 1, "source_type": 1, "supplier_id": 1,
    "customer_id": 1, "counterparty_party_id": 1, "gross_total": 1,
    "settled_total": 1, "open_total": 1, "over_settled_total": 1, "invoiceable_total": 1,
    "invoiced_total": 1, "open_invoiceable_total": 1, "over_invoiced_total": 1,
    "version": 1, "created_at": 1, "_source": 1 }
}
