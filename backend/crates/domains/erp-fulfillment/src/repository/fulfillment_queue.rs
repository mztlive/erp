//! 履约责任队列使用的本域读取投影。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};

use crate::repository::FulfillmentExt;
const PURCHASE_RECEIPTS: &str = <Database as FulfillmentExt>::PURCHASE_RECEIPTS;
const DELIVERIES: &str = <Database as FulfillmentExt>::DELIVERIES;
const ELECTRONIC_DELIVERIES: &str = <Database as FulfillmentExt>::ELECTRONIC_DELIVERIES;
const SERVICE_FULFILLMENTS: &str = <Database as FulfillmentExt>::SERVICE_FULFILLMENTS;

pub fn purchase_receipt_lookup() -> Document {
    doc! {
        "$lookup": {
            "from": PURCHASE_RECEIPTS,
            "let": { "object_id": "$business_object_id", "object_type": "$business_object_type" },
            "pipeline": [
                {
                    "$match": {
                        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                        "status": "DRAFT",
                        "$expr": {
                            "$and": [
                                { "$eq": ["$$object_type", "purchase_receipt"] },
                                { "$eq": ["$id", "$$object_id"] },
                            ]
                        }
                    }
                },
                {
                    "$project": {
                        "_id": 0,
                        "operation_id": "$id",
                        "operation_type": { "$literal": "RECEIPT" },
                        "business_object_type": { "$literal": "purchase_receipt" },
                        "summary": "$receipt_no",
                        "edit_version": "$version",
                        "due_at": "$created_at",
                        "purchase_order_id": 1,
                        "warehouse_id": 1,
                        "expected_reason_code": { "$literal": "PURCHASE_RECEIPT_READY" },
                        "expected_owner_role": { "$literal": "warehouse_inbound_handler" },
                        "expected_responsibility_key": {
                            "$concat": ["warehouse:", { "$toString": "$warehouse_id" }, ":receipt"]
                        },
                    }
                },
            ],
            "as": "_purchase_receipt",
        }
    }
}

pub fn delivery_lookup() -> Document {
    doc! {
        "$lookup": {
            "from": DELIVERIES,
            "let": { "object_id": "$business_object_id", "object_type": "$business_object_type" },
            "pipeline": [
                {
                    "$match": {
                        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                        "status": "DRAFT",
                        "$expr": {
                            "$and": [
                                { "$eq": ["$$object_type", "delivery"] },
                                { "$eq": ["$id", "$$object_id"] },
                            ]
                        }
                    }
                },
                {
                    "$project": {
                        "_id": 0,
                        "operation_id": "$id",
                        "operation_type": "$delivery_type",
                        "business_object_type": { "$literal": "delivery" },
                        "summary": "$delivery_no",
                        "edit_version": "$version",
                        "due_at": "$created_at",
                        "purchase_order_id": 1,
                        "sales_order_id": 1,
                        "warehouse_id": 1,
                        "tracking_entries": 1,
                        "expected_reason_code": {
                            "$cond": [
                                { "$eq": ["$delivery_type", "WAREHOUSE_SHIP"] },
                                "WAREHOUSE_DELIVERY_READY",
                                "SUPPLIER_DIRECT_DELIVERY_READY",
                            ]
                        },
                        "expected_owner_role": {
                            "$cond": [
                                { "$eq": ["$delivery_type", "WAREHOUSE_SHIP"] },
                                "warehouse_outbound_handler",
                                "purchase_order_owner",
                            ]
                        },
                        "expected_responsibility_key": {
                            "$cond": [
                                { "$eq": ["$delivery_type", "WAREHOUSE_SHIP"] },
                                {
                                    "$concat": [
                                        "warehouse:",
                                        { "$toString": "$warehouse_id" },
                                        ":warehouse_ship",
                                    ]
                                },
                                { "$concat": ["purchase_order:", { "$toString": "$purchase_order_id" }] },
                            ]
                        },
                    }
                },
            ],
            "as": "_delivery",
        }
    }
}

pub fn electronic_delivery_lookup() -> Document {
    doc! {
        "$lookup": {
            "from": ELECTRONIC_DELIVERIES,
            "let": { "object_id": "$business_object_id", "object_type": "$business_object_type" },
            "pipeline": [
                {
                    "$match": {
                        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                        "status": "DRAFT",
                        "$expr": {
                            "$and": [
                                { "$eq": ["$$object_type", "electronic_delivery"] },
                                { "$eq": ["$id", "$$object_id"] },
                            ]
                        }
                    }
                },
                {
                    "$project": {
                        "_id": 0,
                        "operation_id": "$id",
                        "operation_type": { "$literal": "ELECTRONIC" },
                        "business_object_type": { "$literal": "electronic_delivery" },
                        "summary": "$fulfillment_no",
                        "edit_version": "$version",
                        "due_at": "$occurred_at",
                        "purchase_order_id": 1,
                        "sales_order_line_id": 1,
                        "purchase_line_sales_allocation_id": 1,
                        "quantity": { "$toString": "$quantity" },
                        "result": 1,
                        "expected_reason_code": { "$literal": "ELECTRONIC_DELIVERY_READY" },
                        "expected_owner_role": { "$literal": "purchase_order_owner" },
                        "expected_responsibility_key": {
                            "$concat": ["purchase_order:", { "$toString": "$purchase_order_id" }]
                        },
                    }
                },
            ],
            "as": "_electronic_delivery",
        }
    }
}

pub fn service_fulfillment_lookup() -> Document {
    doc! {
        "$lookup": {
            "from": SERVICE_FULFILLMENTS,
            "let": { "object_id": "$business_object_id", "object_type": "$business_object_type" },
            "pipeline": [
                {
                    "$match": {
                        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                        "status": "DRAFT",
                        "$expr": {
                            "$and": [
                                { "$eq": ["$$object_type", "service_fulfillment"] },
                                { "$eq": ["$id", "$$object_id"] },
                            ]
                        }
                    }
                },
                {
                    "$project": {
                        "_id": 0,
                        "operation_id": "$id",
                        "operation_type": { "$literal": "SERVICE" },
                        "business_object_type": { "$literal": "service_fulfillment" },
                        "summary": "$fulfillment_no",
                        "edit_version": "$version",
                        "due_at": "$occurred_at",
                        "purchase_order_id": 1,
                        "sales_order_line_id": 1,
                        "purchase_line_sales_allocation_id": 1,
                        "quantity": { "$toString": "$quantity" },
                        "result": 1,
                        "expected_reason_code": { "$literal": "SERVICE_FULFILLMENT_READY" },
                        "expected_owner_role": { "$literal": "purchase_order_owner" },
                        "expected_responsibility_key": {
                            "$concat": ["purchase_order:", { "$toString": "$purchase_order_id" }]
                        },
                    }
                },
            ],
            "as": "_service_fulfillment",
        }
    }
}
