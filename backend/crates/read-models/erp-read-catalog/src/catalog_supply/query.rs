//! 商品中心在读取快照内组合商品与供给仓储。
use async_trait::async_trait;
use erp_catalog::ports::supply::CatalogSupplyQueryPort;
use erp_catalog::repository::{CatalogExt, ProductFilter, ProductRow, SellableSkuFilter, SellableSkuRow};
use erp_core::common::time::BusinessDate;
use erp_supply::repository::supplier_offering::catalog_lookup::{
    product_sku_offering_lookup, sellable_offering_lookup,
};
use persistence_core::{Executor, PageResult, Result};

use super::CatalogSupplyRepository;

/// 在原快照中读取当前商品与实际供给。
pub(crate) struct CatalogSupplyQuery {
    db: mongodb::Database,
}
impl CatalogSupplyQuery {
    /// 绑定数据库；构造不读取事实。
    /// 返回未执行 I/O 的查询提供方。
    pub(crate) fn new(db: mongodb::Database) -> Self {
        Self { db }
    }
}
#[async_trait]
impl CatalogSupplyQueryPort for CatalogSupplyQuery {
    async fn product_candidate_ids(
        &self,
        filter: &ProductFilter,
        executor: &mut dyn Executor,
    ) -> erp_catalog::Result<Vec<String>> {
        self.db.catalog().product_candidate_ids(filter, product_sku_offering_lookup(), executor).await
    }
    async fn product_page(
        &self,
        filter: &ProductFilter,
        executor: &mut dyn Executor,
    ) -> erp_catalog::Result<PageResult<ProductRow>> {
        self.db.catalog().product_page(filter, product_sku_offering_lookup(), executor).await
    }
    async fn search_sellable_skus(
        &self,
        filter: &SellableSkuFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<SellableSkuRow>> {
        let query = CatalogSupplyRepository::new(&self.db);
        let restrict = query.sellable_sku_scope(filter, executor).await?;
        if restrict.as_ref().is_some_and(Vec::is_empty) {
            return Ok(PageResult { items: Vec::new(), total: 0 });
        }
        query.search_sellable_skus(filter, restrict.as_deref(), false, executor).await
    }
    async fn find_sellable_sku_refs(
        &self,
        refs: &[(String, String)],
        date: BusinessDate,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SellableSkuRow>> {
        self.db.catalog().find_sellable_sku_refs(refs, date, sellable_offering_lookup(date), executor).await
    }
    async fn find_sellable_skus_by_ids(
        &self,
        sku_ids: &[String],
        date: BusinessDate,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SellableSkuRow>> {
        self.db
            .catalog()
            .find_sellable_skus_by_ids(sku_ids, date, sellable_offering_lookup(date), executor)
            .await
    }
}
