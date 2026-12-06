//! 识别导入 HTTP 协议；识别与用户确认分别接收控制命令和业务字段。
use super::contract_import_process;
use application_core::AuditActor;
use axum::Extension;
use axum::body::Body;
use axum::extract::{Multipart, Path, State};
use axum::http::{HeaderValue, header};
use axum::response::Response;
use erp_contract::PageView;
use erp_contract::entity::recognition::{ConfirmImport, ImportCommand, ImportView};
use erp_data_import::contract_import::inspect_pdf;
use erp_http_core::http::errors::{Error, Result};
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::handler::file_asset::{
    AssetFile, should_compensate_pending_assets, store_asset_file, validate_asset_file,
};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_http_core::http::upload;
use erp_http_import::http_error;
use erp_support::{RetentionClass, SensitivityClass};
use serde::Deserialize;

use super::import_execution;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportListQuery {
    pub page: Option<u64>,
    pub revision_contract_id: Option<String>,
}

/// 上传合同 PDF 只登记持久导入任务，不从上传请求产生正式合同。文件、字段、请求键或资格不符时拒绝；提交结果未知时保留对象，之后由识别预填并由用户确认字段。
pub async fn upload(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    mut multipart: Multipart,
) -> Result<ImportView> {
    contract_import_process(state.application())
        .prepare_attachment_upload(&actor)
        .await
        .map_err(http_error)?;
    let file = read_file(&mut multipart).await?;
    if file.content_type != "application/pdf" {
        return Err(Error::contract_requires_pdf());
    }
    let command = parse_command(&mut multipart).await?;
    command.validate()?;
    let digest = inspect_pdf(file.content.clone()).await.map_err(http_error)?;
    let asset =
        store_asset_file(&state, file, SensitivityClass::Sensitive, RetentionClass::LongTerm, None).await?;
    let object_key = asset.storage_object_key.clone();
    let result = contract_import_process(state.application()).create(command, asset, digest, &actor).await;
    match result {
        Ok((view, used)) => {
            if !used {
                let _ = state.application().storage().delete(&object_key).await;
            }
            Ok(ApiResponse::ok_with_data(view))
        },
        Err(error) => {
            if should_compensate_pending_assets(&error) {
                let _ = state.application().storage().delete(&object_key).await;
            }
            Err(http_error(error))
        },
    }
}

async fn parse_command(multipart: &mut Multipart) -> std::result::Result<ImportCommand, Error> {
    let mut command = None;
    while let Some(field) = multipart.next_field().await.map_err(|_| Error::invalid_multipart())? {
        if field.name() != Some("command") || command.is_some() {
            return Err(Error::multiple_contract_files());
        }
        let bytes = field.bytes().await.map_err(|_| Error::contract_import_command_read_failed())?;
        if bytes.len() > 4096 {
            return Err(Error::contract_import_command_too_long());
        }
        command = Some(decode_command(&bytes)?);
    }
    command.ok_or_else(Error::contract_import_command_missing)
}

fn decode_command(bytes: &[u8]) -> std::result::Result<ImportCommand, Error> {
    serde_json::from_slice(bytes).map_err(|_| Error::invalid_contract_import_command())
}

/// 分页查看本人的导入任务。
/// 本人任务页。
pub async fn list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(query): Query<ImportListQuery>,
) -> Result<PageView<ImportView>> {
    Ok(ApiResponse::ok_with_data(
        contract_import_process(state.application())
            .list(query.page.unwrap_or(1), query.revision_contract_id.as_deref(), &actor)
            .await
            .map_err(http_error)?,
    ))
}

/// 解析结果可读时，通过本人任务返回可编辑草稿、原文依据和失败原因；越权或查询失败时不交付。
pub async fn detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<ImportView> {
    Ok(ApiResponse::ok_with_data(
        contract_import_process(state.application()).detail(&id, &actor).await.map_err(http_error)?,
    ))
}

/// 开始或重试已登记合同的识别时，正文必须为空。先返回任务领取状态，识别由后台继续；只有确认接口才归档。文件、并发、权限或数据库失败时拒绝。
pub async fn run(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    #[cfg(feature = "integration-test")] ocr_endpoint: Option<Extension<super::ContractOcrTestEndpoint>>,
    body: axum::body::Bytes,
) -> Result<ImportView> {
    if !body.is_empty() {
        return Err(Error::manual_recognition_fields());
    }
    let result = import_execution::start(
        state,
        actor,
        id,
        #[cfg(feature = "integration-test")]
        ocr_endpoint.map(|Extension(endpoint)| endpoint),
    )
    .await?;
    Ok(ApiResponse::ok_with_data(result))
}

/// 用户核对识别结果后提交补充或修正字段，将本人任务交给归档流程；业务字段、主数据、权限、并发或事务校验失败时不归档。
pub async fn confirm(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(command): Json<ConfirmImport>,
) -> Result<ImportView> {
    Ok(ApiResponse::ok_with_data(
        contract_import_process(state.application())
            .confirm(&id, command, &actor)
            .await
            .map_err(http_error)?,
    ))
}

/// 核对导入结果时从本人任务预览源 PDF，而不是按附件 ID 直接读取；无权、隔离或文件缺失时拒绝。
pub async fn preview(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> std::result::Result<Response, Error> {
    let source =
        contract_import_process(state.application()).source(&id, &actor).await.map_err(http_error)?;
    let pdf = state
        .application()
        .storage()
        .read(&source.storage_object_key)
        .await
        .map_err(|_| Error::contract_file_read_failed())?;
    let mut response = Response::new(Body::from(pdf));
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    response.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    Ok(response)
}

// 解析识别上传时先要求文件字段，不让通用上传解析器跳过置于文件前的未知业务字段。
async fn read_file(multipart: &mut Multipart) -> std::result::Result<AssetFile, Error> {
    let mut field = multipart
        .next_field()
        .await
        .map_err(|_| Error::invalid_multipart())?
        .ok_or_else(Error::contract_pdf_missing)?;
    if field.name() != Some("file") {
        return Err(Error::first_field_must_be_contract_file());
    }
    let file_name = field
        .file_name()
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(Error::contract_file_name_missing)?
        .to_string();
    let content_type = field.content_type().ok_or_else(Error::contract_file_type_missing)?.to_string();
    let mut content = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(|_| Error::contract_upload_read_failed())? {
        if content.len().saturating_add(chunk.len()) > upload::MAX_CONTRACT_PDF_BYTES {
            return Err(Error::contract_file_too_large());
        }
        content.extend_from_slice(&chunk);
    }
    validate_asset_file(AssetFile { file_name, content_type, content })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmation_accepts_nullable_editable_fields_and_rejects_unknown_control_fields() {
        let command: ConfirmImport = serde_json::from_value(serde_json::json!({
            "version": 1, "fields": {"contract_no": "人工补充", "payment_terms": null}
        }))
        .unwrap();
        assert_eq!(command.fields.len(), 2);
        assert!(
            serde_json::from_value::<ConfirmImport>(serde_json::json!({
                "version": 1, "fields": {}, "owner_id": "other"
            }))
            .is_err()
        );
    }

    #[test]
    fn rejects_forged_business_fields_and_accepts_only_control_data() {
        assert!(decode_command(br#"{"request_key":"abcdefgh","contract_no":"FAKE"}"#).is_err());
        let command = decode_command(br#"{"request_key":"abcdefgh","expected_customer_id":"c1"}"#).unwrap();
        command.validate().unwrap();
    }
}
