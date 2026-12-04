//! 工作流授权和转派仅取主体存在性、冻结版本及询价责任行。
use erp_finance::repository::{PayableExt, PurchasePaymentRequestExt, ReceivableExt};
use erp_import::LegacyImportExt;
use erp_integration::repository::IntegrationOpsExt;
use erp_inventory::InventoryExt;
use erp_query_error::Result;
use erp_returns::repository::ReturnsExt;
use erp_sales::repository::sales_inquiry::SalesInquiryRepository;
use erp_supply::repository::prelude::*;
use erp_supply::repository::{SupplierFulfillmentExt, SupplierOfferingExt, SupplierSettlementExt};
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::entity::work_item::{WorkItemSubjectVersions, inquiry_subject_version};
use erp_workflow::ports::{ObjectKind, TaskSubject};
use erp_workflow::repository::{ApprovalIntegrationExt, ApprovalSubjectSnapshotRepositoryExt};
use mongodb::Database;
use persistence_core::{Executor, Repository};

pub(super) async fn load(
    db: &Database,
    kind: ObjectKind,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<TaskSubject>> {
    use erp_workflow::entity::work_item::WorkItemBriefObjectKind::*;
    let ids = [id.to_owned()];
    let mut subject = TaskSubject::default();
    let exists = match kind {
        SalesOrder | SalesChangeOrder | PurchaseOrder | PurchaseChangeOrder | Delivery | PurchaseReceipt
        | ElectronicDelivery | ServiceFulfillment => {
            super::order_source::load(db, kind, id, executor).await?.is_some()
        },
        SalesReturnCase | PurchaseReturnOrder => {
            let version = if kind == SalesReturnCase {
                Repository::find_by_id(&db.sales_return_cases(), id, executor)
                    .await?
                    .map(|row| row.approval_subject_version)
            } else {
                Repository::find_by_id(&db.purchase_return_orders(), id, executor)
                    .await?
                    .map(|row| row.approval_subject_version)
            };
            let Some(version) = version else { return Ok(None) };
            subject.subject_versions = WorkItemSubjectVersions::return_approval(version)?;
            true
        },
        SalesInquiry => {
            let Some(inquiry) = SalesInquiryRepository::new(db).by_ids(&ids, executor).await?.pop() else {
                return Ok(None);
            };
            let Some(requirement) = inquiry.task_requirement()? else { return Ok(None) };
            subject.subject_versions =
                WorkItemSubjectVersions::constrained(vec![inquiry_subject_version(requirement.version)])?;
            subject.responsibility_scope_ids =
                Some(requirement.data.lines.iter().map(|line| line.line_id.clone()).collect());
            true
        },
        PurchasePaymentRequest => {
            let objects = [(DocumentType::PurchasePaymentRequest, id.to_owned())];
            let history =
                db.approval_subject_snapshots().list_by_business_objects(&objects, executor).await?;
            let Some(request) = db.purchase_payment_requests().find_by_id(id, executor).await? else {
                return Ok(None);
            };
            subject.subject_versions =
                WorkItemSubjectVersions::constrained(vec![request.submission_version.to_string()])?;
            for snapshot in history {
                subject.subject_versions.register_rework_history(
                    &snapshot.approval_process_instance_id,
                    snapshot.subject_version,
                );
            }
            true
        },
        SupplierOffering => {
            let Some(offering) = db.supplier_offerings().find_by_id(id, executor).await? else {
                return Ok(None);
            };
            let offering_ids = [erp_core::ids::SupplierOfferingId::new(id)];
            let availability = db
                .supplier_offering_availabilities()
                .find_by_offering_ids(&offering_ids, executor)
                .await?
                .pop();
            let versions = offering.stopped_versions(availability.as_ref());
            if versions.is_empty() {
                return Ok(None);
            }
            subject.subject_versions = WorkItemSubjectVersions::constrained(versions)?;
            true
        },
        SupplierFulfillmentOrder => {
            let Some(row) = db.supplier_fulfillment_orders().find_by_id(id, executor).await? else {
                return Ok(None);
            };
            subject.subject_versions =
                WorkItemSubjectVersions::constrained(vec![row.base.version.to_string()])?;
            true
        },
        SupplierPortalRequest => {
            let Some(versions) = portal_versions(db, &ids, executor).await? else { return Ok(None) };
            subject.subject_versions = versions;
            true
        },
        ReceivableAccount => db.receivable_accounts().find_by_id(id, executor).await?.is_some(),
        PayableAccount => db.payable_accounts().find_by_id(id, executor).await?.is_some(),
        CustomerReceipt => db.customer_receipts().find_by_id(id, executor).await?.is_some(),
        SalesInvoiceRequest => db.sales_invoice_requests().find_by_id(id, executor).await?.is_some(),
        CustomerRefund => db.customer_refunds().find_by_id(id, executor).await?.is_some(),
        ReceiptReversal => db.receipt_reversals().find_by_id(id, executor).await?.is_some(),
        SupplierPayment => db.supplier_payments().find_by_id(id, executor).await?.is_some(),
        SupplierRefund => db.supplier_refunds().find_by_id(id, executor).await?.is_some(),
        PaymentReversal => db.payment_reversals().find_by_id(id, executor).await?.is_some(),
        StockAdjustment => db.stock_adjustments().find_by_id(id, executor).await?.is_some(),
        SupplierSettlement => db.supplier_settlement_statements().find_by_id(id, executor).await?.is_some(),
        LegacyImportBatch => db.legacy_import_batches().find_by_id(id, executor).await?.is_some(),
        IntegrationErrorTask => db.integration_error_tasks().find_by_id(id, executor).await?.is_some(),
        ReconciliationDifference => db.reconciliation_differences().find_by_id(id, executor).await?.is_some(),
        // 采购确认没有注册成可办理任务主体。
        ProcurementConfirmation => false,
    };
    Ok(exists.then_some(subject))
}

async fn portal_versions(
    db: &Database,
    ids: &[String],
    executor: &mut dyn Executor,
) -> Result<Option<WorkItemSubjectVersions>> {
    use erp_catalog::portal::CatalogPortalExt;
    use erp_supplier::portal::CooperationRepository;
    use erp_supply::portal::PortalSupplyExt;
    let mut result = None;
    for row in db.portal_applications().list_active_by_ids(ids, executor).await? {
        let versions = row.submissions.iter().map(|v| format!("offering:{}", v.submission_no)).collect();
        merge_versions(&mut result, versions)?;
    }
    for row in db.new_product_drafts().list_active_by_ids(ids, executor).await? {
        let versions = row.submissions.iter().map(|v| format!("new_product:{}", v.id)).collect();
        merge_versions(&mut result, versions)?;
    }
    for row in CooperationRepository::new(db).list_active_by_ids(ids, executor).await? {
        let versions = row.submissions.iter().map(|v| format!("cooperation:{}", v.submission_no)).collect();
        merge_versions(&mut result, versions)?;
    }
    Ok(result)
}

fn merge_versions(target: &mut Option<WorkItemSubjectVersions>, versions: Vec<String>) -> Result<()> {
    if versions.is_empty() {
        return Ok(());
    }
    let versions = WorkItemSubjectVersions::constrained(versions)?;
    if target.is_some() {
        return Err(crate::wiring::errors::workflow::ambiguous_portal_subject());
    }
    *target = Some(versions);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_subject_requires_submissions_from_exactly_one_source() {
        let mut result = None;
        merge_versions(&mut result, Vec::new()).unwrap();
        assert!(result.is_none());
        merge_versions(&mut result, vec!["offering:1".into(), "offering:2".into()]).unwrap();
        assert!(result.as_ref().unwrap().accepts("offering:1"));
        assert!(!result.as_ref().unwrap().accepts("cooperation:1"));
        assert!(merge_versions(&mut result, vec!["cooperation:1".into()]).is_err());
    }
}
