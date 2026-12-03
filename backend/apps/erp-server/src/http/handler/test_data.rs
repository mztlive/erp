//! 测试单据治理 HTTP 接口。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_order_to_cash::test_data::{
    IsolateRequest, IsolationBatch, IsolationHistory, IsolationPreview, PreviewRequest,
};
use serde::Deserialize;

use crate::http::errors::Result;
use crate::http::extractor::{Json, Query};
use crate::http::response::ApiResponse;
use crate::http::state::HttpState;

#[derive(Deserialize)]
pub struct TestDataHistoryQuery {
    page: Option<u32>,
}

pub async fn test_data_history(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(query): Query<TestDataHistoryQuery>,
) -> Result<IsolationHistory> {
    let result = state.application().test_data_process().history(actor, query.page.unwrap_or(1)).await?;
    Ok(ApiResponse::ok_with_data(result))
}

pub async fn test_data_preview(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(request): Json<PreviewRequest>,
) -> Result<IsolationPreview> {
    let result = state.application().test_data_process().preview(actor, request).await?;
    Ok(ApiResponse::ok_with_data(result))
}

pub async fn test_data_isolate(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(request): Json<IsolateRequest>,
) -> Result<IsolationBatch> {
    let result = state.application().test_data_process().isolate(actor, request).await?;
    Ok(ApiResponse::ok_with_data(result))
}

pub async fn test_data_restore(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<IsolationBatch> {
    let result = state.application().test_data_process().restore(actor, id).await?;
    Ok(ApiResponse::ok_with_data(result))
}
