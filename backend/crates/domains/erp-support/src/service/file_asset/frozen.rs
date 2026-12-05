//! 在业务来源授权的执行器上核对文件版本、内容指纹与治理状态。
use erp_core::file_reference::FrozenFileReference;
use erp_core::ids::FileAssetId;
use mongodb::Database;
use persistence_core::Executor;

use crate::error::messages as errors;
use crate::repository::FileAssetExt;
use crate::repository::prelude::*;
use crate::{FileAsset, Result, SecurityScanStatus};

/// 校验采购来源销售材料时，重新核对冻结文件版本、内容标识及当前治理状态。
///
/// # 参数
/// * `db` - 文件事实所在数据库。
/// * `files` - 已经由销售或采购来源链证明的精确允许清单。
///
/// # 返回
/// 全部文件仍匹配冻结内容且可供读取时成功。
///
/// # 错误
/// 缺失、软删除、文件变化、销毁或隔离时拒绝整个材料包。仓储读取失败会返回对应错误。
pub async fn validate_materials(
    db: &Database,
    files: &[FrozenFileReference],
    executor: &mut dyn Executor,
) -> Result<()> {
    let ids = files.iter().map(|file| file.file_asset_id.clone()).collect::<Vec<_>>();
    let current = db.file_assets().find_by_ids(&ids, executor).await?;
    if current.len() != files.len() {
        return Err(errors::source_sales_material_missing());
    }

    for file in files {
        let asset = current
            .iter()
            .find(|asset| asset.base.id == file.file_asset_id.as_ref())
            .ok_or_else(errors::source_sales_material_link_changed)?;
        validate_asset(file, asset)?;
    }
    Ok(())
}

/// 确定采购来源销售材料的适用条件时，合同正文必须为归档 PDF，不能将错挂的活动内容当作合同转授。
///
/// # 参数
/// `asset` 为精确合同修订指向的真实文件。
///
/// # 返回
/// PDF 类型时成功。
///
/// # 错误
/// 类型与合同正文约定不符时拒绝。
pub fn require_contract_pdf(asset: &FileAsset) -> Result<()> {
    if asset.content_type != "application/pdf" {
        return Err(errors::locked_contract_not_pdf());
    }
    Ok(())
}

/// 捕获文件当前版本和内容指纹。
impl From<&FileAsset> for FrozenFileReference {
    fn from(asset: &FileAsset) -> Self {
        FrozenFileReference {
            file_asset_id: FileAssetId::new(&asset.base.id),
            file_name: asset.file_name.clone(),
            content_type: asset.content_type.clone(),
            byte_size: asset.byte_size,
            asset_version: asset.base.version,
            content_hmac: asset.content_hmac.as_str().to_string(),
        }
    }
}

// 校验采购来源销售材料时，当前文件必须匹配冻结引用且未被治理禁止读取。
fn validate_asset(file: &FrozenFileReference, asset: &FileAsset) -> Result<()> {
    file.validate()?;
    if !file.matches_current(&FrozenFileReference::from(asset)) {
        return Err(errors::source_sales_material_changed());
    }

    if asset.destroyed_at.is_some()
        || matches!(
            asset.security_scan_status,
            SecurityScanStatus::Rejected | SecurityScanStatus::Quarantined
        )
    {
        return Err(errors::source_sales_material_unreadable());
    }
    Ok(())
}

/// 去重同一文件的相同冻结版本，并验证继承凭证上限。
pub fn finish_inherited_files(files: &mut Vec<FrozenFileReference>) -> Result<()> {
    files.sort_by(|left, right| left.file_asset_id.as_ref().cmp(right.file_asset_id.as_ref()));
    files.dedup();
    if files.len() > 100 {
        return Err(errors::sales_inherited_material_limit());
    }
    Ok(())
}

/// 将锁定正文加入冻结附件并核验整个文件集。
pub async fn include_contract(
    db: &Database,
    files: &mut Vec<FrozenFileReference>,
    pdf: Option<&FileAssetId>,
    executor: &mut dyn Executor,
) -> Result<()> {
    if let Some(id) = pdf {
        if files.iter().any(|file| file.file_asset_id == *id && file.content_type != "application/pdf") {
            return Err(errors::source_sales_contract_not_pdf());
        }
        if !files.iter().any(|file| file.file_asset_id == *id) {
            let asset = db
                .file_assets()
                .find_by_id(id.as_ref(), executor)
                .await?
                .ok_or_else(errors::source_sales_contract_pdf_not_found)?;
            require_contract_pdf(&asset)?;
            files.push(FrozenFileReference::from(&asset));
        }
    }
    if files.len() > 100 {
        return Err(errors::sales_contract_and_evidence_limit());
    }
    validate_materials(db, files, executor).await
}

#[cfg(test)]
mod tests {
    use entity_core::BaseModel;

    use super::*;
    use crate::{ContentHmac, Error, FileAssetData, RetentionClass, SensitivityClass};
    fn asset() -> FileAsset {
        let mut asset = FileAsset::new(
            FileAssetId::new("pdf-1"),
            FileAssetData {
                storage_object_key: "materials/pdf-1".into(),
                file_name: "合同.pdf".into(),
                content_type: "application/pdf".into(),
                byte_size: 12,
                content_hmac: ContentHmac::parse("a".repeat(64)).unwrap(),
                sensitivity_class: SensitivityClass::General,
                retention_class: RetentionClass::LongTerm,
                expires_at: None,
                created_by: "sales".into(),
            },
        )
        .unwrap();
        asset.base = BaseModel::fake();
        asset.base.id = "pdf-1".into();
        asset
    }

    #[test]
    fn changed_and_quarantined_assets_are_rejected() {
        let original = asset();
        let file = FrozenFileReference::from(&original);
        validate_asset(&file, &original).unwrap();

        let mut changed = original.clone();
        changed.base.version += 1;
        assert!(matches!(validate_asset(&file, &changed), Err(Error::ConflictError(_))));

        changed = original;
        changed.security_scan_status = SecurityScanStatus::Quarantined;
        assert!(matches!(validate_asset(&file, &changed), Err(Error::Forbidden(_))));
    }

    #[test]
    fn inherited_limit_counts_distinct_frozen_files() {
        let file = FrozenFileReference::from(&asset());
        let mut repeated = vec![file.clone(); 101];
        finish_inherited_files(&mut repeated).unwrap();
        assert_eq!(repeated.as_slice(), std::slice::from_ref(&file));

        let mut distinct = (0..100)
            .map(|index| FrozenFileReference {
                file_asset_id: FileAssetId::new(index.to_string()),
                ..file.clone()
            })
            .collect();
        finish_inherited_files(&mut distinct).unwrap();
        distinct.push(file);
        assert!(matches!(finish_inherited_files(&mut distinct), Err(Error::ConflictError(_))));
    }

    #[test]
    fn contract_material_must_be_pdf() {
        let mut file = asset();
        require_contract_pdf(&file).unwrap();
        file.content_type = "text/html".into();
        assert!(matches!(require_contract_pdf(&file), Err(Error::ConflictError(_))));
    }
}
