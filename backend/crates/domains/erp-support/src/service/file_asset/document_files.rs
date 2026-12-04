//! 财务文件的展示字段与可读状态。

use serde::Serialize;

use crate::{FileAsset, FileAssetExt, SecurityScanStatus};

/// 业务文件列表中的安全展示字段。
#[derive(Debug, Clone, Serialize)]
pub struct FinancialFileView {
    /// 所属发票或付款单身份。
    pub document_id: String,
    /// 财务业务单号。
    pub document_no: String,
    /// 用于精准匹配文件的内部引用，不提供通用资产访问资格。
    pub file_asset_id: String,
    /// 用户文件名。
    pub file_name: String,
    /// 内容类型。
    pub content_type: String,
    /// 文件大小。
    pub byte_size: u64,
}

impl FinancialFileView {
    /// 将已授权单据及其关联文件映射为展示字段。
    pub fn new(document_id: String, document_no: String, file: FileAsset) -> Self {
        Self {
            document_id,
            document_no,
            file_asset_id: file.base.id,
            file_name: file.file_name,
            content_type: file.content_type,
            byte_size: file.byte_size,
        }
    }
}

/// 判断财务文件的内容类型、治理状态及有效长度是否允许列表展示和下载。
pub fn readable_file(file: &FileAsset) -> bool {
    file.destroyed_at.is_none()
        && file.byte_size > 0
        && !matches!(
            file.security_scan_status,
            SecurityScanStatus::Rejected | SecurityScanStatus::Quarantined
        )
        && matches!(file.content_type.as_str(), "application/pdf" | "image/jpeg" | "image/png" | "image/webp")
}

/// 在业务单据的授权快照中读取回单，已登记的文件引用缺失时拒绝交付。
pub async fn payment_receipt(
    db: &mongodb::Database,
    document_id: &str,
    document_no: &str,
    asset_id: Option<&erp_core::ids::FileAssetId>,
    executor: &mut dyn persistence_core::Executor,
) -> crate::Result<Option<FinancialFileView>> {
    let Some(id) = asset_id else { return Ok(None) };
    let file = db
        .file_assets()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::error::messages::file_asset::payment_receipt_file_not_found)?;
    Ok(readable_file(&file)
        .then(|| FinancialFileView::new(document_id.to_owned(), document_no.to_owned(), file)))
}
