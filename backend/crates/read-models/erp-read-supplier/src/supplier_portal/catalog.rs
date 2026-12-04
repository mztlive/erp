//! 本供应商定向开放目录的允许列表读取入口。

use application_core::PageView;
use erp_identity::PortalActor;
use erp_read_catalog::portal_catalog::catalog_page;
use persistence_core::NoTransaction;

use super::repository::query::PortalQuery;
use super::{PortalCatalogSku, PortalListParams, SupplierPortalReadService};
use crate::Result;

impl SupplierPortalReadService {
    /// 处理门户定向开放目录时，读取当前供应商定向开放且仍有效的公司 SKU。
    ///
    /// # 参数
    /// `actor` 为可信供应商绑定；`params` 仅收窄开放目录。
    ///
    /// # 返回
    /// 同一资格过滤下的分页及总数，不包含销售价格或其他供应商。
    ///
    /// # 错误
    /// 分页非法、供应商失效或事实查询失败时拒绝。
    pub async fn catalog(
        &self,
        actor: &PortalActor,
        params: &PortalListParams,
    ) -> Result<PageView<PortalCatalogSku>> {
        self.portal_supplier(actor, &mut NoTransaction).await?;
        let query = PortalQuery::new(params)?;
        let (items, total) = catalog_page(
            &self.db,
            &actor.supplier_id,
            query.q.as_deref(),
            query.skip,
            query.page_size,
            &mut NoTransaction,
        )
        .await?;
        Ok(PageView { items, total, page: query.page, page_size: query.page_size })
    }
}
