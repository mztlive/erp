//! 履约责任队列使用的本域读取投影。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};

use crate::repository::WarehouseExt;
const WAREHOUSES: &str = <Database as WarehouseExt>::WAREHOUSES;
const WAREHOUSE_REVISIONS: &str = <Database as WarehouseExt>::WAREHOUSE_REVISIONS;

pub fn warehouse_lookup() -> Document {
    doc! {
        "$lookup": {
            "from": WAREHOUSES,
            "let": { "warehouse_id": "$operation.warehouse_id" },
            "pipeline": [
                {
                    "$match": {
                        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                        "$expr": { "$eq": ["$id", "$$warehouse_id"] },
                    }
                },
                {
                    "$lookup": {
                        "from": WAREHOUSE_REVISIONS,
                        "let": { "revision_id": "$current_revision_id", "warehouse_id": "$id" },
                        "pipeline": [
                            { "$match": {
                                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                                "$expr": { "$and": [
                                    { "$eq": ["$id", "$$revision_id"] },
                                    { "$eq": ["$warehouse_id", "$$warehouse_id"] },
                                ] },
                            } },
                            { "$project": { "_id": 0, "name": 1 } },
                        ],
                        "as": "_warehouse_name",
                    }
                },
                { "$project": {
                    "_id": 0,
                    "id": 1,
                    "warehouse_label": { "$ifNull": [
                        { "$arrayElemAt": ["$_warehouse_name.name", 0] },
                        "$warehouse_code",
                    ] },
                } },
            ],
            "as": "_warehouses",
        }
    }
}
