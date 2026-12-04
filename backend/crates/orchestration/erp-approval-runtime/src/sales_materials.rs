//! 已授权采购来源的销售修订材料；不授予普通销售、合同或文件目录访问。

use std::collections::BTreeSet;

use erp_contract::{ContractExt, ContractRevision};
use erp_query_error::Result;
use erp_sales::dto::sales_order::RevisionMaterials;
use erp_sales::entity::sales_order::SalesOrderRevision;
use erp_sales::entity::sales_review::SalesChangeSubmission;
use erp_sales::repository::SalesOrderExt;
use erp_sales::service::sales_order::materials::{
    SalesApprovalSource, SalesSubmissionKind, revision_source, validate_inheritance,
};
#[cfg(test)]
use erp_support::FileAsset;
use erp_support::repository::FileAssetExt;
use erp_support::service::file_asset::{require_contract_pdf, validate_materials};
use erp_workflow::entity::approval_integration::{ApprovalMaterialFile, ApprovalSubjectSnapshot};
use erp_workflow::repository::prelude::*;
use erp_workflow::{ApprovalIntegrationExt, DocumentType};
use mongodb::Database;
use persistence_core::Executor;

/// 处理采购来源销售材料时，读取销售正式修订锁定的合同 PDF 与原销售审批冻结的附件。
///
/// # 参数
/// * `db` - 销售与文件事实所在数据库。
/// * `revision` - 已授权采购来源读取阶段锁定的销售修订。
/// * `executor` - 同一读取阶段的执行器。
///
/// # 返回
/// 返回锁定合同正文的文件身份和已验证的冻结材料。旧审批未保存的附件保持缺失。
///
/// # 错误
/// 来源提交不一致、文件变化、删除或安全隔离时拒绝，不补读当前销售附件。
/// 仓储读取失败会返回对应错误。
pub fn revision_materials<'a>(
    db: &'a Database,
    revision: &'a SalesOrderRevision,
    executor: &'a mut dyn Executor,
) -> futures_util::future::BoxFuture<'a, Result<RevisionMaterials>> {
    Box::pin(async move {
        let source = revision_source(db, revision, executor).await?;
        let contract = revision_contract(db, revision, source.as_ref(), executor).await?;
        let mut files = revision_frozen_materials(db, revision, source.as_ref(), executor).await?;

        if let Some(contract) = &contract {
            let id = contract.contract_pdf_file_id.as_ref();
            if files
                .iter()
                .any(|file| file.file_asset_id.as_ref() == id && file.content_type != "application/pdf")
            {
                return Err(crate::errors::frozen_materials::source_sales_contract_not_pdf());
            }
            if !files.iter().any(|file| file.file_asset_id.as_ref() == id) {
                let asset = db
                    .file_assets()
                    .find_by_id(id, executor)
                    .await?
                    .ok_or_else(crate::errors::frozen_materials::source_sales_contract_pdf_not_found)?;
                require_contract_pdf(&asset)?;
                files.push(ApprovalMaterialFile::from(&asset));
            }
        }

        if files.len() > 100 {
            return Err(crate::errors::frozen_materials::sales_contract_and_evidence_limit());
        }
        validate_materials(db, &files, executor).await?;
        Ok(RevisionMaterials {
            files,
            contract_pdf_id: contract.map(|contract| contract.contract_pdf_file_id),
        })
    })
}

// 处理采购来源销售材料时，正式修订只读取其不可变合同指针，不读取合同当前修订。
async fn revision_contract(
    db: &Database,
    revision: &SalesOrderRevision,
    source: Option<&SalesApprovalSource>,
    executor: &mut dyn Executor,
) -> Result<Option<ContractRevision>> {
    let Some(id) = &revision.contract_revision_id else { return Ok(None) };
    let contract = db
        .contract_revisions()
        .find_by_id(id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::frozen_materials::source_sales_locked_contract_revision_missing)?;
    let identity = db
        .contracts()
        .find_by_id(contract.contract_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::frozen_materials::source_sales_locked_contract_missing)?;
    let customer_id = if let Some(source) = source {
        source.customer_id.clone()
    } else {
        let order = db
            .sales_orders()
            .find_by_id(revision.sales_order_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::errors::frozen_materials::source_sales_order_missing_conflict)?;
        order.customer_id
    };

    contract
        .ensure_customer_reference(
            &identity,
            &customer_id,
            revision.contract_snapshot.as_ref().map(|value| value.contract_no.as_str()),
        )
        .map_err(|_| crate::errors::frozen_materials::source_sales_contract_revision_mismatch())?;
    if revision.customer_snapshot.customer_name != contract.customer_snapshot.customer_name {
        return Err(crate::errors::frozen_materials::source_sales_contract_revision_mismatch());
    }
    Ok(Some(contract))
}

/// 处理采购来源销售材料时，变更审批沿准确基准修订继承原销售冻结凭证，不继承旧合同正文。
///
/// # 参数
/// * `db` - 销售修订与文件事实所在数据库。
/// * `submission` - 本次变更审批的精确提交。
/// * `executor` - 原事务执行器。
///
/// # 返回
/// 仍可读取的原成交冻结材料；旧清单为空时保持为空。
///
/// # 错误
/// 跨销售单、版本链错误或历史文件变化时拒绝材料。仓储读取失败会返回对应错误。
pub fn change_evidence<'a>(
    db: &'a Database,
    submission: &'a SalesChangeSubmission,
    executor: &'a mut dyn Executor,
) -> futures_util::future::BoxFuture<'a, Result<Vec<ApprovalMaterialFile>>> {
    Box::pin(async move {
        let base = db
            .sales_order_revisions()
            .find_by_id(submission.base_revision_id.as_ref(), executor)
            .await?
            .filter(|base| base.sales_order_id == submission.sales_order_id)
            .ok_or_else(crate::errors::frozen_materials::sales_change_base_revision_mismatch)?;

        let source = revision_source(db, &base, executor).await?;
        let mut files = revision_frozen_materials(db, &base, source.as_ref(), executor).await?;
        remove_previous_contract(db, &base, &mut files, executor).await?;

        validate_materials(db, &files, executor).await?;
        Ok(files)
    })
}

// 处理采购来源销售材料时，正式修订通过持久化内容身份关联精确销售提交与冻结审批材料。
async fn revision_frozen_materials(
    db: &Database,
    revision: &SalesOrderRevision,
    source: Option<&SalesApprovalSource>,
    executor: &mut dyn Executor,
) -> Result<Vec<ApprovalMaterialFile>> {
    let mut source = source.cloned();
    let mut child = revision.clone();
    let mut visited = BTreeSet::from([child.base.id.clone()]);
    let mut files = Vec::new();
    let mut inherited = false;

    while let Some(current) = source {
        let mut captured = source_materials(db, &current, executor).await?;
        if inherited {
            remove_previous_contract(db, &child, &mut captured, executor).await?;
        }
        files.extend(captured);

        let Some(base_id) = &current.base_revision_id else { break };
        let base = db
            .sales_order_revisions()
            .find_by_id(base_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::errors::frozen_materials::sales_change_original_revision_missing)?;
        validate_inheritance(&child, &base, &mut visited)?;
        source = revision_source(db, &base, executor).await?;
        child = base;
        inherited = true;
    }

    files.sort_by(|left, right| left.file_asset_id.as_ref().cmp(right.file_asset_id.as_ref()));
    files.dedup();
    if files.len() > 100 {
        return Err(crate::errors::frozen_materials::sales_inherited_material_limit());
    }
    Ok(files)
}

// 处理采购来源销售材料时，每个继承节点只读取其原审批冻结白名单，空旧清单保持为空。
async fn source_materials(
    db: &Database,
    source: &SalesApprovalSource,
    executor: &mut dyn Executor,
) -> Result<Vec<ApprovalMaterialFile>> {
    let document_type = match source.kind {
        SalesSubmissionKind::GoodsService => DocumentType::SalesOrder,
        SalesSubmissionKind::Voucher => DocumentType::VoucherSalesOrder,
        SalesSubmissionKind::Change => DocumentType::SalesChangeOrder,
    };
    let snapshots = db
        .approval_subject_snapshots()
        .list_by_business_objects(&[(document_type, source.document_id.clone())], executor)
        .await?;
    selected_materials(&snapshots, document_type, &source.document_id, source.submission_no)
}

// 处理采购来源销售材料时，上一版本的合同正文不作为本版凭证继承；本版合同仍由精确不可变指针独立读取。
async fn remove_previous_contract(
    db: &Database,
    revision: &SalesOrderRevision,
    files: &mut Vec<ApprovalMaterialFile>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(id) = &revision.contract_revision_id else { return Ok(()) };
    let contract = db
        .contract_revisions()
        .find_by_id(id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::frozen_materials::previous_sales_locked_contract_missing)?;
    files.retain(|file| file.file_asset_id != contract.contract_pdf_file_id);
    Ok(())
}

// 处理采购来源销售材料时，只挑精确类型、对象和提交版本，旧快照材料为空时保持为空。
fn selected_materials(
    snapshots: &[ApprovalSubjectSnapshot],
    kind: DocumentType,
    id: &str,
    version: u32,
) -> Result<Vec<ApprovalMaterialFile>> {
    let mut selected = snapshots
        .iter()
        .filter(|snapshot| snapshot.ensure_matches_runtime_subject(kind, id, version).is_ok());
    let Some(snapshot) = selected.next() else { return Ok(Vec::new()) };
    if selected.next().is_some() {
        return Err(crate::errors::frozen_materials::sales_approval_material_ambiguous());
    }
    Ok(snapshot.material_files.clone())
}

#[cfg(test)]
mod tests {

    use bpm::ApprovalProcessInstanceId;
    use entity_core::BaseModel;
    use erp_core::common::time::Instant;
    use erp_core::ids::{ApprovalSubjectSnapshotId, FileAssetId};
    use erp_support::{ContentHmac, FileAssetData, RetentionClass, SensitivityClass};
    use erp_workflow::entity::approval_integration::ApprovalSubjectSnapshotPayload;

    use super::*;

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

    fn snapshot(kind: DocumentType, id: &str, version: u32) -> ApprovalSubjectSnapshot {
        ApprovalSubjectSnapshot::new(
            ApprovalSubjectSnapshotId::new(format!("snapshot-{version}")),
            ApprovalProcessInstanceId::new(format!("instance-{version}")),
            kind,
            id,
            version,
            ApprovalSubjectSnapshotPayload {
                document_no: "XS-1".into(),
                responsible_org_id: "org".into(),
                submitted_by: "sales".into(),
                submitted_at: Instant::from_unix_secs(1_800_000_000),
                counterparty: None,
                total_amount: Some("12".parse().unwrap()),
                total_quantity: Some("1".parse().unwrap()),
                line_count: 1,
            },
        )
        .unwrap()
    }

    #[test]
    fn only_exact_source_submission_supplies_materials_and_legacy_stays_empty() {
        let file = ApprovalMaterialFile::from(&asset());
        let selected =
            snapshot(DocumentType::SalesOrder, "sales-1", 2).with_material_files(vec![file.clone()]).unwrap();
        let legacy = snapshot(DocumentType::SalesOrder, "sales-1", 1);
        assert_eq!(
            selected_materials(&[legacy.clone(), selected.clone()], DocumentType::SalesOrder, "sales-1", 2)
                .unwrap(),
            vec![file]
        );

        for (kind, id, version) in [
            (DocumentType::VoucherSalesOrder, "sales-1", 2),
            (DocumentType::SalesOrder, "sales-other", 2),
            (DocumentType::SalesOrder, "sales-1", 3),
        ] {
            assert!(
                selected_materials(std::slice::from_ref(&selected), kind, id, version).unwrap().is_empty()
            );
        }

        assert!(selected_materials(&[legacy], DocumentType::SalesOrder, "sales-1", 1).unwrap().is_empty());
        assert!(
            selected_materials(&[selected.clone(), selected], DocumentType::SalesOrder, "sales-1", 2)
                .is_err()
        );
    }

    #[test]
    fn contract_material_must_be_pdf() {
        let mut file = asset();
        require_contract_pdf(&file).unwrap();
        file.content_type = "text/html".into();
        assert!(matches!(require_contract_pdf(&file), Err(erp_support::Error::ConflictError(_))));
    }
}
