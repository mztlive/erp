//! 仅付款申请自身形成的付款事实及回单取得专用资料关系。

use std::collections::{BTreeSet, HashMap};

use erp_core::ids::FileAssetId;
use erp_finance::entity::payable::{PurchasePaymentRequest, SupplierPayment};
use erp_finance::repository::PayableExt;
use erp_finance::repository::prelude::*;
use erp_read_sales::sales_center::materials::material_from_asset;
use erp_support::repository::{FileAssetExt, FileAssetRepositoryExt};
use erp_workflow::entity::approval_integration::ApprovalMaterialFile;
use persistence_core::Executor;

use super::{PaymentRequestAttachmentView, PaymentRequestPaymentView, PurchasePaymentRequestReadService};
use crate::{Error, Result};

impl PurchasePaymentRequestReadService {
    pub(super) async fn payments(
        &self,
        request: &PurchasePaymentRequest,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PaymentRequestPaymentView>> {
        let rows = self.request_payments(request, executor).await?;
        let receipt_files = self.receipt_files_map(&rows, executor).await?;
        let mut views = Vec::with_capacity(rows.len());
        for payment in rows {
            let receipt = payment.bank_receipt_asset_id.as_ref().and_then(|id| {
                receipt_files.get(id.as_ref()).map(|file| PaymentRequestAttachmentView {
                    file_asset_id: file.file_asset_id.to_string(),
                    file_name: file.file_name.clone(),
                    content_type: file.content_type.clone(),
                    byte_size: file.byte_size,
                })
            });
            views.push(PaymentRequestPaymentView {
                effective_amount: payment.effective_amount(),
                payment_id: payment.base.id,
                payment_no: payment.payment_no,
                paid_at: payment.paid_at,
                amount: payment.amount,
                reversed_amount: payment.reversed_amount,
                allocations: payment.request_allocations,
                receipt,
            });
        }
        Ok(views)
    }

    pub(super) async fn payment_receipts(
        &self,
        request: &PurchasePaymentRequest,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ApprovalMaterialFile>> {
        let rows = self.request_payments(request, executor).await?;
        let receipt_files = self.receipt_files_map(&rows, executor).await?;
        let mut files = Vec::new();
        for payment in &rows {
            if let Some(id) = &payment.bank_receipt_asset_id
                && let Some(file) = receipt_files.get(id.as_ref())
            {
                files.push(file.clone());
            }
        }
        Ok(files)
    }

    async fn request_payments(
        &self,
        request: &PurchasePaymentRequest,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SupplierPayment>> {
        let rows = self.db.supplier_payments().list_for_payment_request(&request.base.id, executor).await?;
        if rows.len() > 10_000 {
            return Err(Error::payment_request_payment_record_limit());
        }

        let accounts = request.lines.iter().map(|line| line.payable_account_id.as_str()).collect();
        if rows.iter().any(|payment| !payment_matches(payment, request, &accounts)) {
            return Err(Error::actual_payment_source_mismatch());
        }
        Ok(rows)
    }

    async fn receipt_files_map(
        &self,
        payments: &[SupplierPayment],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, ApprovalMaterialFile>> {
        let mut ids = Vec::new();
        let mut seen = BTreeSet::new();
        for payment in payments {
            if let Some(id) = &payment.bank_receipt_asset_id
                && seen.insert(id.as_ref().to_string())
            {
                ids.push(FileAssetId::new(id.as_ref()));
            }
        }
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let assets = self.db.file_assets().find_by_ids(&ids, executor).await?;
        let map: HashMap<String, ApprovalMaterialFile> =
            assets.iter().map(|asset| (asset.base.id.clone(), material_from_asset(asset))).collect();
        if ids.iter().any(|id| !map.contains_key(id.as_ref())) {
            return Err(Error::payment_actual_receipt_file_missing());
        }
        Ok(map)
    }
}

fn payment_matches(
    payment: &SupplierPayment,
    request: &PurchasePaymentRequest,
    accounts: &BTreeSet<&str>,
) -> bool {
    payment.payment_request_id.as_deref() == Some(request.base.id.as_str())
        && payment.supplier_id.as_ref() == request.supplier_id
        && payment.payer_party_id.as_deref() == Some(request.payer_party_id.as_str())
        && !payment.request_allocations.is_empty()
        && payment.request_allocations.iter().all(|line| accounts.contains(line.payable_account_id.as_str()))
}
