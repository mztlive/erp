//! 门户账号与定向开放的分页视图。
use application_core::PageView;
use erp_catalog::portal::portal_sku;
use erp_identity::PortalAccountView;
use erp_identity::repository::portal;
use erp_supply::portal::portal_grants;
use mongodb::Database;
use mongodb::bson::deserialize_from_document;
use persistence_core::Executor;

use super::super::management::PortalGrantView;
use super::query::PortalQuery;
use crate::{Error, Result};

// 处理门户账号与定向开放管理时，固定绑定供应商并只投影安全账号字段。
//
// 调用参数：
// * `supplier_id` - 已证明详情资格的供应商。
// * `query` - 已规范化的分页与搜索。
// * `active` - 启停筛选；`None` 表示不过滤。
//
// 返回安全账号字段的分页。空结果总数为 `0`。
//
// 聚合或反序列化失败时返回对应错误。
pub(in crate::supplier_portal) async fn accounts_page(
    db: &Database,
    supplier_id: &str,
    query: &PortalQuery,
    active: Option<bool>,
    executor: &mut dyn Executor,
) -> Result<PageView<PortalAccountView>> {
    let page = portal::management::accounts_page(
        db,
        supplier_id,
        query.q.as_deref(),
        active,
        query.skip,
        query.page_size,
        executor,
    )
    .await?;
    Ok(PageView { items: page.items, total: page.total, page: query.page, page_size: query.page_size })
}

// 处理门户账号与定向开放管理时，固定开放供应商并保留可撤销的失效SKU关系。
//
// 调用参数：
// * `supplier_id` - 已证明详情资格的供应商。
// * `query` - 已规范化的分页与搜索。
// * `active` - 启停筛选；`None` 表示不过滤。
//
// 返回定向开放关系的分页。缺失或停用的 SKU 仍保留关系身份。
//
// 聚合或反序列化失败时返回对应错误。
pub(in crate::supplier_portal) async fn grants_page(
    db: &Database,
    supplier_id: &str,
    query: &PortalQuery,
    active: Option<bool>,
    executor: &mut dyn Executor,
) -> Result<PageView<PortalGrantView>> {
    let pattern = query.q.as_deref().map(regex::escape);
    let page = portal_grants::grants_page(
        db,
        supplier_id,
        portal_sku::grant_sku_lookup(),
        pattern.as_deref(),
        active,
        (query.skip, query.page_size),
        executor,
    )
    .await?;
    let items = page
        .items
        .into_iter()
        .map(|row| deserialize_from_document(row).map_err(|error| Error::Internal(error.to_string())))
        .collect::<Result<_>>()?;
    Ok(PageView { items, total: page.total, page: query.page, page_size: query.page_size })
}
