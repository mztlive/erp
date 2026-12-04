//! 进项发票分配的财务字段、票头关联和汇总投影。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};

use crate::repository::ReceivableExt;

/// 组装进项发票分配的聚合管道时，票号与收票经办人取当前登记发票，缺失发票保留原空票号语义。
pub fn invoice_header_stages() -> Vec<Document> {
    vec![
        doc! { "$lookup": { "from": <Database as ReceivableExt>::INVOICES,
        "let": { "invoice_id": "$invoice_id" }, "pipeline": [
            { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "$expr": { "$eq": ["$id", "$$invoice_id"] } } },
            { "$project": { "_id": 0, "id": 1, "created_by": 1, "invoice_no": 1 } },
        ], "as": "_invoice" } },
        doc! { "$set": { "_invoice": { "$arrayElemAt": ["$_invoice", 0] } } },
    ]
}

/// 组装进项发票分配的聚合管道时，页面只携带当前分配实体、票号与已授权来源单号，保留原解码校验。
pub fn page_projection() -> Document {
    doc! { "_id": 0, "invoice_no": { "$ifNull": ["$_invoice.invoice_no", null] },
    "source_document_no": { "$ifNull": ["$_source.document_no", null] }, "item": {
        "id": "$id", "version": "$version", "created_at": "$created_at", "updated_at": "$updated_at",
        "deleted_at": "$deleted_at", "invoice_id": "$invoice_id", "payable_account_id": "$payable_account_id",
        "allocation_seq": "$allocation_seq", "allocation_action": "$allocation_action",
        "allocated_gross_amount": "$allocated_gross_amount", "allocated_net_amount": "$allocated_net_amount",
        "allocated_tax_amount": "$allocated_tax_amount", "reverses_allocation_id": "$reverses_allocation_id",
    } }
}

/// 汇总进项发票分配时，完整金额流只保留原求和必须字段，不传输全量分配实体。
pub fn summary_projection() -> Document {
    doc! { "_id": 0, "id": 1, "order": 1, "owner": { "$ifNull": ["$_source.owner_user_id", null] },
    "allocated_gross_amount": 1, "allocation_action": 1, "source_type": "$_account.source_type" }
}
