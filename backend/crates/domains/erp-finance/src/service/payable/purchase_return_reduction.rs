//! 已确认采购退货的红字应付过账。

use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::{
    PayableAccountId, PayableEntryId, PurchaseOrderId, PurchaseReturnOrderId, SupplierAccountId,
};
use erp_core::money::Amount;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::entity::payable::{
    EntryDirection, PURCHASE_RETURN_REDUCTION_SOURCE_FACT_TYPE, PURCHASE_RETURN_REDUCTION_SOURCE_SEQUENCE,
    PayableAccount, PayableEntry, PayableEntryData, PayableEntryType,
};
use crate::repository::PayableExt;
use crate::repository::prelude::*;
use crate::{Error, Result};

/// 已确认采购退货的财务过账事实。
#[derive(Debug, Clone)]
pub struct PurchaseReturnReductionInput {
    /// 来源采购单，用于定位应付子账。
    pub purchase_order_id: PurchaseOrderId,
    /// 必须与原应付子账一致的供应商。
    pub supplier_id: SupplierAccountId,
    /// 采购退货单标识，用于保障同一退货单只冲减一次。
    pub purchase_return_order_id: PurchaseReturnOrderId,
    /// 本次冲减的正数含税金额。
    pub reduction_amount: Amount,
    /// 业务确认的入账时间。
    pub posted_at: Instant,
    /// 本次操作人。
    pub updated_by: String,
}

/// 在调用方事务内追加采购退货红字并更新应付子账。
/// 同一退货单与金额重试时返回当前子账，保留原过账事实。
pub async fn post_purchase_return_reduction(
    db: &Database,
    input: PurchaseReturnReductionInput,
    executor: &mut dyn Executor,
) -> Result<PayableAccount> {
    if input.reduction_amount <= Amount::zero() {
        return Err(crate::error::messages::payable::purchase_return_amount_must_be_positive());
    }
    if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
        return Err(crate::error::messages::payable::purchase_return_transaction_failed());
    }
    let mut account =
        db.payable_accounts().find_by_purchase_order(&input.purchase_order_id, executor).await?.ok_or_else(
            crate::error::messages::payable::purchase_order_payable_purchase_return_missing_disallowed,
        )?;
    if account.supplier_id != input.supplier_id {
        return Err(crate::error::messages::payable::purchase_return_supplier_mismatch());
    }

    let account_id = PayableAccountId::new(&account.base.id);
    let entries = db.payable_entries();
    if let Some(existing) =
        entries.find_purchase_return_reduction(&account_id, &input.purchase_return_order_id, executor).await?
    {
        ensure_same_amount(&existing, input.reduction_amount)?;
        return Ok(account);
    }

    account
        .apply_purchase_return_reduction(input.reduction_amount, &input.updated_by)
        .map_err(|error| Error::BusinessLogicError(error.to_string()))?;
    let entry = reduction_entry(PayableEntryId::new(next_id()), account_id, &input, BusinessDate::today())?;
    entries.create(&entry, executor).await?;
    db.payable_accounts().update(&mut account, executor).await?;
    Ok(account)
}

fn ensure_same_amount(entry: &PayableEntry, amount: Amount) -> Result<()> {
    if entry.amount != amount {
        return Err(crate::error::messages::payable::purchase_return_amount_conflict());
    }
    Ok(())
}

fn reduction_entry(
    entry_id: PayableEntryId,
    account_id: PayableAccountId,
    input: &PurchaseReturnReductionInput,
    due_date: BusinessDate,
) -> Result<PayableEntry> {
    let return_order_id = input.purchase_return_order_id.to_string();
    Ok(PayableEntry::new(
        entry_id,
        PayableEntryData {
            payable_account_id: account_id,
            entry_type: PayableEntryType::PurchaseReturnReduction,
            direction: EntryDirection::Decrease,
            amount: input.reduction_amount,
            due_date,
            source_fact_type: PURCHASE_RETURN_REDUCTION_SOURCE_FACT_TYPE.into(),
            source_revision_id: return_order_id.clone(),
            source_document_id: return_order_id,
            source_sequence: PURCHASE_RETURN_REDUCTION_SOURCE_SEQUENCE,
            posted_at: input.posted_at,
        },
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_identity_uses_the_return_order_and_only_accepts_the_same_amount_on_retry() {
        let input = PurchaseReturnReductionInput {
            purchase_order_id: PurchaseOrderId::new("purchase"),
            supplier_id: SupplierAccountId::new("supplier"),
            purchase_return_order_id: PurchaseReturnOrderId::new("return"),
            reduction_amount: "12.34".parse().unwrap(),
            posted_at: Instant::from_unix_secs(1_700_000_000),
            updated_by: "buyer".into(),
        };
        let entry = reduction_entry(
            PayableEntryId::new("entry"),
            PayableAccountId::new("account"),
            &input,
            BusinessDate::from_ymd(2026, 11, 27).unwrap(),
        )
        .unwrap();

        assert_eq!(entry.payable_account_id.as_ref(), "account");
        assert_eq!(entry.source_fact_type, "purchase_return_order");
        assert_eq!(entry.source_document_id, "return");
        assert_eq!(entry.source_revision_id, "return");
        assert_eq!(entry.entry_type, PayableEntryType::PurchaseReturnReduction);
        assert_eq!(entry.direction, EntryDirection::Decrease);
        assert_eq!(entry.source_sequence, 1);
        assert_eq!(entry.posted_at, input.posted_at);
        assert!(ensure_same_amount(&entry, input.reduction_amount).is_ok());
        assert!(matches!(ensure_same_amount(&entry, "12.35".parse().unwrap()), Err(Error::ConflictError(_))));
    }
}
