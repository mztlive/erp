//! 开票申请关联的已开发票清单与文件下载；沿用开票申请详情 DataScope 边界。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use axum::response::Response;
use erp_finance_posting::wiring::funds_access;
use erp_http_core::http::errors::{Error, Result};
use erp_http_core::http::handler::file_asset::{asset_download_response, read_asset, revalidate_asset};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_finance::finance::funds_scope::{
    InvoiceRequestIssuedInvoiceView, matching_request_invoice_file,
};

async fn load_invoices(
    state: &HttpState,
    actor: &AuditActor,
    id: &str,
) -> std::result::Result<Vec<InvoiceRequestIssuedInvoiceView>, Error> {
    Ok(funds_access(state.application().db(), state.application().authorization())
        .request_issued_invoices_scoped(id, actor)
        .await?)
}

/// 按开票申请详情资格读取关联已开发票（含冲销红票）及可下载附件清单。
pub async fn invoice_request_invoices(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<Vec<InvoiceRequestIssuedInvoiceView>> {
    Ok(ApiResponse::ok_with_data(load_invoices(&state, &actor, &id).await?))
}

/// 下载前后沿开票申请授权及发票附件双键重验。
pub async fn invoice_request_invoice_download(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path((id, invoice_id, asset_id)): Path<(String, String, String)>,
) -> std::result::Result<Response, Error> {
    let invoices = load_invoices(&state, &actor, &id).await?;
    let file = matching_request_invoice_file(&invoices, &invoice_id, &asset_id)?;
    let (view, content) = read_asset(&state, &actor, &file.file_asset_id).await?;
    let refreshed = load_invoices(&state, &actor, &id).await?;
    matching_request_invoice_file(&refreshed, &invoice_id, &asset_id)?;
    revalidate_asset(&state, &view).await?;
    asset_download_response(&view, content)
}
