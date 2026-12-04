//! 审批提交身份与不可变附件。
use mongodb::Database;
use persistence_core::Executor;

use crate::entity::approval_integration::{ApprovalMaterialFile, ApprovalSubjectSnapshot};
use crate::repository::prelude::*;
use crate::{ApprovalIntegrationExt, DocumentType, Result};

/// 精确匹配流程类型、业务对象和提交版本，只返回该次审批的冻结材料。
pub async fn for_submission(
    db: &Database,
    kind: DocumentType,
    id: &str,
    version: u32,
    executor: &mut dyn Executor,
) -> Result<Vec<ApprovalMaterialFile>> {
    let snapshots =
        db.approval_subject_snapshots().list_by_business_objects(&[(kind, id.to_owned())], executor).await?;
    selected_materials(&snapshots, kind, id, version)
}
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
        return Err(crate::error::messages::approval::sales_approval_material_ambiguous());
    }
    Ok(snapshot.material_files.clone())
}

#[cfg(test)]
mod tests {
    use bpm::ApprovalProcessInstanceId;
    use erp_core::common::time::Instant;
    use erp_core::ids::ApprovalSubjectSnapshotId;

    use super::*;
    use crate::entity::approval_integration::ApprovalSubjectSnapshotPayload;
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
        let file = ApprovalMaterialFile {
            file_asset_id: erp_core::ids::FileAssetId::new("pdf-1"),
            file_name: "合同.pdf".into(),
            content_type: "application/pdf".into(),
            byte_size: 12,
            content_hmac: "a".repeat(64),
            asset_version: 1,
        };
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
}
