//! 在开票审批提交事务里冻结申请及对应的销售依据。
use erp_finance::entity::receivable::SalesInvoiceRequest;
use erp_finance::repository::ReceivableExt;
use erp_sales::ports::materials::RevisionMaterialsReader;
use erp_workflow::entity::approval_integration::display_snapshot::{
    ApprovalInvoiceRequestLine, ApprovalInvoiceRequestSnapshot, ApprovalRelatedSalesSnapshot,
};
use erp_workflow::entity::approval_integration::{ApprovalMaterialFile, ApprovalSubjectSnapshot};
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

pub(crate) mod materials;
pub mod source;

async fn request(
    db: &Database,
    id: &str,
    version: u32,
    executor: &mut dyn Executor,
) -> Result<SalesInvoiceRequest> {
    db.sales_invoice_requests()
        .find_by_id(id, executor)
        .await?
        .filter(|row| row.approval_subject_version == version)
        .ok_or_else(crate::errors::workbench_request_missing_or_resubmitted)
}

// 读取开票核对时，在提交事务中锁定销售版本及其允许附件，不补写旧审批。
//
// 调用参数：
// 数据库、本次开票审批快照及原提交事务。
//
// 唯一来源销售快照与该版本的材料清单。
//
// 申请版本或来源不匹配时拒绝；材料不可用时明确记录，基础设施错误继续传播。
pub(super) async fn capture(
    db: &Database,
    snapshot: &ApprovalSubjectSnapshot,
    revision_materials: RevisionMaterialsReader,
    executor: &mut dyn Executor,
) -> Result<(ApprovalRelatedSalesSnapshot, Vec<ApprovalMaterialFile>, ApprovalInvoiceRequestSnapshot)> {
    let request = request(db, &snapshot.business_object_id, snapshot.subject_version, executor).await?;
    let account = db
        .receivable_accounts()
        .find_by_id(request.receivable_account_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::invoice_request_receivable_missing)?;
    source::validate_binding(&request, &account)?;

    let (_, revision, mut source) = source::load(db, &request, executor).await?;
    super::brief::push_section(
        &mut source.source.extra_sections,
        "提交时本笔应收",
        Some(&super::presentation::format_yuan(&account.gross_total)),
        true,
    );

    let files = match revision_materials(db, &revision, executor).await {
        Ok(materials) => materials.files,
        Err(error) => {
            super::approval_materials::related_sales::material_unavailable(error)?;
            super::brief::push_section(
                &mut source.source.extra_sections,
                "合同或凭证",
                Some("暂不可读取，请联系销售核对资料后再审批"),
                false,
            );
            Vec::new()
        },
    };

    source.validate()?;
    Ok((source, files, request_snapshot(request)))
}

fn request_snapshot(request: SalesInvoiceRequest) -> ApprovalInvoiceRequestSnapshot {
    let data = request.data;
    ApprovalInvoiceRequestSnapshot {
        amount: data.amount,
        invoice_title: data.invoice_title,
        tax_number: data.tax_number,
        seller_name: data.seller_name,
        seller_tax_number: data.seller_tax_number,
        invoice_content: data.invoice_content,
        reason: data.reason,
        lines: data
            .lines
            .into_iter()
            .map(|line| ApprovalInvoiceRequestLine {
                content: line.content,
                quantity: line.quantity,
                unit_price: line.unit_price,
            })
            .collect(),
    }
}
