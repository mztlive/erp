//! 为商品页面与销售资格消费方装配同一跨域查询提供方。
use async_trait::async_trait;
use erp_catalog::ports::supply::CatalogSupplyQueryPort;
use erp_catalog::repository::{CatalogExt, ProductFilter, ProductRow, SellableSkuFilter, SellableSkuRow};
use erp_core::common::time::BusinessDate;
use erp_read_catalog::catalog_supply::CatalogSupplyRepository;
use erp_supplier_catalog::sellable_projection_refresh::SellableProjectionRefresher;
use erp_supply::repository::supplier_offering::catalog_lookup::{
    product_sku_offering_lookup, sellable_offering_lookup,
};
use persistence_core::{Executor, PageResult, Result};

/// 把目录消费方 Port 接到跨域读取，仅在快照之外协调投影追平。
pub struct MongoCatalogSupplyQuery {
    db: mongodb::Database,
}
impl MongoCatalogSupplyQuery {
    /// 绑定数据库；构造不读取事实。
    /// 返回未执行 I/O 的查询提供方。
    pub fn new(db: mongodb::Database) -> Self {
        Self { db }
    }
}
#[async_trait]
impl CatalogSupplyQueryPort for MongoCatalogSupplyQuery {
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
        // 快照看不到事务外刚更新的投影，直接用同一快照聚合商品和供给事实。
        let projection_ready = if filter.eligibility_as_of == BusinessDate::today()
            && !executor.boundary().is_some_and(|boundary| boundary.is_snapshot())
        {
            SellableProjectionRefresher::new(self.db.clone()).catch_up().await?
        } else {
            false
        };
        query.search_sellable_skus(filter, restrict.as_deref(), projection_ready, executor).await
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
