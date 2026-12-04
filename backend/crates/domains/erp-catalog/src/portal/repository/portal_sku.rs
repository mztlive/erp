//! 当前精确 SKU、商品修订及公共轮播主图的共享只读关联。

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, Result, aggregate};

use crate::CatalogExt;

// 沿两个稳定身份的当前指针取数，不接受不属于该身份的修订。
//
// 返回目录聚合阶段。只保留当前有效 SKU、商品、修订和计量单位。
fn current_catalog_facts() -> Vec<Document> {
    let mut pipeline =
        vec![doc! {"$match":{"sku.status":"active","sku.deleted_at":NOT_DELETED_TIMESTAMP_BSON}}];
    pipeline.extend(join(<Database as CatalogExt>::PRODUCTS, "sku.product_id", "product"));
    pipeline
        .push(doc! {"$match":{"product.status":"active","product.deleted_at":NOT_DELETED_TIMESTAMP_BSON}});

    pipeline.extend(join(<Database as CatalogExt>::SKU_REVISIONS, "sku.current_revision_id", "revision"));
    pipeline.push(doc! {"$match":{"revision.status":"active","revision.deleted_at":NOT_DELETED_TIMESTAMP_BSON,"$expr":{"$eq":["$revision.sku_id","$sku.id"]}}});

    pipeline.extend(join(
        <Database as CatalogExt>::PRODUCT_REVISIONS,
        "product.current_revision_id",
        "product_revision",
    ));
    pipeline.push(doc! {"$match":{"product_revision.status":"active","product_revision.deleted_at":NOT_DELETED_TIMESTAMP_BSON,"$expr":{"$eq":["$product_revision.product_id","$product.id"]}}});

    pipeline.extend(join(<Database as CatalogExt>::UNIT_OF_MEASURES, "sku.base_unit_id", "unit"));
    pipeline.push(doc! {"$match":{"unit.status":"active","unit.deleted_at":NOT_DELETED_TIMESTAMP_BSON}});
    pipeline.push(current_product_image());
    pipeline
}

// 组装门户商品与图片事实时，使用正式领域集合常量取得一对一展示事实。
//
// 调用参数：
// * `collection` - 正式领域集合名。
// * `local` - 本地关联字段。
// * `alias` - 展开后的字段名。
//
// 返回 `$lookup` 与 `$unwind` 两段。未命中关联会被展开丢掉。
fn join(collection: &str, local: &str, alias: &str) -> Vec<Document> {
    vec![
        doc! {"$lookup":{"from":collection,"localField":local,"foreignField":"id","as":alias}},
        doc! {"$unwind":format!("${alias}")},
    ]
}

// 处理门户商品与图片事实时，公共图片仅来自精确当前商品修订的首张轮播图，附件和历史修订不参与。
fn current_product_image() -> Document {
    doc! {"$lookup":{"from":<Database as CatalogExt>::PRODUCT_REVISION_MEDIAS,"let":{"revision_id":"$product_revision.id"},"pipeline":[{"$match":{"media_role":"carousel","deleted_at":NOT_DELETED_TIMESTAMP_BSON,"$expr":{"$eq":["$product_revision_id","$$revision_id"]}}},{"$sort":{"sort_order":1,"id":1}},{"$limit":1},{"$project":{"_id":0,"file_asset_id":1}}],"as":"product_image"}}
}

// 组装门户商品与图片事实的聚合管道时，目录和图片来源解析共用相同的允许列表，冻结两个身份及当前修订版本。
//
// 返回只含允许字段的 `$project` 阶段。
fn catalog_projection() -> Document {
    doc! {"$project":{"_id":0,"id":"$sku.id","sku_no":"$sku.sku_no","name":"$revision.name","specification_signature":"$sku.specification_signature","unit_id":"$unit.id","unit_name":"$unit.name","unit_precision":"$unit.quantity_scale","image_asset_id":"$revision.source_main_image_asset_id","product_image_asset_id":{"$ifNull":[{"$arrayElemAt":["$product_image.file_asset_id",0]},null]},"product_kind":"$product.product_kind","version":"$sku.version","product_id":"$product.id","listing_status":{"$ifNull":["$sku.listing_status","listed"]},"target_version":{"sku_version":"$sku.version","sku_revision_id":"$revision.id","sku_revision_version":"$revision.version","product_id":"$product.id","product_version":"$product.version","product_revision_id":"$product_revision.id","product_revision_version":"$product_revision.version","unit_id":"$unit.id","unit_version":"$unit.version"}}}
}

/// 供应商目录在已开放的 SKU 上关联当前可展示资料；失效指针或停用身份不会产生结果。
pub fn current_sku_lookup(q: Option<&str>) -> Document {
    let mut stages = vec![doc! {"$replaceWith":{"sku":"$$ROOT"}}];
    stages.extend(current_catalog_facts());
    if let Some(q) = q {
        let regex = regex::escape(q);
        stages.push(doc! {"$match":{"$or":[{"sku.sku_no":{"$regex":&regex,"$options":"i"}},{"revision.name":{"$regex":&regex,"$options":"i"}},{"sku.specification_signature":{"$regex":regex,"$options":"i"}}]}});
    }
    stages.push(catalog_projection());
    doc! {"from":<Database as CatalogExt>::SKUS,"localField":"sku_id","foreignField":"id","as":"sku","pipeline":stages}
}

/// 定向开放关系的管理视图保留已失效商品的关系身份，补齐存在的 SKU 与当前修订。
pub fn grant_sku_lookup() -> Document {
    doc! {"from":<Database as CatalogExt>::SKUS,"localField":"sku_id","foreignField":"id","as":"sku","pipeline":[
        {"$lookup":{"from":<Database as CatalogExt>::SKU_REVISIONS,"localField":"current_revision_id","foreignField":"id","as":"revision"}},
        {"$unwind":{"path":"$revision","preserveNullAndEmptyArrays":true}},
        {"$project":{"_id":0,"sku_no":1,"name":"$revision.name","specification":"$revision.specification"}}
    ]}
}

/// 精确读取当前启用的 SKU、商品、修订与计量单位；输出字段与目录一致。
pub async fn current_sku(db: &Database, id: &str, executor: &mut dyn Executor) -> Result<Option<Document>> {
    let mut stages = vec![doc! {"$match":{"id":id}}, doc! {"$replaceWith":{"sku":"$$ROOT"}}];
    stages.extend(current_catalog_facts());
    stages.push(catalog_projection());
    let rows =
        aggregate::rows(&db.skus().collection().clone_with_type::<Document>(), stages, executor).await?;
    Ok(rows.into_iter().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_lookup_resolves_an_exact_granted_sku_and_searches_before_projecting() {
        let lookup = current_sku_lookup(Some("S[1]"));
        assert_eq!(lookup.get_str("localField").unwrap(), "sku_id");
        assert_eq!(lookup.get_str("foreignField").unwrap(), "id");
        let stages = lookup.get_array("pipeline").unwrap();
        let filter = stages[stages.len() - 2].as_document().unwrap().get_document("$match").unwrap();
        let fields = filter.get_array("$or").unwrap();
        let sku_no = fields[0].as_document().unwrap().get_document("sku.sku_no").unwrap();
        assert_eq!(sku_no.get_str("$regex").unwrap(), r"S\[1\]");
        let projection = stages.last().unwrap().as_document().unwrap().get_document("$project").unwrap();
        assert!(!projection.contains_key("own_offering_id"));
        assert!(projection.contains_key("target_version"));
    }
}
