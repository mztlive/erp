//! 履约责任队列使用的本域读取投影。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};

use crate::repository::PayableExt;
// 依据来源采购单分录汇总 APPLY − REVERSE，与正式履约校验使用同一事实链。
// 返回聚合阶段；没有付款事实时由外层补 Decimal 零。
//
// 返回写入 `_gate_payments` 的 `$lookup` 阶段。
pub fn payments_lookup() -> Document {
    doc! { "$lookup": {
        "from": <Database as PayableExt>::PAYABLE_ENTRIES,
        "let": { "purchase_order_id": "$operation.purchase_order_id" },
        "pipeline": [
            { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "$expr": { "$eq": ["$source_document_id", "$$purchase_order_id"] } } },
            allocation_lookup(),
            { "$unwind": "$_payments" },
            { "$group": { "_id": null, "paid": { "$sum": "$_payments.paid" } } },
        ],
        "as": "_gate_payments",
    } }
}

fn allocation_lookup() -> Document {
    doc! { "$lookup": {
        "from": <Database as PayableExt>::PAYMENT_ALLOCATIONS,
        "let": { "entry_id": "$id" },
        "pipeline": [
            { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "$expr": { "$eq": ["$payable_entry_id", "$$entry_id"] } } },
            { "$group": { "_id": null, "paid": { "$sum": { "$cond": [
                { "$eq": ["$allocation_action", "apply"] }, "$allocated_amount",
                { "$multiply": ["$allocated_amount", -1] },
            ] } } } },
        ],
        "as": "_payments",
    } }
}
