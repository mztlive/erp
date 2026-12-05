//! 审批提交资料的受限 HTTP 入口；不开放普通业务或文件目录访问。

use std::sync::Arc;

use application_core::AuditActor;
use axum::Extension;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::HeaderValue;
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::response::{IntoResponse, Response};
use erp_approval_runtime::approval_materials::{self, ApprovalMaterialTarget};
use erp_http_core::http::errors::Error;
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::handler::file_asset::verify_content;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_workbench::workbench::document_materials::{ApprovalDocumentMaterials, materials};
use erp_read_workbench::workbench::{InvoiceApprovalReview, invoice_approval_review};
use erp_workflow::ApprovalRuntimeService;
use erp_workflow::service::approval::execution::runtime_service::ApprovalMaterialsBatchQuery;
use serde::Deserialize;

/// 当前销售来源资料必须携带页面读取的精确版本，缺省仍只读取提交附件。
#[derive(Default, Deserialize)]
pub struct MaterialQuery {
    source_revision_id: Option<String>,
}

/// 返回实例授权内唯一应收的当前票款核对依据。
/// 当前额度、回款与销售依据；不改写提交快照。
/// 未授权、非开票审批、申请版本或来源不匹配时拒绝。
pub async fn invoice_review(
    State(state): State<HttpState>,
    Extension(runtime): Extension<Arc<ApprovalRuntimeService>>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> std::result::Result<Response, Error> {
    let review: InvoiceApprovalReview =
        invoice_approval_review(&state.application().db(), &runtime, &actor, &id).await?;
    let mut response = ApiResponse::ok_with_data(review).into_response();
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    Ok(response)
}

/// 返回一页任务引用的审批资料摘要，各实例独立执行读取授权。
/// 认证账号、应用状态和本页任务的精确审批引用。
/// 按输入顺序返回各条资料结果，并禁止缓存。
/// 请求体非法或超过批量上限时拒绝请求。
pub async fn batch(
    Extension(runtime): Extension<Arc<ApprovalRuntimeService>>,
    Extension(actor): Extension<AuditActor>,
    Json(query): Json<ApprovalMaterialsBatchQuery>,
) -> std::result::Result<Response, Error> {
    let items = runtime.batch_materials(&actor, query).await?;
    let mut response = ApiResponse::ok_with_data(items).into_response();
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    Ok(response)
}

/// 返回授权实例的冻结资料；开票审批另列当前销售来源资料。
/// 提交资料与独立的当前销售依据；不含草稿、存储键或内容指纹。
/// 无权或冻结资料缺失时拒绝。
pub async fn list(
    State(state): State<HttpState>,
    Extension(runtime): Extension<Arc<ApprovalRuntimeService>>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> std::result::Result<Response, Error> {
    let result: ApprovalDocumentMaterials =
        materials(&state.application().db(), &runtime, &actor, &id).await?;
    let mut response = ApiResponse::ok_with_data(result).into_response();
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    Ok(response)
}

/// 预览实例允许清单中的同一版本图片或 PDF。
/// 带禁止缓存和禁止类型嗅探响应头的文件内容。
/// 未授权、资产变化、安全检查失败或类型不支持时拒绝。
pub async fn preview(
    State(state): State<HttpState>,
    Extension(runtime): Extension<Arc<ApprovalRuntimeService>>,
    Extension(actor): Extension<AuditActor>,
    Path((id, file_id)): Path<(String, String)>,
    Query(query): Query<MaterialQuery>,
) -> std::result::Result<Response, Error> {
    content(
        &state,
        &runtime,
        &actor,
        ApprovalMaterialTarget {
            copy_receipt_id: None,
            instance_id: &id,
            file_id: &file_id,
            source_revision_id: query.source_revision_id.as_deref(),
        },
        false,
    )
    .await
}

/// 下载允许清单中的同一版本文件，强制以附件响应避免执行活动内容。
/// 禁止缓存的二进制附件响应。
/// 未授权、资产变化、安全检查失败或存储读取失败时拒绝。
pub async fn download(
    State(state): State<HttpState>,
    Extension(runtime): Extension<Arc<ApprovalRuntimeService>>,
    Extension(actor): Extension<AuditActor>,
    Path((id, file_id)): Path<(String, String)>,
    Query(query): Query<MaterialQuery>,
) -> std::result::Result<Response, Error> {
    content(
        &state,
        &runtime,
        &actor,
        ApprovalMaterialTarget {
            copy_receipt_id: None,
            instance_id: &id,
            file_id: &file_id,
            source_revision_id: query.source_revision_id.as_deref(),
        },
        true,
    )
    .await
}

// 交付审批资料字节时先由组合层验证文件来源资格，随后在事务外读取对象存储。
pub(super) async fn content(
    state: &HttpState,
    runtime: &ApprovalRuntimeService,
    actor: &AuditActor,
    target: ApprovalMaterialTarget<'_>,
    download: bool,
) -> std::result::Result<Response, Error> {
    let file = approval_materials::readable(
        &state.application().db(),
        runtime,
        &state.application().file_asset_service(),
        actor,
        target,
    )
    .await?;
    if !download && !previewable(&file.content_type) {
        return Err(Error::preview_requires_download());
    }
    let bytes = state
        .application()
        .storage()
        .read(&file.storage_object_key)
        .await
        .map_err(|_| Error::approval_attachment_read_failed())?;
    verify_content(&file, &bytes, state.application().config_snapshot().app.secret.as_bytes())?;
    approval_materials::revalidate(
        &state.application().db(),
        runtime,
        &state.application().file_asset_service(),
        actor,
        target,
        &file,
    )
    .await?;
    let content_type = if download { "application/octet-stream" } else { &file.content_type };
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_str(content_type).map_err(|_| Error::invalid_attachment_type())?,
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_static(if download { "attachment" } else { "inline" }),
    );
    Ok(response)
}

// 决定已授权审批附件能否在页面内打开；仅允许不会执行活动内容的受控图片和 PDF。
fn previewable(content_type: &str) -> bool {
    matches!(content_type, "image/jpeg" | "image/png" | "image/webp" | "application/pdf")
}

#[cfg(test)]
mod tests {
    #[test]
    fn source_query_is_explicit_and_legacy_requests_stay_frozen() {
        let frozen: super::MaterialQuery = serde_json::from_str("{}").unwrap();
        assert!(frozen.source_revision_id.is_none());
        let source: super::MaterialQuery =
            serde_json::from_str(r#"{"source_revision_id":"revision-1"}"#).unwrap();
        assert_eq!(source.source_revision_id.as_deref(), Some("revision-1"));
    }

    #[test]
    fn active_content_is_download_only() {
        assert!(super::previewable("application/pdf"));
        assert!(super::previewable("image/png"));
        assert!(!super::previewable("text/html"));
        assert!(!super::previewable("image/svg+xml"));
        assert!(!super::previewable("application/octet-stream"));
    }
}
