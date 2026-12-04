//! 读取当前 SKU 的商品类型和从当前分类到根的有序链。

use std::collections::HashMap;

use erp_core::ids::ProductCategoryId;
use mongodb::Database;
use persistence_core::Executor;

use super::procurement_facts::{ProcurementProductFact, ProcurementRevisionFact, ProcurementSkuFact};
use crate::{CatalogExt, ProductKind, Result};
mod category_chain;
use category_chain::CategoryChainCache;

pub struct SkuCategoryReader<'a> {
    products: HashMap<String, ProcurementProductFact>,
    revisions: HashMap<String, ProcurementRevisionFact>,
    categories: CategoryChainCache<'a>,
    executor: &'a mut dyn Executor,
}

impl<'a> SkuCategoryReader<'a> {
    /// 沿当前执行器批量预读商品、当前修订及分类。未缓存的分类按 SKU 读取。
    pub async fn load(
        db: &'a Database,
        product_ids: &[String],
        executor: &'a mut dyn Executor,
    ) -> Result<Self> {
        let products = db.catalog().procurement_products(product_ids, executor).await?;
        let revision_ids = products.iter().filter_map(|p| p.current_revision_id.clone()).collect::<Vec<_>>();
        let revisions = db.catalog().procurement_revisions(&revision_ids, executor).await?;
        let mut categories = CategoryChainCache::new(db);
        let _ = categories.prefetch(revisions.iter().map(|row| row.category_id.as_str()), executor).await;
        Ok(Self {
            products: products.into_iter().map(|row| (row.id.clone(), row)).collect(),
            revisions: revisions.into_iter().map(|row| (row.id.clone(), row)).collect(),
            categories,
            executor,
        })
    }

    /// 返回 SKU 当前所属商品的类型和分类链。单个关联缺失或分类链读取失败时跳过该 SKU。
    pub async fn category(
        &mut self,
        sku: &ProcurementSkuFact,
    ) -> Option<(ProductKind, Vec<ProductCategoryId>)> {
        let product = self.products.get(&sku.product_id)?;
        let revision = self.revisions.get(product.current_revision_id.as_deref()?)?;
        let chain = self.categories.ids(&revision.category_id, self.executor).await.ok()?;
        Some((product.product_kind, chain))
    }
}
