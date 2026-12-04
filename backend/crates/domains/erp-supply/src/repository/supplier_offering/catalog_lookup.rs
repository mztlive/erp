//! 供目录与销售查询组合的供给资格关联，仅返回供应商身份。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::common::time::{BusinessDate, Instant};
use mongodb::bson::{Bson, Document, doc};

use crate::entity::supplier_offering::{AvailabilityStatus, OfferingStatus};
use crate::repository::SupplierOfferingExt;

const SUPPLIER_OFFERINGS: &str = <mongodb::Database as SupplierOfferingExt>::SUPPLIER_OFFERINGS;
/// `supplier_offering_revision` 集合名（公司商品池资格依赖的当前供给修订）。
const SUPPLIER_OFFERING_REVISIONS: &str =
    <mongodb::Database as SupplierOfferingExt>::SUPPLIER_OFFERING_REVISIONS;
/// `supplier_offering_availability` 集合名（公司商品池资格依赖的实时可供投影）。
const SUPPLIER_OFFERING_AVAILABILITIES: &str =
    <mongodb::Database as SupplierOfferingExt>::SUPPLIER_OFFERING_AVAILABILITIES;

// 组装可售 SKU 的聚合管道时，关联业务日期有效的当前供应商供给条款修订。
//
// 调用参数：
// * `as_of` - 资格业务日期
// * `not_deleted` - 未软删除标记
//
// 返回保持既有字段与资格条件的聚合阶段。
fn sellable_offering_revision_lookup(as_of: &str, not_deleted: i64) -> Document {
    doc! {
        "$lookup": {
            "from": SUPPLIER_OFFERING_REVISIONS,
            "let": { "revision_id": "$current_revision_id" },
            "pipeline": [{
                "$match": {
                    "$expr": { "$eq": ["$id", "$$revision_id"] },
                    "deleted_at": not_deleted,
                    "valid_from": { "$lte": as_of },
                    "$or": [
                        { "valid_to": null },
                        { "valid_to": { "$gt": as_of } },
                    ]
                }
            }],
            "as": "revision"
        }
    }
}

// 组装可售 SKU 的聚合管道时，关联当前可供且可供数量为空或大于零的供给状态。
//
// 调用参数：
// * `not_deleted` - 未软删除标记
//
// 返回保持既有字段与资格条件的聚合阶段。
fn sellable_availability_lookup(not_deleted: i64) -> Document {
    let zero_quantity = Bson::Decimal128("0".parse().expect("零必须可转换为 MongoDB Decimal128"));
    doc! {
        "$lookup": {
            "from": SUPPLIER_OFFERING_AVAILABILITIES,
            "let": { "offering_id": "$id" },
            "pipeline": [{
                "$match": {
                    "$expr": { "$eq": ["$supplier_offering_id", "$$offering_id"] },
                    "deleted_at": not_deleted,
                    "availability_status": AvailabilityStatus::Available.as_str(),
                    "$and": [{ "$or": [
                        { "valid_until": null },
                        { "valid_until": { "$gt": Instant::now().unix_secs() } },
                    ] }],
                    "$or": [
                        { "available_quantity": null },
                        { "available_quantity": { "$gt": &zero_quantity } },
                    ],
                }
            }],
            "as": "availability"
        }
    }
}

// 依据原顺序关联启用供给、有效条款与实时可供状态。
//
// 调用参数：
// * `as_of` - 资格业务日期
// * `not_deleted` - 未软删除标记
//
// 返回保持既有字段与资格条件的聚合阶段。
pub fn sellable_offering_lookup(date: BusinessDate) -> Document {
    let as_of = date.to_string();
    let not_deleted = NOT_DELETED_TIMESTAMP_BSON;
    doc! {
        "$lookup": {
            "from": SUPPLIER_OFFERINGS,
            "let": { "sku_id": "$id" },
            "pipeline": [
                doc! {
                    "$match": {
                        "$expr": { "$eq": ["$sku_id", "$$sku_id"] },
                        "deleted_at": not_deleted,
                        "status": OfferingStatus::Active.as_str(),
                        "current_revision_id": { "$ne": null },
                    }
                },
                sellable_offering_revision_lookup(&as_of, not_deleted),
                doc! { "$unwind": "$revision" },
                sellable_availability_lookup(not_deleted),
                doc! { "$unwind": "$availability" },
                doc! { "$project": { "_id": 0, "supplier_id": 1 } },
            ],
            "as": "offerings"
        }
    }
}

// 组装商品列表的聚合管道时，读取 SKU 当前有效供给的供应商身份，保持既有状态及当前指针条件。
pub fn product_sku_offering_lookup() -> Document {
    let not_deleted = NOT_DELETED_TIMESTAMP_BSON;
    doc! { "$lookup": {
        "from": SUPPLIER_OFFERINGS,
        "let": { "sku_id": "$id" },
        "pipeline": [{ "$match": {
            "$expr": { "$eq": ["$sku_id", "$$sku_id"] },
            "deleted_at": not_deleted,
            "status": OfferingStatus::Active.as_str(),
            "current_revision_id": { "$ne": null },
        } }, { "$project": { "_id": 0, "supplier_id": 1 } }],
        "as": "offerings",
    } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supply_status_wire_values_stay_uppercase() {
        assert_eq!(OfferingStatus::Active.as_str(), "ACTIVE");
        assert_eq!(AvailabilityStatus::Available.as_str(), "AVAILABLE");
        assert_eq!(super::SUPPLIER_OFFERINGS, "supplier_offerings");
        assert_eq!(
            <mongodb::Database as crate::repository::SupplierOfferingExt>::SUPPLIER_OFFERING_REVISIONS,
            "supplier_offering_revisions"
        );
        assert_eq!(
            <mongodb::Database as crate::repository::SupplierOfferingExt>::SUPPLIER_OFFERING_AVAILABILITIES,
            "supplier_offering_availabilities"
        );
    }

    #[test]
    fn eligible_offerings_require_current_terms_and_availability() {
        let lookup = sellable_offering_lookup(BusinessDate::from_ymd(2026, 8, 8).unwrap()).to_string();
        for term in [
            "availability_status",
            "available_quantity",
            "AVAILABLE",
            "valid_from",
            "valid_until",
            "2026-08-08",
        ] {
            assert!(lookup.contains(term));
        }
    }
}
