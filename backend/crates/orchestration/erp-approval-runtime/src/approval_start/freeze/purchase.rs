//! 冻结采购审批前核对当前待审提交，再读取该次提交的销售依据。
use erp_core::ids::{PurchaseOrderId, PurchaseOrderSubmissionId};
use erp_procurement::entity::purchase_order::{PurchaseOrder, PurchaseOrderSubmission};
use erp_procurement::repository::PurchaseOrderExt;
use erp_query_error::Result;
use erp_read_workbench::workbench::approval_materials::purchase_sources;
use erp_workflow::entity::approval_integration::display_snapshot::ApprovalRelatedSalesSnapshot;
use erp_workflow::entity::approval_integration::{ApprovalMaterialFile, ApprovalSubjectSnapshot};
use mongodb::Database;
use persistence_core::Executor;

use crate::errors::freeze as errors;

pub(super) async fn capture(
    db: &Database,
    snapshot: &ApprovalSubjectSnapshot,
    executor: &mut dyn Executor,
) -> Result<(Vec<ApprovalRelatedSalesSnapshot>, Vec<ApprovalMaterialFile>)> {
    let order_id = PurchaseOrderId::new(&snapshot.business_object_id);
    let order = db
        .purchase_orders()
        .find_by_id(order_id.as_ref(), executor)
        .await?
        .ok_or_else(errors::purchase_approval_source_order_missing)?;
    let submission_id = pending_submission(db, &order, snapshot, executor).await?;
    purchase_sources(db, &order, &submission_id, executor).await
}

// 处理采购审批冻结销售资料的版本事实时，仅读取订单当前指针锁定的正式提交，并在原 Executor 中证明快照版本关系。
async fn pending_submission(
    db: &Database,
    order: &PurchaseOrder,
    snapshot: &ApprovalSubjectSnapshot,
    executor: &mut dyn Executor,
) -> Result<PurchaseOrderSubmissionId> {
    let submission_id = current_submission_id(
        order.approval_subject_version,
        snapshot.subject_version,
        order.current_submission_id.as_deref(),
    )?;
    let submission = db
        .purchase_order_submissions()
        .find_by_id(submission_id.as_ref(), executor)
        .await?
        .ok_or_else(errors::purchase_approval_exact_submission_missing)?;
    validate_submission(
        &PurchaseOrderId::new(&snapshot.business_object_id),
        &submission_id,
        snapshot.subject_version,
        &submission,
    )?;
    Ok(submission_id)
}

// 处理采购审批冻结销售资料的版本事实时，采购单的当前审批版本必须仍对应待冻结的快照，缺指针时不得回退历史提交。
fn current_submission_id(
    order_version: u32,
    subject_version: u32,
    current_id: Option<&str>,
) -> Result<PurchaseOrderSubmissionId> {
    if order_version != subject_version {
        return Err(errors::purchase_approval_source_revision_changed());
    }
    current_id
        .map(PurchaseOrderSubmissionId::new)
        .ok_or_else(errors::purchase_approval_current_submission_missing)
}

// 处理采购审批冻结销售资料的版本事实时，检查跨快照的提交身份与正式序号，提交可用状态由采购实体规则判定。
fn validate_submission(
    order_id: &PurchaseOrderId,
    submission_id: &PurchaseOrderSubmissionId,
    subject_version: u32,
    submission: &PurchaseOrderSubmission,
) -> Result<()> {
    if submission.purchase_order_id != *order_id
        || submission.base.id != submission_id.as_ref()
        || submission.formal_sequence() != Some(subject_version)
    {
        return Err(errors::purchase_approval_frozen_revision_mismatch());
    }
    submission.ensure_pending().map_err(|_| errors::purchase_approval_formal_submission_invalid())
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::ids::{SupplierAccountId, SupplierCommercialProfileRevisionId};
    use erp_procurement::entity::facts::PaymentTermFact;
    use erp_procurement::entity::purchase_order::{
        FulfillmentResponsibility, PaymentSubjectSnapshot, PaymentTermSnapshot, PurchaseOrderSubmissionData,
        PurchaseType, SubmissionStatus, SupplierSnapshot,
    };
    use erp_query_error::Error;

    use super::*;

    fn submission() -> PurchaseOrderSubmission {
        let mut submission = PurchaseOrderSubmission::new(
            PurchaseOrderSubmissionId::new("purchase-submission"),
            PurchaseOrderSubmissionData {
                payment_subject: PaymentSubjectSnapshot::new(
                    "party-1".to_string().into(),
                    "我方公司".into(),
                    "so-1".to_string().into(),
                    "sales-rev-1".to_string().into(),
                )
                .unwrap(),
                purchase_order_id: PurchaseOrderId::new("purchase-order"),
                submission_no: PurchaseOrderSubmission::next_submission_no(&[]).unwrap(),
                supplier_id: SupplierAccountId::new("supplier"),
                purchase_type: PurchaseType::Physical,
                fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
                supplier_revision_id: SupplierCommercialProfileRevisionId::new("supplier-revision"),
                supplier_snapshot: SupplierSnapshot::new("供应商".into()).unwrap(),
                payment_term_snapshot: PaymentTermSnapshot::new("NET-30".into(), false, None, None, |code| {
                    Ok(PaymentTermFact::new(code))
                })
                .unwrap(),
                gross_amount: "30".parse().unwrap(),
                net_amount: "30".parse().unwrap(),
                tax_amount: "0".parse().unwrap(),
            },
        )
        .unwrap();
        submission.submit(Instant::from_unix_secs(1_800_000_000), "actor").unwrap();
        submission
    }

    #[test]
    fn current_submission_matches_padded_formal_number_and_subject_version() {
        let submission = submission();
        let id = current_submission_id(1, 1, Some(&submission.base.id)).unwrap();
        assert_eq!(submission.submission_no, "SUB-000001");
        validate_submission(&PurchaseOrderId::new("purchase-order"), &id, 1, &submission).unwrap();
    }

    #[test]
    fn source_submission_rejects_stale_order_version_or_missing_pointer() {
        assert!(matches!(
            current_submission_id(2, 1, Some("purchase-submission")),
            Err(Error::ConflictError(_))
        ));
        assert!(matches!(current_submission_id(1, 1, None), Err(Error::ConflictError(_))));
    }

    #[test]
    fn source_submission_rejects_wrong_order_identity_or_formal_version() {
        let mut submission = submission();
        let order_id = PurchaseOrderId::new("purchase-order");
        let id = PurchaseOrderSubmissionId::new("purchase-submission");
        assert!(matches!(
            validate_submission(&PurchaseOrderId::new("another-order"), &id, 1, &submission),
            Err(Error::ConflictError(_))
        ));
        assert!(matches!(
            validate_submission(&order_id, &PurchaseOrderSubmissionId::new("old-submission"), 1, &submission),
            Err(Error::ConflictError(_))
        ));

        submission.submission_no = "SUB-000002".into();
        assert!(matches!(validate_submission(&order_id, &id, 1, &submission), Err(Error::ConflictError(_))));
        submission.submission_no = "DRAFT-000001".into();
        assert!(matches!(validate_submission(&order_id, &id, 1, &submission), Err(Error::ConflictError(_))));
    }

    #[test]
    fn source_submission_rejects_draft_superseded_and_completed_submissions() {
        let mut submission = submission();
        let order_id = PurchaseOrderId::new("purchase-order");
        let id = PurchaseOrderSubmissionId::new("purchase-submission");
        for status in [
            SubmissionStatus::Draft,
            SubmissionStatus::Superseded,
            SubmissionStatus::Approved,
            SubmissionStatus::Rejected,
        ] {
            submission.status = status;
            assert!(matches!(
                validate_submission(&order_id, &id, 1, &submission),
                Err(Error::ConflictError(_))
            ));
        }
    }
}
