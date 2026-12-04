//! 原商品列表聚合及同一 Executor 的 Mongo 执行。
use mongodb::bson::Document;
use persistence_core::{Executor, PageResult, Result};
use serde::Deserialize;

use super::CatalogRepository;
use super::product_pipeline::{product_candidate_pipeline, product_list_pipeline};
use crate::entity::catalog::Product;
use crate::repository::{CatalogExt, ProductFilter, ProductRow};

/// 采购责任筛选候选仅返回稳定身份。
#[derive(Debug, Deserialize)]
struct ProductCandidate {
    id: String,
}

/// 商品列表聚合分页结果。
#[derive(Debug, Default, Deserialize)]
struct ProductFacet {
    /// 当前页数据。
    items: Vec<ProductRow>,
    /// 总数聚合行。
    total: Vec<ProductTotal>,
}

/// 商品列表总数聚合行。
#[derive(Debug, Deserialize)]
struct ProductTotal {
    /// 符合筛选的商品数量。
    count: i64,
}

impl CatalogRepository<'_> {
    /// 准备商品列表候选时，读取已经满足完整筛选的商品身份，不生成页面、展示字段或总数。
    ///
    /// # 参数
    /// * `filter` - 已规范化且包含授权范围的完整商品筛选
    ///
    /// # 返回
    /// 返回至多 10001 个稳定身份，供调用方整体检查规模上限。
    ///
    /// # 错误
    /// 聚合、游标读取或投影反序列化失败时返回仓储错误。
    pub async fn product_candidate_ids(
        &self,
        filter: &ProductFilter,
        offerings: Document,
        executor: &mut dyn Executor,
    ) -> crate::Result<Vec<String>> {
        if let Some(scope) = &filter.scope {
            scope.ensure_current(executor)?;
        }

        let collection = self.db.collection::<Product>(<mongodb::Database as CatalogExt>::PRODUCTS);
        let mut pipeline = Vec::new();
        if let Some(scope) = &filter.scope {
            pipeline.extend_from_slice(scope.stages());
        }
        pipeline.extend(product_candidate_pipeline(filter, offerings));
        let rows = persistence_core::aggregate::rows(
            &collection.clone_with_type::<ProductCandidate>(),
            pipeline,
            executor,
        )
        .await?;

        if let Some(scope) = &filter.scope {
            scope.ensure_current(executor)?;
        }
        Ok(rows.into_iter().map(|row| row.id).collect())
    }
    /// 处理商品列表时，分页查询商品及当前启用 SKU 的聚合筛选结果。
    ///
    /// 统一关键字覆盖商品编号/名称与 SKU 编号/名称/规格/条码；上架状态、
    /// 供给覆盖和销售价区间均按当前启用 SKU 实时派生，不在商品主表冗余落库。
    ///
    /// # 参数
    /// * `filter` - 商品、当前修订与 SKU 聚合筛选条件
    ///
    /// # 返回
    /// 返回当前页商品投影与满足筛选条件的总数。
    ///
    /// # 错误
    /// MongoDB 聚合、游标读取或结果反序列化失败时返回错误。
    pub async fn product_page(
        &self,
        filter: &ProductFilter,
        offerings: Document,
        executor: &mut dyn Executor,
    ) -> crate::Result<PageResult<ProductRow>> {
        if let Some(scope) = &filter.scope {
            scope.ensure_current(executor)?;
        }

        let mut pipeline = Vec::new();
        if let Some(scope) = &filter.scope {
            pipeline.extend_from_slice(scope.stages());
        }
        pipeline.extend(product_list_pipeline(filter, offerings));
        let facet = self.aggregate_products(pipeline, executor).await?;

        if let Some(scope) = &filter.scope {
            scope.ensure_current(executor)?;
        }
        Ok(PageResult { items: facet.items, total: facet.total.first().map_or(0, |row| row.count) })
    }

    // 调用此入口时，执行商品列表类型化聚合并收集唯一的 facet 结果。
    async fn aggregate_products(
        &self,
        pipeline: Vec<Document>,
        executor: &mut dyn Executor,
    ) -> Result<ProductFacet> {
        let collection = self.db.collection::<Product>(<mongodb::Database as CatalogExt>::PRODUCTS);
        let rows = persistence_core::aggregate::rows(
            &collection.clone_with_type::<ProductFacet>(),
            pipeline,
            executor,
        )
        .await?;
        Ok(rows.into_iter().next().unwrap_or_default())
    }
}
