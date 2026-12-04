//! 门户定向开放关系的授权根与分页。商品域提供的关联只用于只读 lookup。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, PageResult, Result, aggregate};

use super::PortalSupplyExt;
use crate::repository::SupplierOfferingExt;

/// 在该供应商当前启用的开放关系上读取可报价商品；同供应商的供给以 ID 排序取第一项。
pub async fn catalog_page(
    db: &Database,
    supplier_id: &str,
    sku_lookup: Document,
    skip: i64,
    limit: u32,
    executor: &mut dyn Executor,
) -> Result<PageResult<Document>> {
    let stages = vec![
        doc! {"$match":{"supplier_id":supplier_id,"active":true,"deleted_at":NOT_DELETED_TIMESTAMP_BSON}},
        doc! {"$lookup":sku_lookup},
        doc! {"$unwind":"$sku"},
        doc! {"$replaceWith":"$sku"},
        doc! {"$lookup":{"from":<Database as SupplierOfferingExt>::SUPPLIER_OFFERINGS,"let":{"sku_id":"$id"},"pipeline":[{"$match":{"supplier_id":supplier_id,"deleted_at":NOT_DELETED_TIMESTAMP_BSON,"$expr":{"$eq":["$sku_id","$$sku_id"]}}},{"$sort":{"id":1}},{"$limit":1},{"$project":{"_id":0,"id":1}}],"as":"own_offering"}},
        doc! {"$set":{"own_offering_id":{"$ifNull":[{"$arrayElemAt":["$own_offering.id",0]},null]}}},
        doc! {"$unset":"own_offering"},
    ];
    aggregate::facet_page(
        &db.portal_quote_grants().collection().clone_with_type::<Document>(),
        stages,
        doc! {"sku_no":1,"id":1},
        skip,
        limit,
        executor,
    )
    .await
}

/// 在固定供应商的开放管理范围内补齐商品展示，缺失商品时保留可撤销的开放关系。
pub async fn grants_page(
    db: &Database,
    supplier_id: &str,
    sku_lookup: Document,
    pattern: Option<&str>,
    active: Option<bool>,
    page: (i64, u32),
    executor: &mut dyn Executor,
) -> Result<PageResult<Document>> {
    let mut filter = doc! {"supplier_id":supplier_id,"deleted_at":NOT_DELETED_TIMESTAMP_BSON};
    if let Some(active) = active {
        filter.insert("active", active);
    }
    let mut stages = vec![
        doc! {"$match":filter},
        doc! {"$lookup":sku_lookup},
        doc! {"$unwind":{"path":"$sku","preserveNullAndEmptyArrays":true}},
        doc! {"$project":{"_id":0,"id":1,"supplier_id":1,"sku_id":1,"active":1,"version":1,"sku_no":"$sku.sku_no","name":"$sku.name","specification":"$sku.specification"}},
    ];
    if let Some(pattern) = pattern {
        stages.push(doc! {"$match":{"$or":[{"sku_no":{"$regex":pattern,"$options":"i"}},{"name":{"$regex":pattern,"$options":"i"}},{"specification":{"$regex":pattern,"$options":"i"}}]}});
    }
    aggregate::facet_page(
        &db.portal_quote_grants().collection().clone_with_type::<Document>(),
        stages,
        doc! {"sku_no":1,"id":1},
        page.0,
        page.1,
        executor,
    )
    .await
}
