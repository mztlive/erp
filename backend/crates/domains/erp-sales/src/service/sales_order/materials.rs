//! 销售正式修订的审批提交来源及历史版本继承约束。

use std::collections::BTreeSet;

use erp_core::ids::{CustomerAccountId, SalesOrderRevisionId};
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
use crate::entity::sales_order::{BusinessType, SalesOrderRevision};
use crate::error::messages::sales_order;
use crate::repository::{SalesOrderExt, SalesReviewExt};

#[derive(Clone, Copy)]
pub enum SalesSubmissionKind {
    GoodsService,
    Voucher,
    Change,
}

/// 已通过销售审批的来源身份，不接受当前销售草稿替代。
#[derive(Clone)]
pub struct SalesApprovalSource {
    pub kind: SalesSubmissionKind,
    pub document_id: String,
    pub submission_no: u32,
    pub customer_id: CustomerAccountId,
    pub base_revision_id: Option<SalesOrderRevisionId>,
}

/// 继承关系必须指向同单更旧版本，且每个版本只访问一次。
pub fn validate_inheritance(
    child: &SalesOrderRevision,
    base: &SalesOrderRevision,
    visited: &mut BTreeSet<String>,
) -> Result<()> {
    if child.sales_order_id != base.sales_order_id
        || base.revision.revision_no >= child.revision.revision_no
        || visited.len() >= 100
        || !visited.insert(base.base.id.clone())
    {
        return Err(sales_order::sales_evidence_inheritance_ambiguous());
    }
    Ok(())
}

/// 导入版本没有销售审批材料；审批版本的提交身份必须与修订精确匹配。
pub async fn revision_source(
    db: &Database,
    revision: &SalesOrderRevision,
    executor: &mut dyn Executor,
) -> Result<Option<SalesApprovalSource>> {
    let Some(id) = revision.content_hash.strip_prefix("sub:") else { return Ok(None) };
    if let Some(submission) = db.sales_order_submissions().find_by_id(id, executor).await? {
        if submission.sales_order_id != revision.sales_order_id
            || submission.contract_revision_id != revision.contract_revision_id
            || submission.gross_amount != revision.gross_amount
        {
            return Err(sales_order::sales_revision_approval_submission_mismatch());
        }
        let kind = match submission.business_type {
            BusinessType::Voucher => SalesSubmissionKind::Voucher,
            BusinessType::GoodsService => SalesSubmissionKind::GoodsService,
        };
        return Ok(Some(SalesApprovalSource {
            kind,
            document_id: submission.sales_order_id.to_string(),
            submission_no: submission.submission_no,
            customer_id: submission.customer_id,
            base_revision_id: None,
        }));
    }

    let submission = db
        .sales_change_submissions()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(sales_order::sales_revision_approval_submission_missing)?;
    if submission.sales_order_id != revision.sales_order_id
        || submission.contract_revision_id != revision.contract_revision_id
        || submission.gross_amount != revision.gross_amount
    {
        return Err(sales_order::sales_revision_change_submission_mismatch());
    }
    Ok(Some(SalesApprovalSource {
        kind: SalesSubmissionKind::Change,
        document_id: submission.sales_change_order_id.to_string(),
        submission_no: submission.submission_no,
        customer_id: submission.customer_id,
        base_revision_id: Some(submission.base_revision_id),
    }))
}

/// 当前提交材料读取完成后，沿其变更来源取回前一正式销售修订并核对继承关系。
pub async fn previous_material_revision(
    db: &Database,
    child: &SalesOrderRevision,
    id: &SalesOrderRevisionId,
    visited: &mut BTreeSet<String>,
    executor: &mut dyn Executor,
) -> Result<SalesOrderRevision> {
    let base = db
        .sales_order_revisions()
        .find_by_id(id.as_ref(), executor)
        .await?
        .ok_or_else(sales_order::sales_change_original_revision_missing)?;
    validate_inheritance(child, &base, visited)?;
    Ok(base)
}

/// 返回精确变更提交的原销售版本。
pub async fn change_base(
    db: &Database,
    submission: &crate::entity::sales_review::SalesChangeSubmission,
    executor: &mut dyn Executor,
) -> Result<SalesOrderRevision> {
    db.sales_order_revisions()
        .find_by_id(submission.base_revision_id.as_ref(), executor)
        .await?
        .filter(|base| base.sales_order_id == submission.sales_order_id)
        .ok_or_else(sales_order::sales_change_base_revision_mismatch)
}

/// 合同校验优先使用提交时的客户，导入修订沿单据取回客户身份。
pub async fn material_customer(
    db: &Database,
    revision: &SalesOrderRevision,
    source: Option<&SalesApprovalSource>,
    executor: &mut dyn Executor,
) -> Result<CustomerAccountId> {
    if let Some(source) = source {
        return Ok(source.customer_id.clone());
    }
    Ok(db
        .sales_orders()
        .find_by_id(revision.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(sales_order::source_sales_order_missing_conflict)?
        .customer_id)
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::ids::SalesOrderId;

    use super::*;
    use crate::entity::sales_order::{HeaderSnapshotData, RevisionSource, SalesOrderRevisionData};

    fn revision(id: &str, order: &str, number: u32) -> SalesOrderRevision {
        SalesOrderRevision::new(
            SalesOrderRevisionId::new(id),
            SalesOrderRevisionData {
                settlement_party_id: "party-1".to_string().into(),
                sales_order_id: SalesOrderId::new(order),
                revision_no: number,
                revision_source: RevisionSource::ErpApproval,
                previous_revision_id: None,
                content_hash: format!("sub:{id}"),
                customer_revision_id: None,
                contract_revision_id: None,
                snapshot: HeaderSnapshotData {
                    customer_name: "客户".into(),
                    contract_no: None,
                    settlement_party_name: None,
                    payment_term_code: "NET30".into(),
                    payment_term_name: "月结30天".into(),
                    invoice_type: "普通发票".into(),
                    tax_point: "0".into(),
                },
                project_name: None,
                business_remark: None,
                voucher_category_sku_id: None,
                voucher_expiry_at: None,
                gross_amount: "12".parse().unwrap(),
                net_amount: "12".parse().unwrap(),
                tax_amount: "0".parse().unwrap(),
                effective_at: Instant::from_unix_secs(1_800_000_000),
                recorded_at: Instant::from_unix_secs(1_800_000_000),
            },
        )
        .unwrap()
    }

    #[test]
    fn evidence_inheritance_accepts_only_unvisited_older_revisions_of_the_same_sale() {
        let child = revision("new", "sales-1", 2);
        let base = revision("old", "sales-1", 1);
        let mut visited = BTreeSet::from([child.base.id.clone()]);
        validate_inheritance(&child, &base, &mut visited).unwrap();
        assert!(validate_inheritance(&child, &base, &mut visited).is_err());
        let mut fresh = BTreeSet::from([child.base.id.clone()]);
        assert!(validate_inheritance(&child, &revision("foreign", "sales-other", 1), &mut fresh).is_err());
        assert!(validate_inheritance(&child, &revision("future", "sales-1", 3), &mut fresh).is_err());
        assert!(validate_inheritance(&child, &child, &mut fresh).is_err());
    }
}
