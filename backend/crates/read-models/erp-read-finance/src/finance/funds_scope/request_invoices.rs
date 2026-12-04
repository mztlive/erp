//! 开票申请关联的已开发票及附件；沿用开票申请详情 DataScope 边界，不暴露草稿或跨申请票据。

use std::collections::{BTreeMap, BTreeSet};

use application_core::AuditActor;
use erp_core::common::time::BusinessDate;
use erp_core::money::Amount;
use erp_finance::entity::receivable::{Invoice, InvoiceDirection, InvoiceKind, InvoiceStatus};
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use persistence_core::{Executor, Transactional};
use serde::Serialize;

use super::FundsAccess;
use crate::Result;
use crate::finance::document_files::{
    FinancialFileView, financial_document_files, matching_file, published_invoice,
};

/// 开票申请关联的正式发票及其可下载附件。
#[derive(Debug, Clone, Serialize)]
pub struct InvoiceRequestIssuedInvoiceView {
    pub invoice_id: String,
    pub invoice_code: Option<String>,
    pub invoice_no: Option<String>,
    pub invoice_kind: InvoiceKind,
    pub invoice_kind_label: &'static str,
    pub status: InvoiceStatus,
    pub status_label: &'static str,
    pub invoice_date: Option<BusinessDate>,
    pub gross_amount: Amount,
    pub net_amount: Option<Amount>,
    pub tax_amount: Option<Amount>,
    pub original_invoice_id: Option<String>,
    pub created_at: u64,
    pub files: Vec<FinancialFileView>,
}

impl FundsAccess {
    /// 读取开票申请对应的已登记发票（含冲销原蓝票的红票）及其安全附件清单。
    ///
    /// 在同一事务中执行开票申请详情授权并在交付前重验授权边界；
    /// 不可见申请、缺失来源销售单或授权变化时拒绝。
    pub async fn request_issued_invoices_scoped(
        &self,
        id: &str,
        actor: &AuditActor,
    ) -> Result<Vec<InvoiceRequestIssuedInvoiceView>> {
        let this = self.clone();
        let actor = actor.clone();
        let id = id.to_string();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { this.load_request_issued_invoices(&id, &actor, executor).await })
            })
            .await
    }

    async fn load_request_issued_invoices(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Vec<InvoiceRequestIssuedInvoiceView>> {
        let (request, authorization, _, _) = self.authorize_request_detail(id, actor, executor).await?;

        let blue_candidates =
            self.db.invoices().find_by_sales_invoice_request_id(&request.base.id, executor).await?;
        let blue_invoices: Vec<Invoice> = blue_candidates
            .into_iter()
            .filter(|invoice| {
                invoice.invoice_direction == InvoiceDirection::Sales
                    && invoice.invoice_kind == InvoiceKind::Blue
                    && published_invoice(invoice.stable.status())
            })
            .collect();

        let blue_ids: Vec<String> = blue_invoices.iter().map(|invoice| invoice.base.id.clone()).collect();
        let red_candidates = self.db.invoices().find_by_original_invoice_ids(&blue_ids, executor).await?;
        let red_invoices: Vec<Invoice> = red_candidates
            .into_iter()
            .filter(|invoice| {
                invoice.invoice_direction == InvoiceDirection::Sales
                    && invoice.invoice_kind == InvoiceKind::Red
                    && published_invoice(invoice.stable.status())
            })
            .collect();

        let invoices = merge_and_sort_request_invoices(blue_invoices, red_invoices);
        let mut views = Vec::with_capacity(invoices.len());
        for invoice in invoices {
            let display_no = invoice.invoice_no.clone().unwrap_or_else(|| "附件登记".into());
            let mut seen_assets = BTreeSet::new();
            let files = financial_document_files(&self.db, &invoice.base.id, &display_no, executor)
                .await?
                .into_iter()
                .filter(|file| seen_assets.insert(file.file_asset_id.clone()))
                .collect();
            views.push(build_issued_invoice_view(invoice, files));
        }

        authorization.deliver(executor).await?;
        Ok(views)
    }
}

/// 按发票与资产双键匹配当前开票申请可见的发票文件，禁止跨票或跨资产下载。
pub fn matching_request_invoice_file<'a>(
    invoices: &'a [InvoiceRequestIssuedInvoiceView],
    invoice_id: &str,
    asset_id: &str,
) -> Result<&'a FinancialFileView> {
    let invoice = invoices
        .iter()
        .find(|row| row.invoice_id == invoice_id)
        .ok_or_else(crate::errors::invoice_file_not_downloadable)?;
    matching_file(&invoice.files, invoice_id, Some(asset_id))
}

// 合并并稳定排序同一开票申请关联的蓝票与对应红票：去重后按创建时间倒序、主键倒序输出。
fn merge_and_sort_request_invoices(blue: Vec<Invoice>, red: Vec<Invoice>) -> Vec<Invoice> {
    let mut by_id = BTreeMap::new();
    for invoice in blue.into_iter().chain(red) {
        by_id.entry(invoice.base.id.clone()).or_insert(invoice);
    }
    let mut merged: Vec<Invoice> = by_id.into_values().collect();
    merged.sort_by(|left, right| {
        right.base.created_at.cmp(&left.base.created_at).then_with(|| right.base.id.cmp(&left.base.id))
    });
    merged
}

fn build_issued_invoice_view(
    invoice: Invoice,
    files: Vec<FinancialFileView>,
) -> InvoiceRequestIssuedInvoiceView {
    let status = invoice.stable.status();
    InvoiceRequestIssuedInvoiceView {
        invoice_id: invoice.base.id,
        invoice_code: invoice.invoice_code,
        invoice_no: invoice.invoice_no,
        invoice_kind: invoice.invoice_kind,
        invoice_kind_label: invoice.invoice_kind.label(),
        status,
        status_label: status.label(),
        invoice_date: invoice.invoice_date,
        gross_amount: invoice.gross_amount,
        net_amount: invoice.net_amount,
        tax_amount: invoice.tax_amount,
        original_invoice_id: invoice.original_invoice_id.map(|id| id.to_string()),
        created_at: invoice.base.created_at,
        files,
    }
}

#[cfg(test)]
mod tests {
    use entity_core::BaseModel;
    use erp_core::common::stable::StableBase;
    use erp_core::common::time::BusinessDate;
    use erp_core::ids::{InvoiceId, PartyId};
    use erp_finance::entity::receivable::{AccountingDirection, InvoiceData};

    use super::*;
    use crate::Error;

    fn sample_invoice(
        id: &str,
        kind: InvoiceKind,
        status: InvoiceStatus,
        created_at: u64,
        original: Option<&str>,
    ) -> Invoice {
        let mut invoice = Invoice::new(
            InvoiceId::new(id),
            InvoiceData {
                invoice_direction: InvoiceDirection::Sales,
                invoice_kind: kind,
                party_id: PartyId::new("party-1"),
                invoice_code: None,
                invoice_no: format!("INV-{id}"),
                invoice_date: BusinessDate::from_ymd(2026, 11, 26).unwrap(),
                gross_amount: "420.00".parse().unwrap(),
                net_amount: "371.68".parse().unwrap(),
                tax_amount: "48.32".parse().unwrap(),
                rounding_adjustment_amount: Amount::zero(),
                rounding_reason: None,
                original_invoice_id: original.map(InvoiceId::new),
            },
            "actor",
        )
        .unwrap();
        invoice.base = BaseModel { id: id.into(), created_at, ..BaseModel::fake() };
        invoice.stable = StableBase { status, ..invoice.stable };
        invoice.accounting_direction = match kind {
            InvoiceKind::Blue => AccountingDirection::Increase,
            InvoiceKind::Red => AccountingDirection::Decrease,
        };
        invoice
    }

    #[test]
    fn merges_blue_and_red_invoices_deterministically_newest_first() {
        let blue = sample_invoice("inv-1", InvoiceKind::Blue, InvoiceStatus::RedInvoiced, 100, None);
        let red = sample_invoice("inv-2", InvoiceKind::Red, InvoiceStatus::Registered, 200, Some("inv-1"));
        let blue_reissued = sample_invoice("inv-3", InvoiceKind::Blue, InvoiceStatus::Registered, 300, None);

        let merged = merge_and_sort_request_invoices(
            vec![blue.clone(), blue_reissued.clone()],
            vec![red.clone(), blue],
        );
        let ids: Vec<&str> = merged.iter().map(|row| row.base.id.as_str()).collect();
        assert_eq!(ids, vec!["inv-3", "inv-2", "inv-1"]);
    }

    #[test]
    fn matching_file_requires_both_invoice_and_asset_to_match() {
        let blue = sample_invoice("inv-1", InvoiceKind::Blue, InvoiceStatus::Registered, 100, None);
        let file = FinancialFileView {
            document_id: "inv-1".into(),
            document_no: "INV-inv-1".into(),
            file_asset_id: "asset-1".into(),
            file_name: "发票.pdf".into(),
            content_type: "application/pdf".into(),
            byte_size: 1024,
        };
        let rows = vec![build_issued_invoice_view(blue, vec![file])];

        assert!(matching_request_invoice_file(&rows, "inv-1", "asset-1").is_ok());
        assert!(matches!(matching_request_invoice_file(&rows, "inv-2", "asset-1"), Err(Error::NotFound(_))));
        assert!(matches!(matching_request_invoice_file(&rows, "inv-1", "asset-2"), Err(Error::NotFound(_))));
    }

    #[test]
    fn evidence_invoice_view_preserves_missing_ticket_fields() {
        let mut evidence = Invoice::from_evidence(
            InvoiceId::new("inv-ev"),
            PartyId::new("party-1"),
            "420.00".parse().unwrap(),
            "actor",
        )
        .unwrap();
        evidence.mark_registered("actor").unwrap();

        let view = build_issued_invoice_view(evidence, Vec::new());
        assert_eq!(view.invoice_id, "inv-ev");
        assert!(view.invoice_no.is_none());
        assert!(view.invoice_date.is_none());
        assert!(view.net_amount.is_none());
        assert!(view.tax_amount.is_none());
        assert_eq!(view.gross_amount, "420.00".parse().unwrap());
        assert_eq!(view.status, InvoiceStatus::Registered);
        assert_eq!(view.status_label, "已登记");
    }
}
