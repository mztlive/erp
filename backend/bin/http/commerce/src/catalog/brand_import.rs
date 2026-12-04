//! 品牌后台导入边界，统一任务可在页面关闭后继续执行。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_catalog::dto::{BrandImportFailures, BrandImportJobRequest};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_http_import::http_error;
use erp_import_wiring::brand_import_process;
use erp_support::BackgroundJobView;

/// 持久化品牌导入任务，返回已登记的任务。
/// 统一后台任务视图。
/// 参数错误、权限不足、异载荷冲突、持久化失败。
pub async fn submit(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(request): Json<BrandImportJobRequest>,
) -> Result<BackgroundJobView> {
    Ok(ApiResponse::ok_with_data(
        brand_import_process(state.application()).submit(request, &actor).await.map_err(http_error)?,
    ))
}

/// 读取原提交人已结束任务的待处理行。
/// 可供修正重导的源行与失败说明。
/// 任务不存在、非原提交人、权限失效、任务未结束或源内容不可读。
pub async fn failures(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<BrandImportFailures> {
    Ok(ApiResponse::ok_with_data(
        brand_import_process(state.application()).failures(&id, &actor).await.map_err(http_error)?,
    ))
}

#[cfg(test)]
mod tests {
    use erp_catalog::dto::BrandImportJobRequest;
    #[test]
    fn background_request_keeps_file_name_original_rows_and_optional_code() {
        let request: BrandImportJobRequest = serde_json::from_value(serde_json::json!({
            "request_id":"12345678-1234-4234-8234-123456789abc", "file_name":"品牌.xlsx",
            "rows":[{"row_number":2,"name":"品牌"}]
        }))
        .unwrap();
        assert!(request.key().is_ok());
        assert!(request.rows[0].brand_code.is_empty());
        assert!(serde_json::from_value::<BrandImportJobRequest>(serde_json::json!({"rows":[]})).is_err());
    }
}
