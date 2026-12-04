//! 付款的核销来源、经办人筛选和最小页面字段。
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};

use super::{first, lookup};
use crate::repository::PayableExt;

/// 组装供应商付款的聚合管道时，核销通过应付分录和子账识别实际来源类型，身份相同不能跨域串权。
pub fn allocation_lookup(source_lookups: Vec<Document>) -> Document {
    let mut stages = vec![
        doc! { "$match": { "deleted_at": 0_i64, "$expr": { "$eq": ["$supplier_payment_id", "$$payment"] } } },
        lookup(
            Database::PAYABLE_ENTRIES,
            "payable_entry_id",
            "id",
            "scope_entry",
            doc! {},
            doc! { "id": 1, "payable_account_id": 1 },
        ),
        doc! { "$set": { "scope_account_id": first("scope_entry.payable_account_id") } },
        lookup(
            Database::PAYABLE_ACCOUNTS,
            "scope_account_id",
            "id",
            "scope_account",
            doc! {},
            doc! { "id": 1, "source_type": 1, "source_document_id": 1 },
        ),
        doc! { "$set": { "scope_source_id": first("scope_account.source_document_id"), "scope_source_type": first("scope_account.source_type") } },
    ];
    stages.extend(source_lookups);
    let projection = doc! { "_id": 0, "id": 1, "order": "$scope_order_id", "owner": "$scope_source.owner_user_id", "source_version": "$scope_source.version",
    "exists": { "$ne": [{ "$ifNull": ["$scope_source.id", Bson::Null] }, Bson::Null] }, "matched": "$scope_source_allowed" };
    stages.push(doc! { "$project": projection });
    doc! { "$lookup": { "from": Database::PAYMENT_ALLOCATIONS, "let": { "payment": "$id" }, "pipeline": stages, "as": "scope_links" } }
}

/// 组装供应商付款的聚合管道时，付款经办人来自已提交的不可变过账执行事实，不使用创建人或采购负责人替代。
pub fn operator_stages(operators: Option<&[String]>) -> Vec<Document> {
    let Some(operators) = operators else {
        return Vec::new();
    };
    vec![doc! { "$match": {
        "posted_by": { "$in": operators }, "posted_at": { "$exists": true, "$ne": Bson::Null },
        "status": { "$in": ["posted", "reversed"] }
    } }]
}

/// 处理供应商付款时，页内付款行仅装载正式裁剪所需主表字段。
pub fn projection() -> Document {
    doc! { "_id": 0, "id": 1, "status": 1, "payment_no": 1, "supplier_id": 1, "paid_at": 1,
    "amount": 1, "bank_reference": 1, "version": 1, "created_at": 1 }
}
