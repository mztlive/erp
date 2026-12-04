use application_core::AuditActor;
use persistence_core::Transactional;
use validator::Validate;

use super::InventoryLedgerReadService;
use erp_inventory::dto::{
    PageView, StockReservationListParams, StockReservationListQuery, StockReservationView,
};
use erp_inventory::ports::InventoryAction;
use erp_inventory::repository::prelude::*;
use erp_inventory::repository::{InventoryExt, InventorySearch, StockReservationFilter};
use erp_inventory::{Error, Result};

impl InventoryLedgerReadService {
    /// 追踪销售预占时，按仓库、SKU、状态和销售明细筛选；完整库存授权条件用于分页和计数，结果在原快照复验凭证后才交付。
    /// 分页或排序非法返回 `ValidationError`，账号失效返回 `Forbidden`；传播授权、商品匹配或仓储错误。
    #[tracing::instrument(
        name = "inventory.stock_reservation_list",
        skip_all,
        fields(layer = "service", domain = "inventory", operation = "stock_reservation_list")
    )]
    pub async fn stock_reservation_list(
        &self,
        params: &StockReservationListParams,
        actor: &AuditActor,
    ) -> Result<PageView<StockReservationView>> {
        params.validate()?;
        let query = params.normalized()?;
        let page_no = query.paging.page;
        let page_size = query.paging.page_size;

        let db = self.db.clone();
        let authorization_port = std::sync::Arc::clone(&self.authorization);
        let catalog = std::sync::Arc::clone(&self.catalog_facts);
        let actor = actor.clone();
        let client = db.client().clone();
        let page = client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let authorization = authorization_port
                        .authorize(&actor, InventoryAction::ReservationList, executor)
                        .await?;
                    if !authorization.actor_is_active() {
                        return Err(crate::errors::stock_reservation_list_inventory_read_forbidden());
                    }

                    let search = super::search::sku_filter(
                        catalog.as_ref(),
                        query.q.as_deref(),
                        query.sku_id.as_ref(),
                        executor,
                    )
                    .await?;
                    let filter = reservation_filter(query, search);
                    let page = db
                        .stock_reservations()
                        .search_authorized_stock_reservations(
                            &filter,
                            authorization.query(InventoryAction::ReservationList),
                            executor,
                        )
                        .await?;

                    authorization.validate(executor).await?;
                    Ok::<_, Error>(page)
                })
            })
            .await?;

        let items = page.items.into_iter().map(StockReservationView::from).collect();
        Ok(PageView { items, total: page.total, page: page_no, page_size })
    }
}

// 请求仓库仅收窄业务候选，完整权限由独立查询凭证限定。
fn reservation_filter(query: StockReservationListQuery, search: InventorySearch) -> StockReservationFilter {
    let (sort_by, sort_ascending) = query.paging.sort_selection();
    StockReservationFilter {
        search,
        warehouse_ids: query.warehouse_id.map(|id| vec![id]),
        sku_id: query.sku_id,
        status: query.status,
        sales_order_line_id: query.sales_order_line_id,
        page: query.paging.page,
        page_size: query.paging.page_size,
        sort_by,
        sort_ascending,
    }
}
