//! 客户退款的财务核销回冲与已收进度扣减；不改变原回款状态，不额外生成重复的应收减少分录。
use std::collections::HashSet;

use async_trait::async_trait;
use erp_core::common::time::Instant;
use erp_core::ids::{
    CustomerReceiptId, ReceiptAllocationId, ReceivableAccountId, ReceivableEntryId, SalesOrderId,
};
use erp_core::money::Amount;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use super::receipt_reversal::load_receivable_offset_facts;
use crate::Result;
use crate::entity::receivable::{
    AllocationAction as ReceivableAllocationAction, CustomerReceipt, CustomerReceiptStatus,
    ReceiptAllocation, ReceiptAllocationData, ReceiptReverseChunk, ReceivableAccount, ReceivableEntry,
};
use crate::repository::ReceivableExt;
use crate::repository::prelude::*;
use crate::service::offset_index::OffsetFacts;
/// 客户退款实际消费的财务仓储边界；生产算法保持全部事实构造时点。
#[async_trait]
trait RefundStore: Send {
    async fn allocations(
        &mut self,
        receipt: &CustomerReceipt,
        ex: &mut dyn Executor,
    ) -> Result<Vec<ReceiptAllocation>>;
    async fn offset_facts(
        &mut self,
        entry_ids: &[ReceivableEntryId],
        ex: &mut dyn Executor,
    ) -> Result<OffsetFacts<ReceivableEntry, ReceivableAccount>>;
    async fn revert_settlement(
        &mut self,
        entry: &ReceivableEntry,
        chunk: &ReceiptReverseChunk,
        actor_id: &str,
        ex: &mut dyn Executor,
    ) -> Result<bool>;
    async fn reverse_allocation(
        &mut self,
        allocation: &ReceiptAllocation,
        ex: &mut dyn Executor,
    ) -> Result<()>;
}
struct MongoRefundStore<'a>(&'a Database);
#[async_trait]
impl RefundStore for MongoRefundStore<'_> {
    async fn allocations(
        &mut self,
        receipt: &CustomerReceipt,
        ex: &mut dyn Executor,
    ) -> Result<Vec<ReceiptAllocation>> {
        Ok(self
            .0
            .receipt_allocations()
            .find_allocations_by_receipts(&[receipt.base.id.clone().into()], ex)
            .await?)
    }
    async fn offset_facts(
        &mut self,
        entry_ids: &[ReceivableEntryId],
        ex: &mut dyn Executor,
    ) -> Result<OffsetFacts<ReceivableEntry, ReceivableAccount>> {
        load_receivable_offset_facts(self.0, entry_ids.iter().cloned(), ex).await
    }
    async fn revert_settlement(
        &mut self,
        entry: &ReceivableEntry,
        chunk: &ReceiptReverseChunk,
        actor_id: &str,
        ex: &mut dyn Executor,
    ) -> Result<bool> {
        Ok(self
            .0
            .receivable_accounts()
            .revert_settlement(&entry.receivable_account_id, &chunk.amount, actor_id, ex)
            .await?)
    }
    async fn reverse_allocation(
        &mut self,
        allocation: &ReceiptAllocation,
        ex: &mut dyn Executor,
    ) -> Result<()> {
        self.0.receipt_allocations().create(allocation, ex).await?;
        Ok(())
    }
}
/// 财务执行客户退款所需的最小资金事实，不持有退款聚合。
pub struct CustomerRefundPosting {
    /// 退款事实身份，原来源单据/版本共用此值。
    pub refund_id: String,
    /// 指定目标应收子账（关联销售退货/销售单时必填，防止多订单合并回款误冲其他销售单）；为空时沿原回款分配 FIFO 执行。
    pub target_account_id: Option<String>,
    /// 本次退款总额。
    pub amount: Amount,
    /// 原退款发生时间。
    pub occurred_at: Instant,
}
/// 在调用方指定执行器中读取退款来源；预读不增加Posted守卫。
/// 返回已存在的客户回款，不检查是否已过账。
/// 失败条件：回款不存在时返回 `NotFound`；仓储读取失败时返回对应错误。
///
/// 输入约定：
/// - `db`：财务领域数据库。
/// - `id`：原客户回款主键。
pub async fn load_customer_refund_source(
    db: &Database,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<CustomerReceipt> {
    db.customer_receipts()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::error::messages::receivable::customer_not_found)
}
/// 最终退款在原存在性、Posted顺序读取来源；不复用冲正的不同错误文案。
/// 返回状态为 `Posted` 的客户回款。
/// 失败条件：回款不存在时返回 `NotFound`；状态不是已过账时返回 `BusinessLogicError`；仓储读取失败时返回对应错误。
///
/// 输入约定：
/// - `db`：财务领域数据库。
/// - `id`：原回款主键。
pub async fn load_posted_refund_receipt(
    db: &Database,
    id: &CustomerReceiptId,
    executor: &mut dyn Executor,
) -> Result<CustomerReceipt> {
    let receipt = db
        .customer_receipts()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::error::messages::receivable::load_posted_refund_receipt_not_found)?;
    if receipt.status != CustomerReceiptStatus::Posted {
        return Err(crate::error::messages::receivable::load_posted_refund_receipt_requires_eligible_state());
    }
    Ok(receipt)
}

/// 读取指定回款在目标应收子账上的有效核销余额，用于核定退货退款。
pub async fn remaining_refund_amount_for_account(
    db: &Database,
    receipt: &CustomerReceipt,
    account_id: &ReceivableAccountId,
    executor: &mut dyn Executor,
) -> Result<Amount> {
    let mut store = MongoRefundStore(db);
    let allocations = store.allocations(receipt, executor).await?;
    let facts = refund_offset_facts(&mut store, &allocations, executor).await?;
    let allowed_entries = scoped_refund_entries(&facts, account_id.as_ref());
    Ok(ReceiptAllocation::reversible_total(&allocations, &allowed_entries))
}
/// 写入反向核销分配、冲减进度与减少分录。
/// 返回实际回冲的销售单 ID，按 ID 升序去重。
/// 失败条件：分录或账户缺失、跨主体、超额冲减、实体构造失败或仓储失败时返回对应错误。
///
/// 输入约定：
/// - `db`：财务领域数据库。
/// - `refund`：客户退款过账事实。
/// - `receipt`：已过账的原回款；本函数不改其状态。
/// - `session`：调用方事务执行器。
pub async fn persist_refund_offsets_and_reversals(
    db: &Database,
    refund: &CustomerRefundPosting,
    receipt: &crate::entity::receivable::CustomerReceipt,
    actor_id: &str,
    session: &mut dyn Executor,
) -> Result<Vec<SalesOrderId>> {
    post_with_store(&mut MongoRefundStore(db), refund, receipt, actor_id, session).await
}
// 过账客户退款时依次编排目标订单分配筛选、已收进度回冲与反向核销分配；生产仓储与测试替身共用该次序。
async fn post_with_store(
    store: &mut impl RefundStore,
    refund: &CustomerRefundPosting,
    receipt: &CustomerReceipt,
    actor_id: &str,
    session: &mut dyn Executor,
) -> Result<Vec<SalesOrderId>> {
    let allocations = store.allocations(receipt, session).await?;
    let (reverse_rows, chunks, preloaded_facts) =
        if let Some(target_account_id) = refund.target_account_id.as_deref() {
            let facts = refund_offset_facts(store, &allocations, session).await?;
            let allowed_entries = scoped_refund_entries(&facts, target_account_id);
            let (rows, chunks) =
                ReceiptAllocation::plan_reverse_scoped(&allocations, refund.amount, Some(&allowed_entries))?;
            (rows, chunks, Some(facts))
        } else {
            let (rows, chunks) = ReceiptAllocation::plan_reverse(&allocations, refund.amount)?;
            (rows, chunks, None)
        };
    let seqs = ReceiptAllocation::next_allocation_seq_range(&allocations, reverse_rows.len())?;

    let sales_order_ids =
        revert_settlements(store, receipt, actor_id, &chunks, preloaded_facts, session).await?;

    for (reverse, seq) in reverse_rows.into_iter().zip(seqs) {
        let allocation = ReceiptAllocation::new(
            ReceiptAllocationId::new(next_id()),
            ReceiptAllocationData {
                customer_receipt_id: receipt.base.id.clone().into(),
                receivable_entry_id: reverse.entry_id,
                allocation_seq: seq,
                allocation_action: ReceivableAllocationAction::Reverse,
                allocated_amount: reverse.amount,
                allocated_at: refund.occurred_at,
                reverses_allocation_id: Some(reverse.original_id),
            },
        )?;
        store.reverse_allocation(&allocation, session).await?;
    }
    Ok(sales_order_ids)
}

async fn refund_offset_facts(
    store: &mut impl RefundStore,
    allocations: &[ReceiptAllocation],
    executor: &mut dyn Executor,
) -> Result<OffsetFacts<ReceivableEntry, ReceivableAccount>> {
    let entry_ids = allocations.iter().map(|line| line.receivable_entry_id.clone()).collect::<Vec<_>>();
    store.offset_facts(&entry_ids, executor).await
}

fn scoped_refund_entries(
    facts: &OffsetFacts<ReceivableEntry, ReceivableAccount>,
    target_account_id: &str,
) -> HashSet<String> {
    facts
        .entries
        .values()
        .filter(|entry| entry.receivable_account_id.as_ref() == target_account_id)
        .map(|entry| entry.base.id.clone())
        .collect()
}
// 按冲减块校验往来主体并回冲已核销进度，应收总额由独立的退货红字或销售变更分录维护。
// 分录缺失、跨主体或超额冲减时返回错误。
async fn revert_settlements(
    store: &mut impl RefundStore,
    receipt: &crate::entity::receivable::CustomerReceipt,
    actor_id: &str,
    chunks: &[crate::entity::receivable::ReceiptReverseChunk],
    preloaded_facts: Option<OffsetFacts<ReceivableEntry, ReceivableAccount>>,
    session: &mut dyn Executor,
) -> Result<Vec<SalesOrderId>> {
    let facts = match preloaded_facts {
        Some(facts) => facts,
        None => {
            let entry_ids: Vec<ReceivableEntryId> =
                chunks.iter().map(|chunk| chunk.increase_entry_id.clone()).collect();
            store.offset_facts(&entry_ids, session).await?
        },
    };
    let mut sales_order_ids = Vec::new();
    for chunk in chunks {
        let entry = facts
            .entries
            .get(chunk.increase_entry_id.as_ref())
            .ok_or_else(crate::error::messages::receivable::receivable_not_found)?;
        let account = facts
            .accounts
            .get(entry.receivable_account_id.as_ref())
            .ok_or_else(crate::error::messages::receivable::settle_customer_receipt_receivable_not_found)?;
        if account.counterparty_party_id != receipt.counterparty_party_id {
            return Err(crate::error::messages::receivable::refund_blocked());
        }

        revert_customer_refund_settlement(store, entry, chunk, actor_id, session).await?;
        sales_order_ids.push(account.sales_order_id.clone());
    }
    sales_order_ids.sort_unstable_by(|left, right| left.as_ref().cmp(right.as_ref()));
    sales_order_ids.dedup();
    Ok(sales_order_ids)
}
// 原子回冲应收子账已核销进度。
// 超额冲减或仓储失败时返回错误。
async fn revert_customer_refund_settlement(
    store: &mut impl RefundStore,
    entry: &ReceivableEntry,
    chunk: &crate::entity::receivable::ReceiptReverseChunk,
    actor_id: &str,
    session: &mut dyn Executor,
) -> Result<()> {
    let reverted = store.revert_settlement(entry, chunk, actor_id, session).await?;
    if !reverted {
        return Err(crate::error::messages::shared::refund_write_off_exceeded());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
