//! 产品报价表异步导入。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Multipart, Path, State};
use erp_catalog::{
    PageView, ProductImportDirectUploadCompleteRequest, ProductImportDirectUploadInitRequest,
    ProductImportDirectUploadInitView, ProductImportDirectUploadPartView, ProductImportItemListParams,
    ProductImportItemView, ProductImportJobListParams, ProductImportJobView,
};
use erp_data_import::product_import::{ProductImportResults, ProductWorkbookUpload};
use erp_http_core::http::errors::{Error, Result};
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_http_core::http::upload;
use erp_http_import::http_error;
use erp_import_wiring::product_import_process;
use erp_support::ItemStatusFilter;
use serde::Deserialize;

/// 上传产品报价表并登记异步导入任务。
///
/// 前台只做任务投递，不直接执行；执行统一由后台任务执行器认领，避免与轮询器并发写入同一任务。
/// `multipart` 为含 `file` 与可选 `request_id` 的表单。
/// 返回导入任务进度视图，可轮询任务详情与逐项结果查看执行进度。
/// 文件不是原模板、超过大小上限或解析失败时返回错误。
pub async fn product_import_submit(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    mut multipart: Multipart,
) -> Result<ProductImportJobView> {
    product_import_process(state.application())
        .prepare_attachment_upload(&actor)
        .await
        .map_err(http_error)?;
    let extracted = extract_import_form(&mut multipart).await?;
    let view = product_import_process(state.application())
        .submit(extracted.file_name, extracted.upload, extracted.request_id, &actor)
        .await
        .map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 查询当前操作人的商品导入任务。
/// 返回任务分页。
pub async fn product_import_job_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<ProductImportJobListParams>,
) -> Result<PageView<ProductImportJobView>> {
    let view =
        product_import_process(state.application()).job_list(&params, &actor).await.map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 查询单个商品导入任务。
/// 返回任务详情。
pub async fn product_import_job_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<ProductImportJobView> {
    let view =
        product_import_process(state.application()).job_detail(&id, &actor).await.map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 查询导入任务逐项结果。
/// 返回逐项分页。
pub async fn product_import_job_items(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<ProductImportItemListParams>,
) -> Result<PageView<ProductImportItemView>> {
    let view = product_import_process(state.application())
        .job_items(&id, &params, &actor)
        .await
        .map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 商品导入结果下载的分类参数。
#[derive(Debug, Deserialize)]
pub struct ProductImportResultsQuery {
    status: ItemStatusFilter,
}

/// 读取已结束商品导入任务的指定分类结果及源行。
/// 仅任务发起人且具备当前商品导入资格时返回数据。
pub async fn product_import_result_rows(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(query): Query<ProductImportResultsQuery>,
) -> Result<ProductImportResults> {
    let rows = product_import_process(state.application())
        .result_rows(&id, query.status, &actor)
        .await
        .map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(rows))
}

/// 分片地址查询（`object_key` 与 `request_id` 须绑定）。
#[derive(Debug, Deserialize)]
pub struct DirectUploadPartQuery {
    object_key: String,
    request_id: String,
}

/// 取消直传查询（`object_key` 须与 `request_id` 绑定）。
#[derive(Debug, Deserialize)]
pub struct DirectUploadAbortQuery {
    object_key: String,
    request_id: String,
}

/// 初始化浏览器直传：在对象存储创建分片上传。
///
/// 大文件不再经网关上传：本接口只返回分片上传标识、对象键与分片口径，
/// 浏览器凭分片地址直传对象存储，全程可在前端展示进度。
/// `req` 为文件名、总字节数与幂等请求身份。
/// 文件名不是 `.xlsx` 或大小越限时返回错误。
pub async fn product_import_direct_upload_init(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<ProductImportDirectUploadInitRequest>,
) -> Result<ProductImportDirectUploadInitView> {
    let view = product_import_process(state.application())
        .init_direct_upload(req, &actor)
        .await
        .map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 为单个分片签发浏览器可直接 PUT 的预签名地址。
///
/// 地址按需获取：有效期约 2 小时，慢速网络可在上传该片前重新获取，
/// 无需初始化时一次签发全部地址。
/// `params` 为对象键与请求身份（须绑定）。
/// 返回预签名 PUT 地址。
/// 身份、当前商品创建资格、对象键、分片序号或签名校验失败时返回错误。
pub async fn product_import_direct_upload_part_url(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path((upload_id, part_number)): Path<(String, i32)>,
    Query(params): Query<DirectUploadPartQuery>,
) -> Result<ProductImportDirectUploadPartView> {
    let url = product_import_process(state.application())
        .direct_upload_part_url(&params.object_key, &upload_id, part_number, &params.request_id, &actor)
        .await
        .map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(ProductImportDirectUploadPartView {
        url,
        expires_in_secs: erp_catalog::PRODUCT_IMPORT_DIRECT_PART_URL_TTL_SECS,
    }))
}

/// 合并浏览器已直传的分片并登记异步导入任务。
///
/// 请求体为小 JSON（对象键、文件名、大小、请求身份与分片 ETag），
/// 不再携带文件内容；合并后复用既有解析与落库链路，进度与结果仍在
/// 「后台任务」查看。
/// 返回导入任务进度视图。
/// 分片缺失、对象损坏或解析失败时返回错误。
pub async fn product_import_direct_upload_complete(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(upload_id): Path<String>,
    Json(req): Json<ProductImportDirectUploadCompleteRequest>,
) -> Result<ProductImportJobView> {
    let view = product_import_process(state.application())
        .submit_direct_upload(&upload_id, req, &actor)
        .await
        .map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 取消分片上传并清理对象存储侧已上传的分片。
/// `params` 为对象键与请求身份（须绑定）。
/// 成功无返回体；上传已不存在视为成功。
/// 身份、当前商品创建资格、对象键校验或取消失败时返回错误。
pub async fn product_import_direct_upload_abort(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(upload_id): Path<String>,
    Query(params): Query<DirectUploadAbortQuery>,
) -> Result<()> {
    product_import_process(state.application())
        .abort_direct_upload(&params.object_key, &upload_id, &params.request_id, &actor)
        .await
        .map_err(http_error)?;
    Ok(ApiResponse::ok())
}

struct ExtractedImport {
    file_name: String,
    upload: ProductWorkbookUpload,
    request_id: String,
}

async fn extract_import_form(multipart: &mut Multipart) -> std::result::Result<ExtractedImport, Error> {
    let mut workbook = None;
    let mut request_id = None;
    while let Some(mut field) = multipart.next_field().await.map_err(|_| Error::invalid_multipart())? {
        let name = field.name().unwrap_or_default().to_string();
        if name == "request_id" {
            let mut operation = Vec::new();
            while let Some(chunk) =
                field.chunk().await.map_err(|_| Error::import_operation_number_read_failed())?
            {
                if operation.len().saturating_add(chunk.len()) > 1024 {
                    return Err(Error::import_operation_number_read_failed());
                }
                operation.extend_from_slice(&chunk);
            }
            request_id =
                Some(String::from_utf8(operation).map_err(|_| Error::import_operation_number_read_failed())?);
            continue;
        }
        if field.file_name().is_none() {
            continue;
        }
        let uploaded_name = field
            .file_name()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(Error::product_workbook_missing)?
            .to_string();
        if upload::normalized_extension(&uploaded_name).as_deref() != Some("xlsx") {
            return Err(Error::product_workbook_requires_xlsx());
        }
        let mut content = ProductWorkbookUpload::new().await.map_err(http_error)?;
        while let Some(chunk) = field.chunk().await.map_err(|_| Error::uploaded_file_read_failed())? {
            content.write_chunk(&chunk).await.map_err(http_error)?;
        }
        workbook = Some((uploaded_name, content));
    }
    let (file_name, upload) = workbook.ok_or_else(Error::product_workbook_missing)?;
    let request_id = request_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(id_generator::next_id);
    Ok(ExtractedImport { file_name, upload, request_id })
}
