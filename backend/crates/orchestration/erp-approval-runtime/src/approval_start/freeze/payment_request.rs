//! 付款申请审批材料只追溯本次逐采购冻结的销售版本与直接对账附件。
use std::collections::{BTreeMap, BTreeSet};

use erp_finance::entity::payable::PurchasePaymentRequest;
use erp_finance::repository::PurchasePaymentRequestSnapshotExt;
use erp_query_error::Result;
use erp_read_workbench::workbench::approval_materials::{payment_sales_display, revision_materials};
use erp_sales::repository::SalesOrderExt;
use erp_workflow::DocumentType;
use erp_workflow::entity::approval_integration::display_snapshot::ApprovalRelatedSalesSnapshot;
use erp_workflow::entity::approval_integration::{ApprovalMaterialFile, ApprovalSubjectSnapshot};
use mongodb::Database;
use persistence_core::Executor;

use crate::errors::freeze as errors;

pub(super) async fn direct_ids(
    db: &Database,
    snapshot: &ApprovalSubjectSnapshot,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    if snapshot.document_type != DocumentType::PurchasePaymentRequest {
        return Ok(Vec::new());
    }
    let request = frozen_request(db, snapshot, executor).await?;
    Ok(request.data.attachment_ids)
}

pub(super) async fn capture(
    db: &Database,
    snapshot: &ApprovalSubjectSnapshot,
    executor: &mut dyn Executor,
) -> Result<(Vec<ApprovalRelatedSalesSnapshot>, Vec<ApprovalMaterialFile>)> {
    let request = frozen_request(db, snapshot, executor).await?;
    let mut sources = BTreeMap::new();
    let mut files = BTreeSet::new();
    let mut materials = Vec::new();
    for line in &request.lines {
        for source in &line.source_snapshot.sales_sources {
            let key = (source.sales_order_id.clone(), source.sales_revision_id.clone());
            sources.entry(key).or_insert(source);
        }
        files.extend(line.source_snapshot.allowed_attachment_ids.iter().cloned());
    }

    let mut displays = Vec::new();
    for source in sources.into_values() {
        let revision = db
            .sales_order_revisions()
            .find_by_id(&source.sales_revision_id, executor)
            .await?
            .filter(|revision| {
                revision.sales_order_id.as_ref() == source.sales_order_id
                    && revision.settlement_party_id.as_ref() == request.payer_party_id
            })
            .ok_or_else(errors::payment_frozen_source_owner_mismatch)?;
        let permitted = revision_materials(db, &revision, executor).await?.files;
        materials.extend(permitted.into_iter().filter(|file| files.contains(file.file_asset_id.as_ref())));
        displays.push(payment_sales_display(source)?);
    }

    if materials.iter().map(|file| file.file_asset_id.to_string()).collect::<BTreeSet<_>>() != files {
        return Err(errors::payment_source_allowed_files_mismatch());
    }
    Ok((displays, materials))
}

async fn frozen_request(
    db: &Database,
    snapshot: &ApprovalSubjectSnapshot,
    executor: &mut dyn Executor,
) -> Result<PurchasePaymentRequest> {
    db.purchase_payment_request_snapshots()
        .find_for_version(&snapshot.business_object_id, snapshot.subject_version, executor)
        .await?
        .filter(|frozen| {
            frozen.request_id == snapshot.business_object_id
                && frozen.request.base.id == snapshot.business_object_id
                && frozen.request.submission_version == snapshot.subject_version
                && frozen.approval_instance_id == snapshot.approval_process_instance_id.as_ref()
                && frozen.request.approval_instance_id.as_deref()
                    == Some(snapshot.approval_process_instance_id.as_ref())
        })
        .map(|frozen| frozen.request)
        .ok_or_else(errors::payment_approval_submission_mismatch)
}
