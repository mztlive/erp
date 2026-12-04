//! 定向目录的有界集合联查与字段允许列表。

use erp_catalog::portal::portal_sku;
use erp_supply::portal::portal_grants;
use mongodb::Database;
use mongodb::bson::{Document, deserialize_from_document};
use persistence_core::Executor;

use super::{CatalogReadError, PortalCatalogSku};

fn decode(doc: Document) -> Result<PortalCatalogSku, CatalogReadError> {
    deserialize_from_document(doc)
        .map(PortalCatalogSku::freeze_current)
        .map_err(|error| CatalogReadError::Decode(error.to_string()))
}

// 从本供应商开放关系出发取出，不扩大到全公司商品。
//
// 调用参数：
// `db` 为数据库，`supplier_id` 为验证绑定，`query` 为有界筛选，`executor` 为当前执行器。
//
// 返回同一资格过滤下的外部目录和总数。
//
// 联查、聚合或允许列表解析失败时拒绝。
pub async fn catalog_page(
    db: &Database,
    supplier_id: &str,
    q: Option<&str>,
    skip: i64,
    page_size: u32,
    executor: &mut dyn Executor,
) -> Result<(Vec<PortalCatalogSku>, i64), CatalogReadError> {
    let page = portal_grants::catalog_page(
        db,
        supplier_id,
        portal_sku::current_sku_lookup(q),
        skip,
        page_size,
        executor,
    )
    .await?;
    let items = page.items.into_iter().map(decode).collect::<Result<_, _>>()?;
    Ok((items, page.total))
}

// 处理门户定向开放目录时，图片来源复用目录的当前修订和启用关联，不能扩大到任意历史图。
//
// 调用参数：
// `db` 为数据库，`sku_id` 为已授权来源，`executor` 为授权读取执行器。
//
// 返回精确当前启用事实，失效身份或指针返回空。
//
// 联查或解析失败时拒绝。
pub(super) async fn current_sku(
    db: &Database,
    sku_id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<PortalCatalogSku>, CatalogReadError> {
    portal_sku::current_sku(db, sku_id, executor).await?.map(decode).transpose()
}
