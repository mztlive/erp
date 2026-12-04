//! 采购详情资格与关联付款读取必须在同一事务证明。

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_core::ids::PurchaseOrderId;
use erp_core::money::Amount;
use erp_finance::service::payable::purchase_payments::payment_records;
use erp_support::service::file_asset::document_files::{FinancialFileView, payment_receipt};
use persistence_core::Transactional;
use serde::Serialize;

use super::PurchaseOrderReadService;
use crate::Result;

impl PurchaseOrderReadService {
    /// 处理采购付款明细时，读取已核销到当前采购单的付款及回单展示字段。
    ///
    /// # 参数
    /// `actor` 为当前账号，`id` 为采购单身份。
    ///
    /// # 返回
    /// 按付款时间倒序返回本单有效净核销，合并付款不暴露其他采购分配。
    ///
    /// # 错误
    /// 采购详情资格失效、来源不可见或文件事实读取失败时拒绝。
    pub async fn payment_records(&self, actor: &AuditActor, id: &str) -> Result<Vec<PurchasePaymentView>> {
        let this = self.clone();
        let actor = actor.clone();
        let id = id.to_string();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (_, _, scope) = this.access().resolve_detail(&actor, &id, executor).await?;
                    let records = payment_records(&this.db, &PurchaseOrderId::new(id), executor).await?;
                    let mut views = Vec::with_capacity(records.len());
                    for (payment, allocated_amount) in records {
                        let receipt = payment_receipt(
                            &this.db,
                            &payment.base.id,
                            &payment.payment_no,
                            payment.bank_receipt_asset_id.as_ref(),
                            executor,
                        )
                        .await?;
                        views.push(PurchasePaymentView {
                            payment_id: payment.base.id,
                            payment_no: payment.payment_no,
                            paid_at: payment.paid_at,
                            allocated_amount,
                            receipt,
                        });
                    }
                    scope.validate(executor).await?;
                    Ok(views)
                })
            })
            .await
    }
}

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
