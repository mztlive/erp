//! 单张采购单的有效付款核销与回单，不返回其他采购单分配或整笔合并付款金额。

use std::collections::BTreeMap;

use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::{PayableAccountId, PurchaseOrderId, SupplierPaymentId};
use erp_core::money::Amount;
use erp_finance::entity::payable::{
    PaymentAllocation, PurchasePaymentRequest, PurchasePaymentRequestStatus, SupplierPayment,
    SupplierPaymentStatus,
};
use erp_finance::repository::PayableExt;
use erp_finance::repository::prelude::*;
use erp_support::FileAssetExt;
use mongodb::Database;
use persistence_core::Executor;
use serde::Serialize;

use super::document_files::{FinancialFileView, readable_file};
use crate::{Error, Result};

/// 采购详情内可见的付款事实；金额仅属于当前采购单。
#[derive(Debug, Clone, Serialize)]
pub struct PurchasePaymentView {
    /// 付款单身份。
    pub payment_id: String,
    /// 付款业务单号。
    pub payment_no: String,
    /// 实际付款时间。
    pub paid_at: Instant,
    /// 当前采购单的净核销金额。
    pub allocated_amount: Amount,
    /// 可读取的银行回单；历史未上传或文件隔离时为空。
    pub receipt: Option<FinancialFileView>,
}

/// 使用已授权采购单及其原事务执行器，读取该单核销净额与可读回单。
pub async fn payment_records(
    db: &Database,
    purchase_id: &PurchaseOrderId,
    executor: &mut dyn Executor,
) -> Result<Vec<PurchasePaymentView>> {
    let Some(account) = db.payable_accounts().find_by_purchase_order(purchase_id, executor).await? else {
        return Ok(vec![]);
    };
    let entries = db
        .payable_entries()
        .find_entries_by_accounts(&[PayableAccountId::new(account.base.id)], executor)
        .await?;
    let ids = entries.into_iter().map(|e| e.base.id.into()).collect::<Vec<_>>();
    let allocations = db.payment_allocations().find_allocations_by_entries(&ids, executor).await?;
    let totals = effective_payment_totals(&allocations);

    let ids = totals.keys().map(|id| SupplierPaymentId::new(id.clone())).collect::<Vec<_>>();
    let payments = db.supplier_payments().find_supplier_payments_by_ids(&ids, executor).await?;

    let mut result = vec![];
    for payment in payments.into_iter().filter(|p| p.status == SupplierPaymentStatus::Posted) {
        let Some(amount) = totals.get(&payment.base.id) else { continue };
        let receipt = receipt_file(db, &payment, executor).await?;
        result.push(PurchasePaymentView {
            payment_id: payment.base.id,
            payment_no: payment.payment_no,
            paid_at: payment.paid_at,
            allocated_amount: *amount,
            receipt,
        });
    }
    result.sort_by(|a, b| b.paid_at.cmp(&a.paid_at).then_with(|| a.payment_id.cmp(&b.payment_id)));
    Ok(result)
}

async fn receipt_file(
    db: &Database,
    payment: &SupplierPayment,
    executor: &mut dyn Executor,
) -> Result<Option<FinancialFileView>> {
    let Some(id) = &payment.bank_receipt_asset_id else { return Ok(None) };
    let file =
        db.file_assets().find_by_id(id, executor).await?.ok_or_else(Error::payment_receipt_file_not_found)?;
    Ok(readable_file(&file)
        .then(|| FinancialFileView::new(payment.base.id.clone(), payment.payment_no.clone(), file)))
}

// 计算财务关联文件金额时，仅给出在本采购应付上仍有正向净核销额的付款，全部冲减不能保留下载资格。
fn effective_payment_totals(allocations: &[PaymentAllocation]) -> BTreeMap<String, Amount> {
    let mut totals = BTreeMap::new();
    for row in allocations {
        let Some(payment_id) = row.source.supplier_payment_id() else { continue };
        let total = totals.entry(payment_id.to_string()).or_insert_with(Amount::zero);
        *total = row.allocation_action.apply_to_net(*total, row.allocated_amount);
    }
    totals.into_iter().filter(|(_, amount)| *amount > Amount::zero()).collect()
}

/// 合并付款申请只返回当前采购来源行，不含其他来源、银行账号或申请总额。
#[derive(Debug, Serialize)]
pub struct FulfillmentRequestView {
    pub request_id: String,
    pub request_no: String,
    pub status: PurchasePaymentRequestStatus,
    pub requested_amount: Amount,
    pub paid_amount: Amount,
    pub remaining_amount: Amount,
    pub closed_amount: Amount,
    pub desired_payment_date: BusinessDate,
}

impl FulfillmentRequestView {
    /// 提取与已授权采购单及其应付子账均匹配的申请分配。
    pub fn for_purchase(
        request: &PurchasePaymentRequest,
        purchase_id: &PurchaseOrderId,
        account_id: &str,
    ) -> Option<Self> {
        let line = request.lines.iter().find(|line| {
            line.purchase_order_id == purchase_id.as_ref() && line.payable_account_id == account_id
        })?;
        Some(Self {
            request_id: request.base.id.clone(),
            request_no: request.request_no.clone(),
            status: request.status,
            requested_amount: line.requested_amount,
            paid_amount: line.paid_amount,
            remaining_amount: line.remaining(),
            closed_amount: line.closed_amount,
            desired_payment_date: request.data.desired_payment_date,
        })
    }
}

#[cfg(test)]
mod tests;
