//! 后台登录即可读取的结算主体目录；只返回最低识别字段。
use application_core::AuditActor;
use application_core::directory::{DirectoryQuery, DirectorySelectedQuery};
use axum::Extension;
use axum::extract::State;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Query;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_party::dto::directory::SettlementPartyDirectoryPage;
use erp_party::service::directory::SettlementPartyDirectoryService;

/// 按请求条件查询独立目录。
/// 目录页。
/// 参数、目录版本或读取失败时传播；后台身份由认证中间件校验。
pub async fn list(
    State(state): State<HttpState>,
    Extension(_actor): Extension<AuditActor>,
    Query(query): Query<DirectoryQuery>,
) -> Result<SettlementPartyDirectoryPage> {
    let page = SettlementPartyDirectoryService::new(state.application().db()).list(query).await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 回显当前可读的已选对象。
/// 状态、已认证身份与最多100个已选ID。
/// 当前可读对象页。
/// 参数、目录版本或读取失败时传播；后台身份由认证中间件校验。
pub async fn selected(
    State(state): State<HttpState>,
    Extension(_actor): Extension<AuditActor>,
    Query(query): Query<DirectorySelectedQuery>,
) -> Result<SettlementPartyDirectoryPage> {
    let page = SettlementPartyDirectoryService::new(state.application().db()).list(query.into()).await?;
    Ok(ApiResponse::ok_with_data(page))
}
