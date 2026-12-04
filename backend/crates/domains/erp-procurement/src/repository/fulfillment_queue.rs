//! 履约责任队列使用的本域读取投影。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};

use crate::repository::PurchaseOrderExt;
const PURCHASE_ORDERS: &str = <Database as PurchaseOrderExt>::PURCHASE_ORDERS;

pub fn purchase_order_lookup() -> Document {
    doc! {
        "$lookup": {
            "from": PURCHASE_ORDERS,
            "let": { "purchase_order_id": "$operation.purchase_order_id" },
            "pipeline": [
                {
                    "$match": {
                        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                        "$expr": { "$eq": ["$id", "$$purchase_order_id"] },
                    }
                },
                { "$project": { "_id": 0, "id": 1, "purchase_no": 1, "supplier_id": 1, "sales_order_id": 1, "current_revision_id": 1 } },
            ],
            "as": "_purchase_orders",
        }
    }
}

// 依据采购单当前版本查找未删除修订，只投影付款条件快照和含税金额。
//
// 返回写入 `_gate_revisions` 的 `$lookup` 阶段。
pub fn revision_lookup() -> Document {
    doc! { "$lookup": {
        "from": <Database as PurchaseOrderExt>::PURCHASE_ORDER_REVISIONS,
        "let": { "revision_id": "$_purchase_order.current_revision_id" },
        "pipeline": [
            { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "$expr": { "$eq": ["$id", "$$revision_id"] } } },
            { "$project": { "_id": 0, "payment_term_snapshot": 1, "gross_amount": 1 } },
        ],
        "as": "_gate_revisions",
    } }
}
