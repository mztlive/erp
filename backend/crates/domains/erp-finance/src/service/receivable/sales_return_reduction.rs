//! 销售退货红字应收过账。

use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::{ReceivableAccountId, ReceivableEntryId, SalesOrderId, SalesReturnCaseId};
use erp_core::money::Amount;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::entity::receivable::{
    EntryDirection, ReceivableAccount, ReceivableEntry, ReceivableEntryData, ReceivableEntryType,
    SALES_RETURN_REDUCTION_FACT_TYPE, SALES_RETURN_REDUCTION_SOURCE_SEQUENCE,
};
use crate::repository::ReceivableExt;
use crate::repository::prelude::*;
use crate::{Error, Result};

/// 经业务流程确认的销售退货红字金额与来源。
#[derive(Debug, Clone)]
pub struct SalesReturnReductionInput {
    /// 来源销售单，用于定位主应收子账。
    pub sales_order_id: SalesOrderId,
    /// 退货单标识，用于保障同一退货单只冲减一次。
    pub sales_return_case_id: SalesReturnCaseId,
    /// 本次冲减的正数含税金额。
    pub reduction_amount: Amount,
    /// 业务确认的入账时间。
    pub posted_at: Instant,
    /// 本次操作人。
    pub updated_by: String,
}

/// 在调用方事务中追加退货红字分录并按版本更新主应收子账。
/// 已成功过账的退货单按同一金额重试时返回当前子账，金额不一致时拒绝重试。
pub async fn post_sales_return_reduction(
    db: &Database,
    input: SalesReturnReductionInput,
    executor: &mut dyn Executor,
) -> Result<ReceivableAccount> {
    if input.reduction_amount <= Amount::zero() {
        return Err(crate::error::messages::receivable::sales_return_amount_must_be_positive());
    }
    if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
        return Err(crate::error::messages::receivable::sales_return_transaction_failed());
    }

    let accounts = db.receivable_accounts();
    let mut account = accounts
        .find_primary_by_sales_order(&input.sales_order_id, executor)
        .await?
        .ok_or_else(crate::error::messages::receivable::sales_order_receivable_missing)?;
    let account_id = ReceivableAccountId::new(account.base.id.clone());
    let entries = db.receivable_entries();
    if let Some(entry) =
        entries.find_sales_return_reduction(&account_id, &input.sales_return_case_id, executor).await?
    {
        ensure_replay_amount(&entry, input.reduction_amount)?;
        return Ok(account);
    }

    let reserved_total = db
        .sales_invoice_requests()
        .reserved_for_account(&account.base.id, executor)
        .await?
        .iter()
        .fold(Amount::zero(), |sum, request| sum.checked_add(request.reserved()));
    account
        .apply_sales_return_reduction(input.reduction_amount, &input.updated_by)
        .map_err(|error| Error::BusinessLogicError(error.to_string()))?;
    ensure_invoice_request_reservation_covered(account.open_invoiceable_total, reserved_total)?;
    let entry = build_entry(ReceivableEntryId::new(next_id()), account_id, &input, BusinessDate::today())?;
    entries.create(&entry, executor).await?;
    accounts.update(&mut account, executor).await?;
    Ok(account)
}

fn ensure_invoice_request_reservation_covered(
    new_open_invoiceable: Amount,
    reserved_total: Amount,
) -> Result<()> {
    if new_open_invoiceable < reserved_total {
        return Err(crate::error::messages::receivable::return_invoicing_blocked());
    }
    Ok(())
}

fn ensure_replay_amount(entry: &ReceivableEntry, reduction_amount: Amount) -> Result<()> {
    if entry.amount != reduction_amount {
        return Err(crate::error::messages::receivable::sales_return_amount_conflict());
    }
    Ok(())
}

fn build_entry(
    entry_id: ReceivableEntryId,
    account_id: ReceivableAccountId,
    input: &SalesReturnReductionInput,
    due_date: BusinessDate,
) -> Result<ReceivableEntry> {
    let return_id = input.sales_return_case_id.to_string();
    Ok(ReceivableEntry::new(
        entry_id,
        ReceivableEntryData {
            receivable_account_id: account_id,
            entry_type: ReceivableEntryType::SalesReturnReduction,
            direction: EntryDirection::Decrease,
            amount: input.reduction_amount,
            due_date,
            source_fact_type: SALES_RETURN_REDUCTION_FACT_TYPE.into(),
            source_document_id: return_id.clone(),
            source_revision_id: return_id,
            source_sequence: SALES_RETURN_REDUCTION_SOURCE_SEQUENCE,
            posted_at: input.posted_at,
        },
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduction_entry_identifies_the_return_once_and_replay_checks_amount() {
        let input = SalesReturnReductionInput {
            sales_order_id: SalesOrderId::new("sales-1"),
            sales_return_case_id: SalesReturnCaseId::new("return-1"),
            reduction_amount: "80.00".parse().unwrap(),
            posted_at: Instant::from_unix_secs(1_800_000_000),
            updated_by: "operator-1".into(),
        };
        let account_id = ReceivableAccountId::new("account-1");
        let entry = build_entry(
            ReceivableEntryId::new("entry-1"),
            account_id.clone(),
            &input,
            BusinessDate::from_ymd(2026, 9, 7).unwrap(),
        )
        .unwrap();

        assert_eq!(entry.receivable_account_id, account_id);
        assert_eq!(entry.entry_type, ReceivableEntryType::SalesReturnReduction);
        assert_eq!(entry.direction, EntryDirection::Decrease);
        assert_eq!(entry.amount, input.reduction_amount);
        assert_eq!(entry.posted_at, input.posted_at);
        assert_eq!(entry.source_fact_type, "sales_return_case");
        assert_eq!(entry.source_document_id, "return-1");
        assert_eq!(entry.source_revision_id, "return-1");
        assert_eq!(entry.source_sequence, 1);
        assert!(ensure_replay_amount(&entry, "80.00".parse().unwrap()).is_ok());
        assert!(matches!(
            ensure_replay_amount(&entry, "79.99".parse().unwrap()),
            Err(Error::ConflictError(_))
        ));
    }

    #[test]
    fn return_reduction_guard_blocks_when_open_invoiceable_falls_below_reserved_and_allows_after_close() {
        use erp_core::ids::{CustomerAccountId, PartyId, SalesInvoiceRequestId, SalesOrderRevisionId};

        use crate::entity::receivable::{
            AccountReviewStatus, InvoiceRequestData, ReceivableAccountData, SalesInvoiceRequest,
        };

        let amt = |v: &str| v.parse::<Amount>().unwrap();
        let make_account = |invoiced: &str| {
            ReceivableAccount::new(
                ReceivableAccountId::new("acc-1"),
                ReceivableAccountData {
                    sales_order_id: SalesOrderId::new("so-1"),
                    account_seq: 1,
                    customer_id: CustomerAccountId::new("cust-1"),
                    counterparty_party_id: PartyId::new("party-1"),
                    source_sales_order_revision_id: SalesOrderRevisionId::new("rev-1"),
                    review_status: AccountReviewStatus::NotApplicable,
                    reviewed_by: None,
                    reviewed_at: None,
                    review_evidence_reference: None,
                    gross_total: amt("1000"),
                    settled_total: Amount::zero(),
                    invoiceable_total: amt("1000"),
                    invoiced_total: amt(invoiced),
                },
                "sales",
            )
            .unwrap()
        };

        // 1. 尚有 600 已批准申请：红字冲减 400 后剩 600 >= 600，允许；冲减 401 后剩 599 < 600，拒绝。
        let mut exact = make_account("0");
        exact.apply_sales_return_reduction(amt("400"), "finance").unwrap();
        assert!(ensure_invoice_request_reservation_covered(exact.open_invoiceable_total, amt("600")).is_ok());

        let mut short = make_account("0");
        short.apply_sales_return_reduction(amt("401"), "finance").unwrap();
        assert!(matches!(
            ensure_invoice_request_reservation_covered(short.open_invoiceable_total, amt("600")),
            Err(Error::BusinessLogicError(_))
        ));

        // 2. 已开 800 + 待开申请 200：退货冲减 300 导致新可开票余量 0 < 200，须先关闭申请。
        let mut req = SalesInvoiceRequest::new(
            SalesInvoiceRequestId::new("req-1"),
            &make_account("800"),
            InvoiceRequestData {
                amount: amt("200"),
                invoice_title: "测试客户".into(),
                tax_number: "TAX-1".into(),
                seller_name: None,
                seller_tax_number: None,
                invoice_content: "货款".into(),
                lines: Vec::new(),
                reason: "申请开票".into(),
            },
            "sales",
        )
        .unwrap();
        req.submit(amt("200")).unwrap();
        req.approve().unwrap();

        let mut over = make_account("800");
        over.apply_sales_return_reduction(amt("300"), "finance").unwrap();
        assert_eq!(over.open_invoiceable_total, Amount::zero());
        assert_eq!(over.over_invoiced_total, amt("100"));
        assert!(matches!(
            ensure_invoice_request_reservation_covered(over.open_invoiceable_total, req.reserved()),
            Err(Error::BusinessLogicError(_))
        ));

        // 关闭待开票申请后占用归零，允许完成退货红字冲减并进入超开待红票状态。
        assert_eq!(req.close("退货释放开票占用").unwrap(), amt("200"));
        assert_eq!(req.reserved(), Amount::zero());
        assert!(
            ensure_invoice_request_reservation_covered(over.open_invoiceable_total, req.reserved()).is_ok()
        );
    }
}
