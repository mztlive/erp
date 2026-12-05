//! 独立对象目录协议适配。
use application_core::AuditActor;
use application_core::directory::{DirectoryPage, DirectoryQuery, DirectorySelectedQuery};
use axum::Extension;
use axum::extract::State;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Query;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_warehouse::service::directory::WarehouseDirectoryService;

/// 按请求条件查询独立目录。
/// 目录页。
/// 权限、范围、参数或读取失败时传播。
pub async fn list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(query): Query<DirectoryQuery>,
) -> Result<DirectoryPage> {
    let page =
        WarehouseDirectoryService::scoped(state.application().db(), state.application().authorization())
            .list(actor, query)
            .await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 回显当前可读的已选对象。
/// 状态、已认证身份与最多100个已选ID。
/// 当前可读对象页。
/// 权限、范围、参数或读取失败时传播。
pub async fn selected(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(query): Query<DirectorySelectedQuery>,
) -> Result<DirectoryPage> {
    let page =
        WarehouseDirectoryService::scoped(state.application().db(), state.application().authorization())
            .list(actor, query.into())
            .await?;
    Ok(ApiResponse::ok_with_data(page))
}
