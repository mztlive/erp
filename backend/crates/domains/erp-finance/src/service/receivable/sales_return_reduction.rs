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
        return Err(Error::BusinessLogicError("销售退货红字冲减金额必须大于零".into()));
    }
    if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
        return Err(Error::Internal("销售退货红字过账需要调用方提供事务".into()));
    }

    let accounts = db.receivable_accounts();
    let mut account = accounts
        .find_primary_by_sales_order(&input.sales_order_id, executor)
        .await?
        .ok_or_else(|| Error::BusinessLogicError("销售单缺少正式应收子账，不能冲减退货红字".into()))?;
    let account_id = ReceivableAccountId::new(account.base.id.clone());
    let entries = db.receivable_entries();
    if let Some(entry) =
        entries.find_sales_return_reduction(&account_id, &input.sales_return_case_id, executor).await?
    {
        ensure_replay_amount(&entry, input.reduction_amount)?;
        return Ok(account);
    }

    account
        .apply_sales_return_reduction(input.reduction_amount, &input.updated_by)
        .map_err(|error| Error::BusinessLogicError(error.to_string()))?;
    let entry = build_entry(ReceivableEntryId::new(next_id()), account_id, &input, BusinessDate::today())?;
    entries.create(&entry, executor).await?;
    accounts.update(&mut account, executor).await?;
    Ok(account)
}

fn ensure_replay_amount(entry: &ReceivableEntry, reduction_amount: Amount) -> Result<()> {
    if entry.amount != reduction_amount {
        return Err(Error::ConflictError("销售退货单已按其他金额过账，请核对原红字分录".into()));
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
}
