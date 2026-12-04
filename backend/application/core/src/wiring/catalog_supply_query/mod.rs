//! 为商品页面与销售资格消费方装配同一跨域查询提供方。
use async_trait::async_trait;
use erp_catalog::ports::supply::CatalogSupplyQueryPort;
use erp_catalog::repository::{ProductFilter, ProductRow, SellableSkuFilter, SellableSkuRow};
use erp_core::common::time::BusinessDate;
use erp_read_catalog::catalog_supply::CatalogSupplyQuery;
use erp_supplier_catalog::sellable_projection_refresh::SellableProjectionRefresher;
use persistence_core::{Executor, PageResult, Result};

/// 将目录查询端口接到商品读模型及可售投影编排。
pub struct MongoCatalogSupplyQuery {
    reads: CatalogSupplyQuery,
    projection: SellableProjectionRefresher,
}
impl MongoCatalogSupplyQuery {
    /// 绑定数据库；构造不读取事实。
    /// 返回未执行 I/O 的查询提供方。
    pub fn new(db: mongodb::Database) -> Self {
        Self { reads: CatalogSupplyQuery::new(db.clone()), projection: SellableProjectionRefresher::new(db) }
    }
}
#[async_trait]
impl CatalogSupplyQueryPort for MongoCatalogSupplyQuery {
    async fn product_candidate_ids(
        &self,
        filter: &ProductFilter,
        executor: &mut dyn Executor,
    ) -> erp_catalog::Result<Vec<String>> {
        self.reads.product_candidate_ids(filter, executor).await
    }
    async fn product_page(
        &self,
        filter: &ProductFilter,
        executor: &mut dyn Executor,
    ) -> erp_catalog::Result<PageResult<ProductRow>> {
        self.reads.product_page(filter, executor).await
    }
    async fn search_sellable_skus(
        &self,
        filter: &SellableSkuFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<SellableSkuRow>> {
        self.projection.search_sellable_skus(filter, executor).await
    }
    async fn find_sellable_sku_refs(
        &self,
        refs: &[(String, String)],
        date: BusinessDate,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SellableSkuRow>> {
        self.reads.find_sellable_sku_refs(refs, date, executor).await
    }
    async fn find_sellable_skus_by_ids(
        &self,
        sku_ids: &[String],
        date: BusinessDate,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SellableSkuRow>> {
        self.reads.find_sellable_skus_by_ids(sku_ids, date, executor).await
    }
}
