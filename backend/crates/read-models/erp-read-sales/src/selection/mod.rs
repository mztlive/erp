//! 销售选品册和方案的跨域授权读取。
mod list;
mod read;

use application_core::{AuditActor, PageView};
use erp_catalog::repository::CatalogExt;
use erp_core::common::time::BusinessDate;
use erp_permissions::sales_selection;
use erp_sales::dto::sales_selection::{
    SalesSelectionBookletListItemView, SalesSelectionBookletListParams, SalesSelectionBookletView,
    SalesSelectionProposalListItemView, SalesSelectionProposalListParams, SelectionSourceSkuView,
};
use erp_sales::repository::sales_selection::SalesSelectionDomainRepository;
use erp_sales::service::sales_selection::{SalesSelectionService, SelectionAccess};
use erp_supply::repository::supplier_offering::catalog_lookup::sellable_offering_lookup;
use list::{booklet_list_snapshot, owner_display_names, proposal_list_snapshot};
use mongodb::Database;
use persistence_core::{Executor, Transactional};

use crate::selection_pricing::enrich_selection_prices;
use crate::{Result, errors};
/// 在同一授权快照组合选品、目录来源与账号名称的读模型。
pub struct SalesSelectionReadService {
    db: Database,
    access: SelectionAccess,
}
impl SalesSelectionReadService {
    /// 为选品册和方案列表绑定销售授权与业务数据库。
    ///
    /// # 参数
    /// db 为原数据库，access 为选品授权。
    ///
    /// # 返回
    /// 不缓存授权结果的读取入口。
    ///
    /// 构造不执行 I/O。
    pub fn new(db: Database, access: SelectionAccess) -> Self {
        Self { db, access }
    }

    /// 打开销售选品册列表时，按已授权范围分页查询并补齐当前页负责人显示名，返回供后续请求回传的范围版本。
    ///
    /// 授权、计数与分页使用同一读取事务。
    ///
    /// # 参数
    /// * `params` - 筛选
    ///
    /// # 返回
    /// 返回分页与范围版本；当前页行带负责人显示名，不含筛选候选。
    ///
    /// # 错误
    /// 参数非法或范围变化。
    pub async fn booklet_list(
        &self,
        params: SalesSelectionBookletListParams,
        actor: AuditActor,
    ) -> Result<SelectionBookletListView> {
        let access = self.access.clone();
        let db = self.db.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { booklet_list_snapshot(&access, &db, &params, &actor, executor).await })
            })
            .await
    }

    /// 打开具体选品册时，沿同一快照授权并加载选品册，为可读详情补齐负责人、来源商品和参考价，交付前复验原凭证。
    ///
    /// 授权、负责人显示名、来源商品与详情共用同一快照执行器。
    ///
    /// # 参数
    /// * `id` - 选品册
    ///
    /// # 错误
    /// 不存在或无权查看。
    pub async fn booklet_detail(&self, id: &str, actor: &AuditActor) -> Result<SalesSelectionBookletView> {
        let db = self.db.clone();
        let access = self.access.clone();
        let authorization = access.authorization();
        let id = id.to_owned();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    read::checked(
                        &access,
                        &actor,
                        &sales_selection::BOOKLET_DETAIL,
                        executor,
                        move |scope, executor| {
                            Box::pin(async move {
                                let book = SalesSelectionDomainRepository::new(&db)
                                    .find_authorized_booklet(&id, scope, executor)
                                    .await?
                                    .ok_or_else(errors::selection_booklet_not_visible)?;

                                let mut view = SalesSelectionService::new(db.clone(), authorization)
                                    .detail_view(&book, None, executor)
                                    .await?;

                                view.sales_owner_name =
                                    owner_display_names(&db, &[view.sales_owner_user_id.clone()], executor)
                                        .await?
                                        .remove(&view.sales_owner_user_id);
                                view.source_skus = source_skus(&db, &view.sku_ids, executor).await?;
                                enrich_selection_prices(&db, &mut view, executor).await?;
                                Ok(view)
                            })
                        },
                    )
                    .await
                })
            })
            .await
    }

    /// 打开销售方案列表时，在同一授权快照计算页面及总数，并为当前页补负责人显示名和范围版本。
    ///
    /// 授权、计数与分页使用同一读取事务。
    ///
    /// # 参数
    /// * `params` - 筛选
    ///
    /// # 返回
    /// 返回分页与范围版本；当前页行带负责人显示名，不含筛选候选。
    ///
    /// # 错误
    /// 参数非法或范围变化。
    pub async fn proposal_list(
        &self,
        params: SalesSelectionProposalListParams,
        actor: AuditActor,
    ) -> Result<SelectionProposalListView> {
        let access = self.access.clone();
        let db = self.db.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { proposal_list_snapshot(&access, &db, &params, &actor, executor).await })
            })
            .await
    }
}
/// 选品册列表行：已授权业务行及其负责人显示名，不是筛选候选。
#[derive(Debug, Clone, serde::Serialize)]
pub struct SelectionBookletListRow {
    /// 选品册列表行。
    #[serde(flatten)]
    item: SalesSelectionBookletListItemView,
    /// 当前页负责人显示名；账号缺失时省略，不回退人员目录。
    #[serde(skip_serializing_if = "Option::is_none")]
    sales_owner_name: Option<String>,
}

/// 方案列表行：已授权业务行及其负责人显示名，不是筛选候选。
#[derive(Debug, Clone, serde::Serialize)]
pub struct SelectionProposalListRow {
    /// 方案列表行。
    #[serde(flatten)]
    item: SalesSelectionProposalListItemView,
    /// 当前页负责人显示名；账号缺失时省略，不回退人员目录。
    #[serde(skip_serializing_if = "Option::is_none")]
    sales_owner_name: Option<String>,
}

/// 选品册列表视图：分页与范围版本。
#[derive(Debug, Clone, serde::Serialize)]
pub struct SelectionBookletListView {
    /// 当前页；行上带负责人显示名。
    pub page: PageView<SelectionBookletListRow>,
    /// 跨页必须原样回传的范围版本。
    pub scope_version: String,
    /// 无范围时为 true，前端据此区分空结果。
    pub no_scope: bool,
}

/// 方案列表视图：分页与范围版本。
#[derive(Debug, Clone, serde::Serialize)]
pub struct SelectionProposalListView {
    /// 当前页；行上带负责人显示名。
    pub page: PageView<SelectionProposalListRow>,
    /// 跨页必须原样回传的范围版本。
    pub scope_version: String,
    /// 无范围时为 true，前端据此区分空结果。
    pub no_scope: bool,
}

// 处理销售选品册与方案时，回显已通过册详情权限验证的来源，不扩大来源或返回采购价格。
//
// 调用参数：
// `ids` 来自已授权选品册；目录仓储沿原执行器关联当前有效供给。
//
// 当前仍可售来源的名称与业务编号。
//
// 查询失败时返回错误。
async fn source_skus(
    db: &Database,
    ids: &[String],
    executor: &mut dyn Executor,
) -> Result<Vec<SelectionSourceSkuView>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let date = BusinessDate::today();
    let rows =
        db.catalog().find_sellable_skus_by_ids(ids, date, sellable_offering_lookup(date), executor).await?;
    Ok(rows
        .into_iter()
        .map(|row| SelectionSourceSkuView { sku_id: row.sku_id, name: row.name, sku_no: row.sku_no })
        .collect())
}
