//! 核销分配沿真实分录和子账还原销售、采购或供应商结算来源。
use std::collections::HashMap;

use erp_core::ids::{CustomerReceiptId, PayableAccountId, SupplierPaymentId};
use mongodb::Database;
use persistence_core::{Executor, Result};

use crate::entity::payable::{PayableAccount, PaymentAllocation};
use crate::entity::receivable::ReceiptAllocation;
use crate::repository::prelude::*;
use crate::repository::{PayableExt, ReceivableExt};

/// 读取回款分配和其真实销售来源。分录或子账缺失时保留对应分配。
pub async fn receipt_links(
    db: &Database,
    ids: &[String],
    executor: &mut dyn Executor,
) -> Result<Vec<(ReceiptAllocation, Option<String>)>> {
    let keys = ids.iter().map(CustomerReceiptId::new).collect::<Vec<_>>();
    let allocations = db.receipt_allocations().find_allocations_by_receipts(&keys, executor).await?;
    let keys = allocations.iter().map(|row| row.receivable_entry_id.clone()).collect::<Vec<_>>();
    let entries = db
        .receivable_entries()
        .find_entries_by_ids(&keys, executor)
        .await?
        .into_iter()
        .map(|row| (row.base.id, row.receivable_account_id))
        .collect::<HashMap<_, _>>();
    let keys = entries.values().map(ToString::to_string).collect::<Vec<_>>();
    let orders = db
        .receivable_accounts()
        .find_accounts_by_ids(&keys, executor)
        .await?
        .into_iter()
        .map(|row| (row.base.id, row.sales_order_id))
        .collect::<HashMap<_, _>>();
    Ok(allocations
        .into_iter()
        .map(|line| {
            let source =
                account_for(line.receivable_entry_id.as_ref(), &entries, &orders).map(ToString::to_string);
            (line, source)
        })
        .collect())
}

/// 一个工作集内的付款核销、原应付分录及仍然存在的子账。
pub struct PaymentLinks {
    /// 已过账的核销和反向分配。
    pub allocations: Vec<PaymentAllocation>,
    /// 每条有效应付分录所指向的原始子账主键。
    pub entry_accounts: HashMap<String, String>,
    /// 以子账主键索引的有效应付子账。
    pub accounts: HashMap<String, PayableAccount>,
}

impl PaymentLinks {
    /// 沿该分配指定的应付分录定位子账，任一引用缺失时返回空。
    pub fn account_for(&self, allocation: &PaymentAllocation) -> Option<&PayableAccount> {
        account_for(allocation.payable_entry_id.as_ref(), &self.entry_accounts, &self.accounts)
    }
}

fn account_for<'a, I: AsRef<str>, T>(
    entry: &str,
    entries: &HashMap<String, I>,
    accounts: &'a HashMap<String, T>,
) -> Option<&'a T> {
    accounts.get(entries.get(entry)?.as_ref())
}

/// 批量解析付款核销的真实子账。保留缺失链节，使调用方能区分零分配和悬空引用。
pub async fn payment_links(
    db: &Database,
    ids: &[String],
    executor: &mut dyn Executor,
) -> Result<PaymentLinks> {
    let keys = ids.iter().map(SupplierPaymentId::new).collect::<Vec<_>>();
    let allocations = db.payment_allocations().find_allocations_by_payments(&keys, executor).await?;
    let keys = allocations.iter().map(|row| row.payable_entry_id.clone()).collect::<Vec<_>>();
    let entry_accounts = db
        .payable_entries()
        .find_entries_by_ids(&keys, executor)
        .await?
        .into_iter()
        .map(|row| (row.base.id, row.payable_account_id.to_string()))
        .collect::<HashMap<_, _>>();
    let keys = entry_accounts.values().map(PayableAccountId::new).collect::<Vec<_>>();
    let accounts = db
        .payable_accounts()
        .find_accounts_by_ids(&keys, executor)
        .await?
        .into_iter()
        .map(|row| (row.base.id.clone(), row))
        .collect();
    Ok(PaymentLinks { allocations, entry_accounts, accounts })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocation_uses_only_its_entry_and_exact_account() {
        let entries = HashMap::from([("entry".into(), "real"), ("missing-account".into(), "deleted")]);
        let accounts = HashMap::from([("real".into(), "order"), ("entry".into(), "unrelated")]);
        assert_eq!(account_for("entry", &entries, &accounts), Some(&"order"));
        assert!(account_for("missing-account", &entries, &accounts).is_none());
        assert!(account_for("real", &entries, &accounts).is_none());
    }
}
