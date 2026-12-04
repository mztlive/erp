//! 个人统一任务中心 HTTP Handler（`/account/task-center*`）。
//!
//! 仅要求 Backoffice JWT 认证，按 `actor.id()` 隔离本人任务，无需全局 `background_job:list` 权限。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use axum::http::HeaderValue;
use axum::http::header::CACHE_CONTROL;
use axum::response::{IntoResponse, Response};
use erp_data_import::task_center::{TaskCenterListParams, TaskCenterSource};
use erp_http_core::http::errors::Error;
use erp_http_core::http::extractor::Query;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_http_import::http_error;
use erp_import_wiring::task_center_service;

/// 分页查询当前认证账号的统一任务中心列表（覆盖 Tier A + Tier B）。
pub async fn list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<TaskCenterListParams>,
) -> Result<Response, Error> {
    let page = task_center_service(state.application()).list(&params, &actor).await.map_err(http_error)?;
    Ok(private(ApiResponse::ok_with_data(page).into_response()))
}

/// 读取当前认证账号单条任务的最新聚合视图。
pub async fn detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path((source, id)): Path<(TaskCenterSource, String)>,
) -> Result<Response, Error> {
    let item =
        task_center_service(state.application()).detail(source, &id, &actor).await.map_err(http_error)?;
    Ok(private(ApiResponse::ok_with_data(item).into_response()))
}

fn private(mut response: Response) -> Response {
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    response
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn task_center_responses_forbid_shared_or_browser_caching() {
        let response = private(ApiResponse::ok_with_data(json!({ "items": [] })).into_response());
        assert_eq!(response.headers()[CACHE_CONTROL], "private, no-store");
        assert_eq!(response.status(), axum::http::StatusCode::OK);
    }
}
