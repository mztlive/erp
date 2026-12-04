//! 导入沿用供应商创建权限，每行仍由服务端执行全部根命令校验。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::State;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
pub use erp_http_import::http::supplier::{supplier_import_failures, supplier_import_submit};
use erp_supplier::dto::import::{SupplierImportRequest, SupplierImportResult};

/// 返回各行成功、重复、失败或结果待确认状态。
///
/// # Errors
///
/// 批次不符合大小限制时拒绝请求；各行业务错误留在逐行响应中。
pub async fn supplier_import(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(request): Json<SupplierImportRequest>,
) -> Result<Vec<SupplierImportResult>> {
    Ok(ApiResponse::ok_with_data(super::profile_process(&state).import(request, &actor).await?))
}
