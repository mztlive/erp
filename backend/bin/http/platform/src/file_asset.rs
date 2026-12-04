//! 文件资产及业务单据附件的管理端 HTTP 接口。

use application_core::AuditActor;
use axum::Extension;
use axum::body::Body;
use axum::extract::{Multipart, Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use erp_approval_runtime::approval_materials::authorize_attachment;
use erp_core::ids::BusinessDocumentId;
use erp_http_core::http::errors::{Error, Result};
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::handler::file_asset::{
    FileAssetFormFields, delete_pending_asset_objects, extract_asset_file, prepare_asset_response,
    revalidate_asset, should_compensate_pending_assets, store_asset_file, verify_content,
};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_permissions::sales_order;
use erp_query_error::Error as BusinessError;
use erp_sales::service::sales_order::access::SalesAccess;
use erp_support::{
    AttachToDocumentRequest, DestroyFileAssetRequest, DocumentAttachmentView, FileAssetListItemView,
    FileAssetListParams, FileAssetView, MarkScanResultRequest, PageView, PendingFileAssetRequest,
    SecurityScanStatus,
};
use tracing::error;

/// 查询文件资产列表（列表不暴露敏感对象存储键）。
/// `query` 为分页与筛选参数（`file_name`/`security_scan_status` 等）。
/// 无文件列表资格、参数非法或读取失败时拒绝。
pub async fn file_asset_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<FileAssetListParams>,
) -> Result<PageView<FileAssetListItemView>> {
    let page = state.application().file_asset_service().file_asset_list(&params, &actor).await?;

    Ok(ApiResponse::ok_with_data(page))
}

/// 查询文件资产详情；敏感资产不返回对象存储键或公开 URL。
/// 返回完整资产视图。
/// 无文件详情资格、资产缺失或读取失败时拒绝。
pub async fn file_asset_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<FileAssetView> {
    let mut view = state.application().file_asset_service().file_asset_detail(&id, &actor).await?;
    prepare_asset_response(&state, &mut view);
    Ok(ApiResponse::ok_with_data(view))
}

/// 在鉴权与审计后以内联内容响应返回文件资产；对象存储键不进入响应。
///
/// # Errors
///
/// 文件不存在、已拒绝/隔离、审计失败或对象存储读取失败时返回错误。
pub async fn file_asset_preview(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> std::result::Result<Response, Error> {
    let view = state.application().file_asset_service().file_asset_preview(&id, &actor).await?;
    if !matches!(view.content_type.as_str(), "image/jpeg" | "image/png" | "image/webp" | "application/pdf") {
        return Err(Error::unsupported_preview_type());
    }
    if view.destroyed_at.is_some()
        || matches!(view.security_scan_status, SecurityScanStatus::Rejected | SecurityScanStatus::Quarantined)
    {
        return Err(Error::unsafe_file_preview());
    }
    let content =
        state.application().storage().read(&view.storage_object_key).await.map_err(|storage_error| {
            error!(error = %storage_error, file_asset_id = %id, "Failed to read file asset preview");
            Error::object_storage_operation_failed()
        })?;
    verify_content(&view, &content, state.application().config_snapshot().app.secret.as_bytes())?;
    revalidate_asset(&state, &view).await?;
    let content_type = HeaderValue::from_str(&view.content_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    let mut response = Response::new(Body::from(content));
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(CONTENT_TYPE, content_type);
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    response.headers_mut().insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    Ok(response)
}

/// 上传通用文件资产时先预检业务资格，再读取 `file` 和治理字段 `sensitivity_class`、`retention_class`、可选 `expires_at`。可选 `document_id` 需另验对象资格，附件关系与资产登记同事务；`usage` 可选。
/// 文件写入共享 S3，内容指纹使用 `app.secret` 计算 HMAC-SHA256；只在确认允许补偿时删除对象，提交结果未知时保留。
pub async fn file_asset_upload(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    mut multipart: Multipart,
) -> Result<FileAssetView> {
    let service = state.application().file_asset_service();
    service.prepare_upload(&actor).await?;
    let file = extract_asset_file(&mut multipart).await?;
    let fields = FileAssetFormFields::from_multipart(&mut multipart).await?;
    if let Some(document_id) = &fields.document_id {
        SalesAccess::new(state.application().db(), state.application().authorization())
            .require_attachment(&actor, &sales_order::HANDOVER, document_id.as_ref())
            .await?;
    }
    let request =
        store_asset_file(&state, file, fields.sensitivity_class, fields.retention_class, fields.expires_at)
            .await?;
    let cleanup =
        [PendingFileAssetRequest { reference: "file-upload".to_string(), registration: request.clone() }];
    let result = match fields.document_id {
        Some(document_id) => {
            service
                .register_content_checked_file_asset_with_attachment(
                    request,
                    document_id,
                    fields.usage,
                    &actor,
                )
                .await
        },
        None => service.register_content_checked_file_asset(request, &actor).await,
    };
    let mut asset = match result {
        Ok(asset) => asset,
        Err(error) => {
            let error = BusinessError::from(error);
            if should_compensate_pending_assets(&error) {
                delete_pending_asset_objects(&state, &cleanup).await;
            }
            return Err(error.into());
        },
    };
    prepare_asset_response(&state, &mut asset);

    Ok(ApiResponse::ok_with_data(asset))
}

/// 建立单据附件关联（安全检查、保留期与销毁状态不阻断关联）。
/// `req` 为关联请求（`{ document_id, file_asset_id, usage }`）。
/// 返回新建的附件关联视图。
/// 销售单据或销售变更单不可见时拒绝。
///
/// 销售附件必须独立重验来源销售单范围。
pub async fn document_attachment_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<AttachToDocumentRequest>,
) -> Result<DocumentAttachmentView> {
    SalesAccess::new(state.application().db(), state.application().authorization())
        .require_attachment(&actor, &sales_order::HANDOVER, req.document_id.as_ref())
        .await?;
    authorize_attachment(
        &state.application().authorization(),
        &state.application().db(),
        &actor,
        req.file_asset_id.as_ref(),
    )
    .await?;
    let view = state.application().file_asset_service().attach_to_document(req, &actor).await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 按业务单据查询附件关联。
/// 返回附件关联视图列表。
/// 销售单据或销售变更单不可见时拒绝。
///
/// 列表已授权不能作为附件凭证；销售附件独立重验来源销售单。
pub async fn document_attachment_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<Vec<DocumentAttachmentView>> {
    SalesAccess::new(state.application().db(), state.application().authorization())
        .require_attachment(&actor, &sales_order::DETAIL, &id)
        .await?;
    let items = state
        .application()
        .file_asset_service()
        .document_attachment_list(&BusinessDocumentId::new(id), &actor)
        .await?;

    Ok(ApiResponse::ok_with_data(items))
}

/// 记录安全检查结果（通过/拒绝/隔离；隔离后经人工复核可放行或拒绝）。
/// `req` 为更新请求（含期望版本与检查结果）。
/// 返回更新后的资产视图。
pub async fn file_asset_scan_result(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<MarkScanResultRequest>,
) -> Result<FileAssetView> {
    let mut view = state.application().file_asset_service().mark_scan_result(&id, req, &actor).await?;
    prepare_asset_response(&state, &mut view);

    Ok(ApiResponse::ok_with_data(view))
}

/// 销毁文件资产（销毁审计只记录一次；已销毁资产不得再用于业务关联）。
/// `req` 为销毁请求（含期望版本）。
/// 返回销毁后的资产视图。
pub async fn file_asset_destroy(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<DestroyFileAssetRequest>,
) -> Result<FileAssetView> {
    let mut view = state.application().file_asset_service().destroy_file_asset(&id, req, &actor).await?;
    prepare_asset_response(&state, &mut view);

    Ok(ApiResponse::ok_with_data(view))
}
