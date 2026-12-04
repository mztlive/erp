//! 工作台动态仅沿当前任务资格读取。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Query;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_timeline::sales_timeline::{TaskTimeline, TimelineQuery};
use erp_timeline_access::sales_timeline_service;
use erp_workflow::WorkItemReadService;

/// 读取当前任务的办理动态及可查看的销售单入口。
/// `state`、`actor` 为应用与身份；`id`、`query` 为任务及分页。
/// 返回任务动态，销售单入口另行校验详情权限。
/// 任务资格失效或读取失败时返回统一错误。
pub async fn task_timeline(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(query): Query<TimelineQuery>,
) -> Result<TaskTimeline> {
    let workbench = WorkItemReadService::new(state.application().db(), state.application().authorization());
    let view = sales_timeline_service(
        state.application().db(),
        state.application().rbac(),
        state.application().authorization(),
    )
    .task(workbench, &actor, &id, query)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}
