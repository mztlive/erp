//! 按开票申请版本读取审批展示所需的申请、应收与销售依据。
use erp_finance::entity::receivable::SalesInvoiceRequest;
use erp_finance::repository::ReceivableExt;
use erp_workflow::entity::approval_integration::display_snapshot::{
    ApprovalBriefSection, ApprovalInvoiceRequestLine, ApprovalInvoiceRequestSnapshot,
    ApprovalRelatedSalesSnapshot,
};
use erp_workflow::entity::approval_integration::{ApprovalMaterialFile, ApprovalSubjectSnapshot};
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
use crate::workbench::sales_materials::revision_materials;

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

/// 开票申请版本及其销售、文件依据的展示投影。
pub struct InvoiceApprovalMaterials {
    pub sales: ApprovalRelatedSalesSnapshot,
    pub files: Vec<ApprovalMaterialFile>,
    pub request: ApprovalInvoiceRequestSnapshot,
    pub submitted_at: ApprovalBriefSection,
}

/// 返回申请版本对应的开票摘要、销售来源和可读附件，缺失的历史材料标注在摘要中。
pub async fn capture(
    db: &Database,
    snapshot: &ApprovalSubjectSnapshot,
    executor: &mut dyn Executor,
) -> Result<InvoiceApprovalMaterials> {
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
    Ok(InvoiceApprovalMaterials {
        sales: source,
        files,
        request: request_snapshot(request),
        submitted_at: ApprovalBriefSection::new(
            "申请时间".into(),
            super::brief::format_instant_datetime(snapshot.payload.submitted_at),
        ),
    })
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
