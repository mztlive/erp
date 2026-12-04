//! 客户 Excel 导入采用有界上传、预览与独立确认命令。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Multipart, Path, State};
use erp_data_import::sales_inquiry_import::{ConfirmInquiryImportCommand, InquiryImportPreviewView};
use erp_http_core::http::errors::{Error, Result};
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_http_import::http_error;
use erp_import_wiring::inquiry_import_process;
use erp_sales::entity::sales_inquiry_import::{INQUIRY_IMPORT_MAX_BYTES, InquiryImportResult};

/// 解析客户选品工作簿并保存当前询价权限绑定的预览。
/// `state` 为应用，`actor` 为当前销售，`id` 为询价；multipart 包含 file 和 expected_version。
/// 返回逐工作表、逐行校验结果及可确认预览。
/// 文件大小、类型、字段、询价权限或需求版本无效时拒绝。
pub async fn sales_import_preview(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    multipart: Multipart,
) -> Result<InquiryImportPreviewView> {
    let upload = read_upload(multipart).await?;
    let result = inquiry_import_process(state.application())
        .preview(&actor, &id, upload.version, &upload.file_name, upload.bytes)
        .await
        .map_err(http_error)?;
    Ok(ApiResponse::ok_with_data(result))
}

/// 重验商品资格、输入指纹和当前版本后确认导入。
/// `state`、`actor` 为当前应用及账号，`id` 为询价，`request` 为原预览与稳定命令。
/// 返回已写入草稿及版本，同键重试返回原结果。
/// 预览、授权、版本、商品资格或幂等载荷冲突时整体拒绝。
pub async fn sales_import_confirm(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(request): Json<ConfirmInquiryImportCommand>,
) -> Result<InquiryImportResult> {
    Ok(ApiResponse::ok_with_data(
        inquiry_import_process(state.application())
            .confirm(&actor, &id, request)
            .await
            .map_err(http_error)?,
    ))
}

struct WorkbookUpload {
    version: u64,
    file_name: String,
    bytes: Vec<u8>,
}

async fn read_upload(mut multipart: Multipart) -> std::result::Result<WorkbookUpload, Error> {
    let mut file = None;
    let mut version = None;
    while let Some(mut field) =
        multipart.next_field().await.map_err(|_| Error::inquiry_upload_read_failed())?
    {
        match field.name() {
            Some("expected_version") if version.is_none() => {
                let bytes = read_field(&mut field, 20).await?;
                version = Some(
                    std::str::from_utf8(&bytes)
                        .ok()
                        .and_then(|text| text.parse::<u64>().ok())
                        .filter(|value| *value > 0)
                        .ok_or_else(Error::invalid_inquiry_version)?,
                );
            },
            Some("file") if file.is_none() => {
                let name = field.file_name().ok_or_else(Error::inquiry_workbook_missing)?.to_string();
                validate_workbook_type(&name, field.content_type())?;
                let bytes = read_field(&mut field, INQUIRY_IMPORT_MAX_BYTES).await?;
                file = Some((name, bytes));
            },
            _ => return Err(Error::invalid_versioned_inquiry_upload()),
        }
    }
    let (file_name, bytes) = file.ok_or_else(Error::inquiry_workbook_missing)?;
    Ok(WorkbookUpload { version: version.ok_or_else(Error::inquiry_version_missing)?, file_name, bytes })
}

pub(super) async fn read_field(
    field: &mut axum::extract::multipart::Field<'_>,
    limit: usize,
) -> std::result::Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(|_| Error::inquiry_upload_read_failed())? {
        if bytes.len().checked_add(chunk.len()).is_none_or(|length| length > limit) {
            return Err(Error::inquiry_upload_too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() {
        return Err(Error::empty_inquiry_upload());
    }
    Ok(bytes)
}

pub(super) fn validate_workbook_type(
    name: &str,
    content_type: Option<&str>,
) -> std::result::Result<(), Error> {
    if name.chars().count() > 255
        || !name.to_ascii_lowercase().ends_with(".xlsx")
        || !matches!(
            content_type,
            Some(
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                    | "application/octet-stream"
                    | "application/zip"
            )
        )
    {
        return Err(Error::inquiry_workbook_requires_xlsx());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workbook_upload_accepts_xlsx_and_rejects_other_types() {
        assert!(
            validate_workbook_type(
                "客户选品.xlsx",
                Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
            )
            .is_ok()
        );
        assert!(validate_workbook_type("客户选品.XLSX", Some("application/octet-stream")).is_ok());
        assert!(validate_workbook_type("选品.xls", Some("application/octet-stream")).is_err());
        assert!(validate_workbook_type("选品.xlsx", Some("text/html")).is_err());
    }
}
