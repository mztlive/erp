//! 销售单全流程展示入口。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Query;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_timeline::sales_timeline::{TimelinePage, TimelineQuery};
use erp_timeline_access::sales_timeline_service;

/// 读取销售单及关联单据的已授权时间线。
/// `state`、`actor` 为应用与身份；`id`、`query` 为销售单及分页。
/// 返回业务动态与下一页游标。
/// 不可见、参数无效或底层故障时返回统一错误。
pub async fn sales_timeline(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(query): Query<TimelineQuery>,
) -> Result<TimelinePage> {
    let view = sales_timeline_service(
        state.application().db(),
        state.application().rbac(),
        state.application().authorization(),
    )
    .sales(&actor, &id, query)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}
