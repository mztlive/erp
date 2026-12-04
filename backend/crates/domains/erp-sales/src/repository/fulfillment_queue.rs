//! 履约责任队列使用的本域读取投影。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};

use crate::repository::SalesOrderExt;
const SALES_ORDERS: &str = <Database as SalesOrderExt>::SALES_ORDERS;

pub fn sales_order_lookup() -> Document {
    doc! {
        "$lookup": {
            "from": SALES_ORDERS,
            "let": { "sales_order_id": "$_source_sales_order_id" },
            "pipeline": [
                {
                    "$match": {
                        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                        "$expr": { "$eq": ["$id", "$$sales_order_id"] },
                    }
                },
                {
                    "$project": {
                        "_id": 0,
                        "id": 1,
                        "order_no": 1,
                        "customer_id": 1,
                        "settlement_party_id": 1,
                    }
                },
            ],
            "as": "_sales_orders",
        }
    }
}
