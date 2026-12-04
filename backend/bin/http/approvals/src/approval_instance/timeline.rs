//! 本人发起审批的只读动态。
use std::sync::Arc;

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Query;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_timeline::sales_timeline::{TaskTimeline, TimelineQuery};
use erp_timeline_access::sales_timeline_service;
use erp_workflow::ApprovalRuntimeService;

/// 沿实例阅读授权返回相关业务动态。
/// `state`、`actor` 为应用与身份；`id`、`query` 为实例及分页。
/// 返回经前后授权重验的动态。
/// 实例不可见、来源变化或读取失败时返回统一错误。
pub async fn approval_timeline(
    State(state): State<HttpState>,
    Extension(runtime): Extension<Arc<ApprovalRuntimeService>>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(query): Query<TimelineQuery>,
) -> Result<TaskTimeline> {
    let view = sales_timeline_service(state.application().db(), state.application().authorization())
        .approval(runtime.as_ref(), &actor, &id, query)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}
