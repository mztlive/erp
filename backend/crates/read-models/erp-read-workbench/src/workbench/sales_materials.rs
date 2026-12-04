//! 已授权销售来源的正式修订、锁定合同与冻结文件。
use std::collections::BTreeSet;

use erp_contract::service::contract::materials::{locked_contract, previous_pdf};
use erp_core::file_reference::FrozenFileReference;
use erp_query_error::Result;
use erp_sales::dto::sales_order::RevisionMaterials;
use erp_sales::entity::sales_order::SalesOrderRevision;
use erp_sales::service::sales_order::materials::{
    SalesApprovalSource, SalesSubmissionKind, material_customer, previous_material_revision, revision_source,
};
use erp_support::service::file_asset::{finish_inherited_files, include_contract};
use erp_workflow::DocumentType;
use erp_workflow::entity::approval_integration::display_snapshot::ApprovalBriefSection;
use erp_workflow::service::approval::frozen_materials::for_submission;
use mongodb::Database;
use persistence_core::Executor;

/// 从正式销售修订读取精确版本的合同正文与冻结附件。
pub async fn revision_materials(
    db: &Database,
    revision: &SalesOrderRevision,
    executor: &mut dyn Executor,
) -> Result<RevisionMaterials> {
    let source = revision_source(db, revision, executor).await?;
    let pdf = if let Some(id) = &revision.contract_revision_id {
        let contract = locked_contract(db, id, executor).await?;
        let customer = material_customer(db, revision, source.as_ref(), executor).await?;
        Some(contract.pdf_for_customer(
            &customer,
            &revision.customer_snapshot.customer_name,
            revision.contract_snapshot.as_ref().map(|snapshot| snapshot.contract_no.as_str()),
        )?)
    } else {
        None
    };
    let mut files = frozen_files(db, revision, source, executor).await?;
    include_contract(db, &mut files, pdf.as_ref(), executor).await?;
    Ok(RevisionMaterials { files, contract_pdf_id: pdf })
}

async fn frozen_files(
    db: &Database,
    revision: &SalesOrderRevision,
    mut source: Option<SalesApprovalSource>,
    executor: &mut dyn Executor,
) -> Result<Vec<FrozenFileReference>> {
    let mut files = Vec::new();
    let mut child = revision.clone();
    let mut visited = BTreeSet::from([child.base.id.clone()]);
    let mut inherited = false;
    while let Some(current) = source {
        let kind = match current.kind {
            SalesSubmissionKind::GoodsService => DocumentType::SalesOrder,
            SalesSubmissionKind::Voucher => DocumentType::VoucherSalesOrder,
            SalesSubmissionKind::Change => DocumentType::SalesChangeOrder,
        };
        let mut captured =
            for_submission(db, kind, &current.document_id, current.submission_no, executor).await?;
        if inherited && let Some(id) = &child.contract_revision_id {
            let pdf = previous_pdf(db, id, executor).await?;
            captured.retain(|file| file.file_asset_id != pdf);
        }
        files.extend(captured);

        let Some(id) = current.base_revision_id else { break };
        child = previous_material_revision(db, &child, &id, &mut visited, executor).await?;
        source = revision_source(db, &child, executor).await?;
        inherited = true;
    }
    finish_inherited_files(&mut files)?;
    Ok(files)
}

/// 读取销售变更提交继承的历史凭证，剔除被替换的合同正文。
pub async fn change_evidence(
    db: &Database,
    submission: &erp_sales::entity::sales_review::SalesChangeSubmission,
    executor: &mut dyn Executor,
) -> Result<(Vec<FrozenFileReference>, Option<ApprovalBriefSection>)> {
    match change_files(db, submission, executor).await {
        Ok(files) => Ok((files, None)),
        Err(error) => {
            super::approval_materials::related_sales::material_unavailable(error)?;
            let reason = ApprovalBriefSection::new(
                "原销售凭证".into(),
                "暂不可读取，请联系销售核对资料后再审批".into(),
            );
            Ok((Vec::new(), Some(reason)))
        },
    }
}

async fn change_files(
    db: &Database,
    submission: &erp_sales::entity::sales_review::SalesChangeSubmission,
    executor: &mut dyn Executor,
) -> Result<Vec<FrozenFileReference>> {
    let base = erp_sales::service::sales_order::materials::change_base(db, submission, executor).await?;
    let source = revision_source(db, &base, executor).await?;
    let mut files = frozen_files(db, &base, source, executor).await?;
    if let Some(id) = &base.contract_revision_id {
        let pdf = previous_pdf(db, id, executor).await?;
        files.retain(|file| file.file_asset_id != pdf);
    }
    erp_support::service::file_asset::validate_materials(db, &files, executor).await?;
    Ok(files)
}
