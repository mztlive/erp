//! 客户中心的批量建档入口。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_data_import::customer_import::{CustomerImportRequest, CustomerImportResultRow};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_http_import::http_error;
use erp_import_wiring::customer_import_process;
use erp_support::{BackgroundJobView, ItemStatusFilter};
use serde::Deserialize;

/// 提交后台任务，并返回持久化的登记结果。
pub async fn submit(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(request): Json<CustomerImportRequest>,
) -> Result<BackgroundJobView> {
    let job =
        customer_import_process(state.application()).submit(request, &actor).await.map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(job))
}

#[derive(Deserialize)]
pub struct ResultParams {
    status: ItemStatusFilter,
}

/// 按结果分类读取原提交人的 Excel 源行。
pub async fn result_rows(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<ResultParams>,
) -> Result<Vec<CustomerImportResultRow>> {
    let rows = customer_import_process(state.application())
        .result_rows(&id, params.status, &actor)
        .await
        .map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(rows))
}
