//! 回款、分录、子账与核销的财务来源投影。
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};

use super::{first, lookup};
use crate::dto::receivable::CustomerReceiptListQuery;
use crate::repository::ReceivableExt;

/// 处理回款核销份额前，沿分录和应收子账确认真实销售来源；无法解析的引用不授予份额资格。
pub fn allocation_lookup(
    query: &CustomerReceiptListQuery,
    sales_sources: Vec<Document>,
    summary: bool,
) -> Document {
    let mut stages = vec![
        doc! { "$match": { "deleted_at": 0_i64, "$expr": { "$eq": ["$customer_receipt_id", "$$receipt"] } } },
        lookup(
            Database::RECEIVABLE_ENTRIES,
            "receivable_entry_id",
            "id",
            "scope_entry",
            doc! {},
            doc! { "id": 1, "receivable_account_id": 1 },
        ),
        doc! { "$set": { "scope_account_id": first("scope_entry.receivable_account_id") } },
        lookup(
            Database::RECEIVABLE_ACCOUNTS,
            "scope_account_id",
            "id",
            "scope_account",
            doc! {},
            doc! { "id": 1, "sales_order_id": 1 },
        ),
        doc! { "$set": { "scope_order_id": first("scope_account.sales_order_id") } },
    ];
    stages.extend(sales_sources);

    let mut project = doc! { "_id": 0, "id": 1, "order": "$scope_order_id", "owner": "$scope_source.owner_user_id", "source_version": "$scope_source.version",
    "exists": { "$ne": [{ "$ifNull": ["$scope_source.id", Bson::Null] }, Bson::Null] },
    "matched": "$scope_source_allowed", "scope_match": scope_match(query, "$scope_account_id", "$scope_order_id") };
    if summary {
        project.insert("allocated_amount", 1);
        project.insert("allocation_action", 1);
    }
    stages.push(doc! { "$project": project });
    doc! { "$lookup": { "from": Database::RECEIPT_ALLOCATIONS, "let": { "receipt": "$id" }, "pipeline": stages, "as": "scope_links" } }
}

/// 按应收子账搜索回款时联查拟核销分录，使具备整账资格的草稿也能命中，不将拟核销当作过账份额。
pub fn pending_lookup(query: &CustomerReceiptListQuery) -> Document {
    let stages = vec![
        doc! { "$match": { "deleted_at": 0_i64, "$expr": { "$in": ["$id", "$$entries"] } } },
        lookup(
            Database::RECEIVABLE_ACCOUNTS,
            "receivable_account_id",
            "id",
            "scope_account",
            doc! {},
            doc! { "id": 1, "sales_order_id": 1 },
        ),
        doc! { "$match": { "scope_account.0": { "$exists": true } } },
        doc! { "$set": { "scope_order_id": first("scope_account.sales_order_id") } },
        doc! { "$match": { "$expr": scope_match(query, "$receivable_account_id", "$scope_order_id") } },
        doc! { "$project": { "_id": 0, "id": 1 } },
    ];
    doc! { "$lookup": { "from": Database::RECEIVABLE_ENTRIES,
    "let": { "entries": { "$ifNull": ["$pending_allocations.receivable_entry_id", []] } },
    "pipeline": stages, "as": "scope_pending" } }
}

/// 筛选回款来源单据时交集匹配精确销售单与应收子账；结果只选择单据，不证明各核销份额可读。
fn scope_match(query: &CustomerReceiptListQuery, account: &str, order: &str) -> Bson {
    let mut conditions = Vec::<Bson>::new();
    if let Some(id) = &query.sales_order_id {
        conditions.push(doc! { "$eq": [order, id] }.into());
    }
    if let Some(id) = &query.receivable_account_id {
        conditions.push(doc! { "$eq": [account, id.as_ref()] }.into());
    }
    doc! { "$and": conditions }.into()
}

/// 准备回款当前页时仅投影公开行需要的主表字段，不对页外单据装配分配详情。
pub fn projection() -> Document {
    doc! { "_id": 0, "id": 1, "status": 1, "receipt_no": 1, "counterparty_party_id": 1, "customer_id": 1,
    "received_at": 1, "amount": 1, "bank_reference": 1, "version": 1, "created_at": 1, "pending_allocations": 1 }
}
