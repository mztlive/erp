//! 回款逆向核销的财务事务内写入与关联销售标识读取；不持有根事务或退货聚合。

use erp_core::common::time::Instant;
use erp_core::ids::{CustomerReceiptId, ReceiptAllocationId, ReceivableEntryId, SalesOrderId};
use erp_core::money::Amount;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
use crate::entity::receivable::{
    AllocationAction as ReceivableAllocationAction, CustomerReceipt, CustomerReceiptStatus,
    ReceiptAllocation, ReceiptAllocationData, ReceiptReverseChunk, ReceiptReversePlanRow, ReceivableAccount,
    ReceivableEntry,
};
use crate::repository::ReceivableExt;
use crate::repository::prelude::*;
/// 批量索引 helper 已下沉到 [`crate::service::offset_index`]；此处重导出仅保
/// 持既有 `receipt_reversal::` 引用路径兼容，新代码请直引共享模块。
pub use crate::service::offset_index::{
    OffsetFacts, index_required_by_id, unique_account_ids_for_entries, unique_ids_in_first_seen_order,
};

/// 批量读取应收分录及其账户，缺任一项失败关闭。
/// 返回按 ID 索引的分录与账户。
/// 失败条件：缺任一分录或账户时返回 `NotFound`；仓储失败时传播基础设施错误。
/// 调用边界：固定两次批量读取，次数不随冲减块数量增长；不执行条件更新。
///
/// 输入约定：
/// - `entry_ids`：冲减块引用的增加分录 ID；可含重复
/// - `executor`：调用方执行器，须与写入共用事务快照
pub async fn load_receivable_offset_facts(
    db: &Database,
    entry_ids: impl IntoIterator<Item = ReceivableEntryId>,
    executor: &mut dyn Executor,
) -> Result<OffsetFacts<ReceivableEntry, ReceivableAccount>> {
    let unique_entry_ids = unique_ids_in_first_seen_order(entry_ids.into_iter().map(|id| id.to_string()));
    let typed_entry_ids = unique_entry_ids.iter().cloned().map(ReceivableEntryId::new).collect::<Vec<_>>();
    let entries = db.receivable_entries().find_entries_by_ids(&typed_entry_ids, executor).await?;
    let entries = index_required_by_id(
        entries,
        &unique_entry_ids,
        |entry| entry.base.id.clone(),
        |_| crate::error::messages::receivable::receivable_not_found(),
    )?;

    let unique_account_ids = unique_account_ids_for_entries(&entries, &unique_entry_ids, |entry| {
        entry.receivable_account_id.to_string()
    });
    let accounts = db.receivable_accounts().find_accounts_by_ids(&unique_account_ids, executor).await?;
    let accounts = index_required_by_id(
        accounts,
        &unique_account_ids,
        |account| account.base.id.clone(),
        |_| crate::error::messages::receivable::settle_customer_receipt_receivable_not_found(),
    )?;
    Ok(OffsetFacts { entries, accounts })
}

/// 回款冲正前读取原回款并确认已过账；先报告单据不存在，再检查状态。
/// 返回状态为 `Posted` 的客户回款。
/// 失败条件：回款不存在时返回 `NotFound`；状态不是已过账时返回 `BusinessLogicError`；仓储读取失败时返回对应错误。
///
/// 输入约定：
/// - `db`：财务领域数据库。
/// - `receipt_id`：原回款主键。
pub async fn load_posted_receipt(
    db: &Database,
    receipt_id: &CustomerReceiptId,
    executor: &mut dyn Executor,
) -> Result<CustomerReceipt> {
    let receipt = db
        .customer_receipts()
        .find_by_id(receipt_id, executor)
        .await?
        .ok_or_else(crate::error::messages::receivable::load_posted_refund_receipt_not_found)?;
    if receipt.status != CustomerReceiptStatus::Posted {
        return Err(crate::error::messages::receivable::load_posted_receipt_requires_eligible_state());
    }
    Ok(receipt)
}

/// 正式回款冲正时按原分配回冲应收已核销额，追加反向分配并将原回款标为已冲正。
///
/// 在退货域累计额度检查成功后逆向核销并更新原回款；始终复用调用方 Executor。
/// 分配计划、额度写入、逐行 ID 与状态迁移沿原顺序执行。
/// 结果：反向分配写入且原回款迁到 `Reversed` 后无返回值。
/// 失败条件：分配计划失败、分录缺失、超额冲减、状态迁移或仓储失败时返回对应错误。
///
/// 输入约定：
/// - `db`：财务领域数据库。
/// - `receipt`：已过账的原回款。
/// - `amount`：本次冲正金额。
/// - `occurred_at`：冲正发生时间。
/// - `session`：调用方事务执行器。
pub async fn reverse_receipt_allocations(
    db: &Database,
    receipt: CustomerReceipt,
    amount: Amount,
    occurred_at: Instant,
    actor_id: &str,
    session: &mut dyn Executor,
) -> Result<()> {
    let allocations = db
        .receipt_allocations()
        .find_allocations_by_receipts(&[receipt.base.id.clone().into()], session)
        .await?;
    let (reverse_rows, chunks) = ReceiptAllocation::plan_reverse(&allocations, amount)?;
    let seqs = ReceiptAllocation::next_allocation_seq_range(&allocations, reverse_rows.len())?;

    revert_receipt_settlements(db, &chunks, actor_id, session).await?;
    persist_reverse_allocations(db, occurred_at, &receipt, &reverse_rows, &seqs, session).await?;

    let mut receipt = receipt;
    if should_mark_receipt_reversed(&allocations, receipt.amount, amount) {
        receipt.transition(CustomerReceiptStatus::Reversed)?;
    }
    db.customer_receipts().update(&mut receipt, session).await?;
    Ok(())
}

// 仅当全部回款金额均已核销且本次冲正将剩余可冲正核销余额清零时，原回款才进入终态 `Reversed`；
// 部分冲正或仍有未核销余额时保持 `Posted`，以便后续继续冲正或退回余款。
fn should_mark_receipt_reversed(
    allocations: &[ReceiptAllocation],
    receipt_amount: Amount,
    reversal_amount: Amount,
) -> bool {
    ReceiptAllocation::total_reversible(allocations) == reversal_amount
        && ReceiptAllocation::total_applied(allocations) == receipt_amount
}

/// 冲正状态和成功审计均写入后重新读取全部回款分配，返回稳定排序且去重的销售单 ID 供后续同步。
/// 返回排序去重后的销售单 ID。
/// 失败条件：分配、分录或账户读取失败，或缺任一分录、账户时返回对应错误。
///
/// 输入约定：
/// - `db`：财务领域数据库。
/// - `receipt_id`：原回款主键。
/// - `session`：调用方事务执行器。
pub async fn receipt_allocation_sales_order_ids(
    db: &Database,
    receipt_id: &CustomerReceiptId,
    session: &mut dyn Executor,
) -> Result<Vec<SalesOrderId>> {
    let allocations = db
        .receipt_allocations()
        .find_allocations_by_receipts(std::slice::from_ref(receipt_id), session)
        .await?;
    Ok(sales_order_ids_for_receipt_allocations(db, &allocations, session)
        .await?
        .into_iter()
        .map(SalesOrderId::new)
        .collect())
}

// 按每个回款冲减块回冲所属应收子账的已核销额，不能冲减超过已核销金额。
// 分录缺失或超额冲减时返回错误。
async fn revert_receipt_settlements(
    db: &Database,
    chunks: &[ReceiptReverseChunk],
    actor_id: &str,
    session: &mut dyn Executor,
) -> Result<()> {
    let facts =
        load_receivable_offset_facts(db, chunks.iter().map(|chunk| chunk.increase_entry_id.clone()), session)
            .await?;
    for chunk in chunks {
        let entry = facts
            .entries
            .get(chunk.increase_entry_id.as_ref())
            .ok_or_else(crate::error::messages::receivable::receivable_not_found)?;
        if !facts.accounts.contains_key(entry.receivable_account_id.as_ref()) {
            return Err(crate::error::messages::receivable::settle_customer_receipt_receivable_not_found());
        }
        let reverted = db
            .receivable_accounts()
            .revert_settlement(&entry.receivable_account_id, &chunk.amount, actor_id, session)
            .await?;
        if !reverted {
            return Err(crate::error::messages::shared::write_off_amount_exceeded());
        }
    }
    Ok(())
}

// 由核销分配批量读取分录与账户，收集去重销售单 ID。
// 返回排序去重后的销售单 ID。
// 失败条件：缺任一分录或账户时失败关闭。
// 调用边界：固定两次批量读取；进度刷新仍由 Service 逐单编排。
//
// 输入约定：
// - `allocations`：原回款核销分配
// - `session`：调用方事务执行器
async fn sales_order_ids_for_receipt_allocations(
    db: &Database,
    allocations: &[ReceiptAllocation],
    session: &mut dyn Executor,
) -> Result<Vec<String>> {
    let facts = load_receivable_offset_facts(
        db,
        allocations.iter().map(|allocation| allocation.receivable_entry_id.clone()),
        session,
    )
    .await?;
    let mut sales_order_ids = Vec::with_capacity(allocations.len());
    for allocation in allocations {
        let entry = facts
            .entries
            .get(allocation.receivable_entry_id.as_ref())
            .ok_or_else(crate::error::messages::receivable::receivable_not_found)?;
        let account = facts
            .accounts
            .get(entry.receivable_account_id.as_ref())
            .ok_or_else(crate::error::messages::receivable::settle_customer_receipt_receivable_not_found)?;
        sales_order_ids.push(account.sales_order_id.to_string());
    }

    sales_order_ids.sort();
    sales_order_ids.dedup();
    Ok(sales_order_ids)
}

// 写入反向核销分配。
// 仓储失败时返回错误。
async fn persist_reverse_allocations(
    db: &Database,
    occurred_at: Instant,
    receipt: &CustomerReceipt,
    reverse_rows: &[ReceiptReversePlanRow],
    seqs: &[u32],
    session: &mut dyn Executor,
) -> Result<()> {
    for (reverse, seq) in reverse_rows.iter().zip(seqs.iter()) {
        let allocation = ReceiptAllocation::new(
            ReceiptAllocationId::new(next_id()),
            ReceiptAllocationData {
                customer_receipt_id: receipt.base.id.clone().into(),
                receivable_entry_id: reverse.entry_id.clone(),
                allocation_seq: *seq,
                allocation_action: ReceivableAllocationAction::Reverse,
                allocated_amount: reverse.amount,
                allocated_at: occurred_at,
                reverses_allocation_id: Some(reverse.original_id.clone()),
            },
        )?;
        db.receipt_allocations().create(&allocation, session).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::ids::ReceiptAllocationId;

    use super::*;

    fn apply_row(id: &str, amount: &str) -> ReceiptAllocation {
        ReceiptAllocation::new(
            ReceiptAllocationId::new(id),
            ReceiptAllocationData {
                customer_receipt_id: CustomerReceiptId::new("rcpt-1"),
                receivable_entry_id: ReceivableEntryId::new("entry-1"),
                allocation_seq: 1,
                allocation_action: ReceivableAllocationAction::Apply,
                allocated_amount: Amount::from_str(amount).unwrap(),
                allocated_at: Instant::from_unix_secs(100),
                reverses_allocation_id: None,
            },
        )
        .unwrap()
    }

    fn reverse_row(id: &str, reverses: &str, amount: &str) -> ReceiptAllocation {
        ReceiptAllocation::new(
            ReceiptAllocationId::new(id),
            ReceiptAllocationData {
                customer_receipt_id: CustomerReceiptId::new("rcpt-1"),
                receivable_entry_id: ReceivableEntryId::new("entry-1"),
                allocation_seq: 2,
                allocation_action: ReceivableAllocationAction::Reverse,
                allocated_amount: Amount::from_str(amount).unwrap(),
                allocated_at: Instant::from_unix_secs(200),
                reverses_allocation_id: Some(ReceiptAllocationId::new(reverses)),
            },
        )
        .unwrap()
    }

    #[test]
    fn partial_reversal_keeps_receipt_posted_and_final_reversal_marks_reversed() {
        let receipt_amount = Amount::from_str("100.00").unwrap();
        let allocations = vec![apply_row("a-1", "100.00")];
        assert!(!should_mark_receipt_reversed(
            &allocations,
            receipt_amount,
            Amount::from_str("25.00").unwrap(),
        ));
        assert!(should_mark_receipt_reversed(
            &allocations,
            receipt_amount,
            Amount::from_str("100.00").unwrap(),
        ));

        let after_partial = vec![apply_row("a-1", "100.00"), reverse_row("r-1", "a-1", "25.00")];
        assert!(!should_mark_receipt_reversed(
            &after_partial,
            receipt_amount,
            Amount::from_str("50.00").unwrap(),
        ));
        assert!(should_mark_receipt_reversed(
            &after_partial,
            receipt_amount,
            Amount::from_str("75.00").unwrap(),
        ));

        let partial_allocated = vec![apply_row("a-1", "60.00")];
        assert!(!should_mark_receipt_reversed(
            &partial_allocated,
            receipt_amount,
            Amount::from_str("60.00").unwrap(),
        ));
    }
}
