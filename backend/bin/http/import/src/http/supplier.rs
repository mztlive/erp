//! 供应商持久化文件导入与失败行下载。
use crate::http_error;
use application_core::AuditActor;
use axum::Extension;
use axum::extract::State;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_import_wiring::supplier_import_process;

/// 登记供应商文件导入并返回持久化任务，供后台继续处理；参数、重用命令身份但载荷不同、存储或数据库失败返回统一错误。
pub async fn supplier_import_submit(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(request): Json<erp_supplier::dto::import_job::SupplierImportJobRequest>,
) -> Result<erp_support::BackgroundJobView> {
    Ok(ApiResponse::ok_with_data(
        supplier_import_process(state.application()).submit(request, &actor).await.map_err(http_error)?,
    ))
}

/// 原提交人可在导入结束后下载待处理行，供修正后重导；越权、任务未结束或读取源文件失败时拒绝。
pub async fn supplier_import_failures(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<erp_supplier::dto::import_job::SupplierImportFailures> {
    Ok(ApiResponse::ok_with_data(
        supplier_import_process(state.application()).failures(&id, &actor).await.map_err(http_error)?,
    ))
}
