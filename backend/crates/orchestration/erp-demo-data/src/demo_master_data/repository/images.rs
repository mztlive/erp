//! 读取演示商品当前修订，构造保留人工维护值的补图输入。
use erp_catalog::entity::catalog::Product;
use erp_catalog::{CatalogExt, UpdateProductRequest};
use mongodb::Database;
use mongodb::bson::doc;
use persistence_core::Executor;

use super::super::image_request;
use crate::Result;

// 在调用方执行器中读取已获更新权限商品的当前修订、媒体及启用 SKU，构造保留字段和版本的补图请求；缺失修订、读取失败或规格签名无效时停止。
pub(in crate::demo_master_data) async fn update_request(
    db: &Database,
    product: &Product,
    executor: &mut dyn Executor,
) -> Result<UpdateProductRequest> {
    let revision_id = product
        .stable
        .current_revision_id
        .as_deref()
        .ok_or_else(crate::errors::messages::demo_master_data::product_missing)?;
    let revision = db
        .product_revisions()
        .find_by_id(revision_id, executor)
        .await?
        .ok_or_else(crate::errors::messages::demo_master_data::update_request_product_not_found)?;
    let media =
        db.product_revision_medias().find_many(doc! {"product_revision_id": revision_id}, executor).await?;

    let skus = db.skus().find_many(doc! {"product_id": product.base.id.as_str()}, executor).await?;
    let mut inputs = Vec::new();
    for sku in skus.into_iter().filter(|sku| sku.is_active()) {
        let id = sku
            .stable
            .current_revision_id
            .as_deref()
            .ok_or_else(crate::errors::messages::demo_master_data::sku_missing)?;
        let current = db
            .sku_revisions()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::errors::messages::demo_master_data::sku_not_found)?;
        inputs.push(image_request::sku_input(&sku, &current)?);
    }
    Ok(image_request::product_request(product, &revision, &media, inputs))
}
