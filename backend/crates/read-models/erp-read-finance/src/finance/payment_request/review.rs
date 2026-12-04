//! 详情专用审核依据；复用本申请来源授权，不授予其他申请整单或付款回单资格。

use std::collections::BTreeSet;

use erp_core::ids::{PayableAccountId, PayableEntryId, SalesOrderId, SupplierPaymentId};
use erp_finance::entity::payable::PurchasePaymentRequest;
use erp_finance::entity::receivable::SalesOrderReceivableAmountSummary;
use erp_finance::repository::prelude::*;
use erp_finance::repository::{PayableExt, PurchasePaymentRequestExt, ReceivableExt};
use erp_party::PartyExt;
use erp_sales::repository::SalesOrderExt;
use persistence_core::Executor;

use super::{
    PaymentRequestPayeeBankMeta, PaymentRequestReviewLine, PaymentRequestSalesSummaryView,
    PaymentReviewReservation, PaymentReviewSettlement, PurchasePaymentRequestReadService,
};
use crate::Result;

impl PurchasePaymentRequestReadService {
    // 处理付款申请审核时，读取每张已授权采购的核销与其他申请占用，不扩展文件下载范围。
    //
    // 调用参数：
    // * `request` / `executor` - 已授权申请及同一读取事务。
    //
    // 返回逐采购审核上下文。
    //
    // 来源记录缺失、主体不符或金额异常时拒绝。
    pub(super) async fn review_lines(
        &self,
        request: &PurchasePaymentRequest,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PaymentRequestReviewLine>> {
        let mut rows = Vec::new();
        for line in &request.lines {
            let entries = self
                .db
                .payable_entries()
                .find_entries_by_account(&PayableAccountId::new(&line.payable_account_id), executor)
                .await?;
            let ids: Vec<_> = entries.iter().map(|entry| PayableEntryId::new(&entry.base.id)).collect();
            let allocations =
                self.db.payment_allocations().find_allocations_by_entries(&ids, executor).await?;
            let scope = entries.iter().map(|entry| entry.base.id.clone()).collect();
            let mut settlements = PaymentReviewSettlement::from_allocations(&allocations, &scope)?;
            self.settlement_labels(request, &mut settlements, executor).await?;

            let mut other_requests: Vec<_> = self
                .db
                .purchase_payment_requests()
                .reserved_for_account(&line.payable_account_id, executor)
                .await?
                .iter()
                .filter_map(|other| {
                    PaymentReviewReservation::from_request(other, request, &line.payable_account_id)
                })
                .collect();
            other_requests.sort_by(|left, right| {
                right.created_at.cmp(&left.created_at).then(left.request_id.cmp(&right.request_id))
            });

            let due_dates =
                entries.iter().map(|entry| entry.due_date).collect::<BTreeSet<_>>().into_iter().collect();
            rows.push(PaymentRequestReviewLine {
                payable_account_id: line.payable_account_id.clone(),
                due_dates,
                settlements,
                other_requests,
            });
        }
        Ok(rows)
    }

    // 补齐付款申请审核的展示名称时，批量补齐银行付款单号，金额始终使用本采购核销净额。
    async fn settlement_labels(
        &self,
        request: &PurchasePaymentRequest,
        rows: &mut [PaymentReviewSettlement],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let ids = rows
            .iter()
            .filter_map(|row| row.payment_id.as_deref())
            .map(SupplierPaymentId::new)
            .collect::<Vec<_>>();
        let payments = self.db.supplier_payments().find_supplier_payments_by_ids(&ids, executor).await?;
        for row in rows.iter_mut() {
            let Some(id) = row.payment_id.as_deref() else { continue };
            let payment = payments
                .iter()
                .find(|payment| payment.base.id == id)
                .ok_or_else(crate::errors::purchase_settlement_payment_missing)?;
            if payment.supplier_id.as_ref() != request.supplier_id
                || payment.payer_party_id.as_deref() != Some(request.payer_party_id.as_str())
            {
                return Err(crate::errors::purchase_historical_payment_subject_mismatch());
            }
            row.document_no = Some(payment.payment_no.clone());
            row.occurred_at = payment.paid_at;
        }

        rows.sort_by(|left, right| right.occurred_at.cmp(&left.occurred_at).then(left.id.cmp(&right.id)));
        Ok(())
    }

    // 仅沿本申请已授权的精确销售来源聚合客户回款、销项开票及销售付款条件，不授予销售或应收全局权限。
    pub(super) async fn sales_summaries(
        &self,
        request: &PurchasePaymentRequest,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PaymentRequestSalesSummaryView>> {
        let sources: BTreeSet<(String, String)> = request
            .lines
            .iter()
            .flat_map(|line| line.source_snapshot.sales_sources.iter())
            .map(|source| (source.sales_order_id.clone(), source.sales_revision_id.clone()))
            .collect();

        let mut views = Vec::with_capacity(sources.len());
        for (sales_order_id, sales_revision_id) in sources {
            let summary = self
                .db
                .receivable_accounts()
                .sales_order_amount_summary(&SalesOrderId::new(&sales_order_id), executor)
                .await?;
            let revision = self.db.sales_order_revisions().find_by_id(&sales_revision_id, executor).await?;
            let (payment_term_code, payment_term_name) = revision
                .map(|rev| {
                    (
                        non_empty(rev.payment_term_snapshot.payment_term_code),
                        non_empty(rev.payment_term_snapshot.payment_term_name),
                    )
                })
                .unwrap_or((None, None));
            views.push(build_sales_summary(
                sales_order_id,
                sales_revision_id,
                payment_term_code,
                payment_term_name,
                summary,
            ));
        }
        Ok(views)
    }

    // 补充冻结收款账户的非敏感开户支行与联行号，供财务在显文前直接核对开户信息。
    pub(super) async fn payee_bank_meta(
        &self,
        request: &PurchasePaymentRequest,
        executor: &mut dyn Executor,
    ) -> Result<Option<PaymentRequestPayeeBankMeta>> {
        let Some(snapshot) = &request.payee_account else { return Ok(None) };
        let Some(account) = self.db.party_bank_accounts().find_by_id(&snapshot.account_id, executor).await?
        else {
            return Ok(None);
        };
        if account.party_id.as_ref() != snapshot.supplier_party_id {
            return Ok(None);
        }
        Ok(Some(PaymentRequestPayeeBankMeta {
            bank_account_id: account.base.id,
            bank_branch_name: account.bank_branch_name.and_then(non_empty),
            bank_routing_number: account.bank_routing_number.and_then(non_empty),
        }))
    }
}

fn non_empty(value: String) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn build_sales_summary(
    sales_order_id: String,
    sales_revision_id: String,
    payment_term_code: Option<String>,
    payment_term_name: Option<String>,
    summary: SalesOrderReceivableAmountSummary,
) -> PaymentRequestSalesSummaryView {
    // 直接使用逐账户 open_total 汇总，避免超收子账的盈余跨账户抵销另一开放子账的未收余额。
    let receivable_open_total = summary.open_total;
    PaymentRequestSalesSummaryView {
        sales_order_id,
        sales_revision_id,
        payment_term_code,
        payment_term_name,
        has_receivable_accounts: summary.has_accounts(),
        receivable_gross_total: summary.gross_total,
        received_total: summary.settled_total,
        receivable_open_total,
        sales_invoiced_total: summary.invoiced_total,
    }
}

#[cfg(test)]
mod tests {
    use erp_core::money::Amount;

    use super::*;

    fn amt(value: &str) -> Amount {
        value.parse().unwrap()
    }

    #[test]
    fn build_sales_summary_handles_empty_partial_and_over_settled_receivables() {
        let empty = build_sales_summary(
            "so-1".into(),
            "rev-1".into(),
            None,
            Some("月结30天".into()),
            SalesOrderReceivableAmountSummary::empty(),
        );
        assert!(!empty.has_receivable_accounts);
        assert_eq!(empty.receivable_gross_total, Amount::zero());
        assert_eq!(empty.received_total, Amount::zero());
        assert_eq!(empty.receivable_open_total, Amount::zero());
        assert_eq!(empty.payment_term_name.as_deref(), Some("月结30天"));

        let partial = build_sales_summary(
            "so-2".into(),
            "rev-2".into(),
            Some("POSTPAY_NET30".into()),
            Some("月结30天".into()),
            SalesOrderReceivableAmountSummary {
                account_count: 1,
                gross_total: amt("150.00"),
                settled_total: amt("45.00"),
                invoiced_total: amt("150.00"),
                open_total: amt("105.00"),
                over_settled_total: Amount::zero(),
            },
        );
        assert!(partial.has_receivable_accounts);
        assert_eq!(partial.receivable_open_total, amt("105.00"));
        assert_eq!(partial.sales_invoiced_total, amt("150.00"));

        let over = build_sales_summary(
            "so-3".into(),
            "rev-3".into(),
            None,
            None,
            SalesOrderReceivableAmountSummary {
                account_count: 1,
                gross_total: amt("100.00"),
                settled_total: amt("120.00"),
                invoiced_total: amt("100.00"),
                open_total: Amount::zero(),
                over_settled_total: amt("20.00"),
            },
        );
        assert_eq!(over.receivable_open_total, Amount::zero());

        // 账户 A 超收 20（gross=100, settled=120, open=0），账户 B 未收 100（gross=100, settled=0, open=100），
        // 汇总 open_total=100 不得被账户 A 的超收额跨账户冲减为 80。
        let mixed = build_sales_summary(
            "so-4".into(),
            "rev-4".into(),
            None,
            None,
            SalesOrderReceivableAmountSummary {
                account_count: 2,
                gross_total: amt("200.00"),
                settled_total: amt("120.00"),
                invoiced_total: amt("100.00"),
                open_total: amt("100.00"),
                over_settled_total: amt("20.00"),
            },
        );
        assert_eq!(mixed.receivable_open_total, amt("100.00"));
    }
}
