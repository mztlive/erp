//! 原付款退款只追加反向核销并回冲已结算金额。采购退货的应付差额由退货过账独立追加。

use erp_core::common::time::Instant;
use erp_core::ids::{
    PayableAccountId, PayableEntryId, PaymentAllocationId, PurchaseOrderId, SupplierPaymentId,
};
use erp_core::money::Amount;
use mongodb::Database;
use persistence_core::Executor;

use super::offset_batch::{OffsetFacts, load_payable_offset_facts};
use crate::Result;
use crate::entity::payable::{
    AllocationAction as PayableAllocationAction, PayableAccount, PayableEntry, PayableSourceType,
    PaymentAllocation, PaymentAllocationData, SupplierPayment, SupplierPaymentStatus,
};
use crate::repository::PayableExt;
use crate::repository::prelude::*;

/// 财务执行只消费退款稳定身份、金额和原发生时点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierRefundPostingFact {
    /// 退款身份，供调用方追溯退款记录。
    pub refund_id: String,
    /// 指定采购子账；历史退款为空时沿原付款分配执行。
    pub target_account_id: Option<String>,
    /// 本次退款金额。
    pub amount: Amount,
    /// 原退款发生时点。
    pub occurred_at: Instant,
}

/// 在原退款累计限额校验之前读取并确认财务付款已过账。
/// 返回状态为 `Posted` 的付款单。
/// 失败条件：付款不存在时返回 `NotFound`；状态不是已过账时返回 `BusinessLogicError`；仓储读取失败时返回对应错误。
///
/// 输入约定：
/// - `db`：财务领域数据库。
/// - `payment_id`：原付款单主键。
pub async fn load_posted_payment_for_refund(
    db: &Database,
    payment_id: &SupplierPaymentId,
    executor: &mut dyn Executor,
) -> Result<SupplierPayment> {
    let payment = db
        .supplier_payments()
        .find_by_id(payment_id, executor)
        .await?
        .ok_or_else(crate::error::messages::payable::payment_not_found)?;
    if payment.status != SupplierPaymentStatus::Posted {
        return Err(crate::error::messages::payable::load_posted_payment_for_refund_requires_eligible_state());
    }
    Ok(payment)
}

/// 检查退款原付款在指定采购应付子账上的剩余可反向核销金额。
pub async fn validate_return_refund_allocation(
    db: &Database,
    payment_id: &SupplierPaymentId,
    account_id: &str,
    amount: Amount,
    executor: &mut dyn Executor,
) -> Result<()> {
    load_posted_payment_for_refund(db, payment_id, executor).await?;
    let port = MongoRefundPosting { db };
    let allocations = port.allocations(payment_id, executor).await?;
    let scoped = target_allocations(&port, &allocations, Some(account_id), executor).await?;
    PaymentAllocation::plan_reverse(&scoped, amount)?;
    Ok(())
}

/// 写入反向核销分配并回冲已付进度，不修改应付总额。
/// 返回本次实际发生反向核销的来源采购单。
/// 失败条件：分录或账户缺失、跨供应商、超额冲减、实体构造失败或仓储失败时返回对应错误。
///
/// 输入约定：
/// - `db`：财务领域数据库。
/// - `refund`：退款稳定身份、金额与原发生时点。
/// - `payment`：已过账的原付款。
/// - `session`：调用方事务执行器。
pub async fn persist_refund_offsets_and_reversals(
    db: &Database,
    refund: &SupplierRefundPostingFact,
    payment: &crate::entity::payable::SupplierPayment,
    actor_id: &str,
    session: &mut dyn Executor,
) -> Result<Vec<PurchaseOrderId>> {
    persist_refund(&MongoRefundPosting { db }, refund, payment, actor_id, session).await
}

async fn persist_refund<P: RefundPostingPort>(
    port: &P,
    refund: &SupplierRefundPostingFact,
    payment: &SupplierPayment,
    actor_id: &str,
    session: &mut dyn Executor,
) -> Result<Vec<PurchaseOrderId>> {
    let allocations = port.allocations(&payment.base.id.clone().into(), session).await?;
    let scoped = target_allocations(port, &allocations, refund.target_account_id.as_deref(), session).await?;
    let (reverse_rows, chunks) = PaymentAllocation::plan_reverse(&scoped, refund.amount)?;
    let seqs = PaymentAllocation::next_allocation_seq_range(&allocations, reverse_rows.len())?;

    let purchase_ids = revert_settlements(port, payment, actor_id, &chunks, session).await?;

    for (reverse, seq) in reverse_rows.into_iter().zip(seqs) {
        let allocation = PaymentAllocation::new(
            PaymentAllocationId::new(port.next_id()),
            PaymentAllocationData {
                source: reverse.source.clone(),
                payable_entry_id: reverse.entry_id,
                allocation_seq: seq,
                allocation_action: PayableAllocationAction::Reverse,
                allocated_amount: reverse.amount,
                allocated_at: refund.occurred_at,
                reverses_allocation_id: Some(reverse.original_id),
            },
        )?;
        port.allocation(&allocation, session).await?;
    }
    Ok(purchase_ids)
}

async fn target_allocations<P: RefundPostingPort>(
    port: &P,
    allocations: &[PaymentAllocation],
    target: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<Vec<PaymentAllocation>> {
    let Some(target) = target else {
        return Ok(allocations.to_vec());
    };
    let ids = allocations.iter().map(|line| line.payable_entry_id.clone()).collect();
    let facts = port.facts(ids, executor).await?;
    Ok(allocations
        .iter()
        .filter(|line| {
            facts
                .entries
                .get(line.payable_entry_id.as_ref())
                .is_some_and(|entry| entry.payable_account_id.as_ref() == target)
        })
        .cloned()
        .collect())
}

// 按实际反向核销块回冲已付进度，校验原供应商和来源账户。
// 分录缺失、跨供应商或超额冲减时返回错误。
async fn revert_settlements<P: RefundPostingPort>(
    port: &P,
    payment: &crate::entity::payable::SupplierPayment,
    actor_id: &str,
    chunks: &[crate::entity::payable::PaymentReverseChunk],
    session: &mut dyn Executor,
) -> Result<Vec<PurchaseOrderId>> {
    let facts =
        port.facts(chunks.iter().map(|chunk| chunk.increase_entry_id.clone()).collect(), session).await?;
    let mut purchase_ids = Vec::new();
    for chunk in chunks {
        let entry = facts
            .entries
            .get(chunk.increase_entry_id.as_ref())
            .ok_or_else(crate::error::messages::payable::apply_payment_ledger_payable_not_found)?;
        let account = facts
            .accounts
            .get(entry.payable_account_id.as_ref())
            .ok_or_else(crate::error::messages::payable::payable_subledger_missing)?;
        if account.supplier_id != payment.supplier_id {
            return Err(crate::error::messages::payable::supplier_refund_blocked());
        }

        revert_supplier_refund_settlement(port, entry, chunk, actor_id, session).await?;
        if account.source_type == PayableSourceType::PurchaseOrder {
            purchase_ids.push(PurchaseOrderId::new(&account.source_document_id));
        }
    }
    purchase_ids.sort_unstable_by(|left, right| left.as_ref().cmp(right.as_ref()));
    purchase_ids.dedup();
    Ok(purchase_ids)
}

// 原子回冲应付子账已核销进度。
// 超额冲减或仓储失败时返回错误。
async fn revert_supplier_refund_settlement<P: RefundPostingPort>(
    port: &P,
    entry: &PayableEntry,
    chunk: &crate::entity::payable::PaymentReverseChunk,
    actor_id: &str,
    session: &mut dyn Executor,
) -> Result<()> {
    let reverted =
        port.revert_settlement(&entry.payable_account_id, &chunk.amount, actor_id, session).await?;
    if !reverted {
        return Err(crate::error::messages::shared::refund_write_off_exceeded());
    }
    Ok(())
}

/// 退款真实财务边界；业务构造和 plan_reverse 仍由同一生产函数执行。
#[async_trait::async_trait]
trait RefundPostingPort: Send + Sync {
    async fn allocations(
        &self,
        payment_id: &SupplierPaymentId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PaymentAllocation>>;
    async fn facts(
        &self,
        entry_ids: Vec<PayableEntryId>,
        executor: &mut dyn Executor,
    ) -> Result<OffsetFacts<PayableEntry, PayableAccount>>;
    async fn revert_settlement(
        &self,
        account_id: &PayableAccountId,
        amount: &Amount,
        actor_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<bool>;
    async fn allocation(&self, allocation: &PaymentAllocation, executor: &mut dyn Executor) -> Result<()>;
    fn next_id(&self) -> String;
}
struct MongoRefundPosting<'a> {
    db: &'a Database,
}
#[async_trait::async_trait]
impl RefundPostingPort for MongoRefundPosting<'_> {
    async fn allocations(
        &self,
        payment_id: &SupplierPaymentId,
        e: &mut dyn Executor,
    ) -> Result<Vec<PaymentAllocation>> {
        Ok(self
            .db
            .payment_allocations()
            .find_allocations_by_payments(std::slice::from_ref(payment_id), e)
            .await?)
    }
    async fn facts(
        &self,
        ids: Vec<PayableEntryId>,
        e: &mut dyn Executor,
    ) -> Result<OffsetFacts<PayableEntry, PayableAccount>> {
        load_payable_offset_facts(self.db, ids, e).await
    }
    async fn revert_settlement(
        &self,
        id: &PayableAccountId,
        amount: &Amount,
        actor: &str,
        e: &mut dyn Executor,
    ) -> Result<bool> {
        Ok(self.db.payable_accounts().revert_settlement(id, amount, actor, e).await?)
    }
    async fn allocation(&self, allocation: &PaymentAllocation, e: &mut dyn Executor) -> Result<()> {
        self.db.payment_allocations().create(allocation, e).await?;
        Ok(())
    }
    fn next_id(&self) -> String {
        id_generator::next_id()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::str::FromStr;
    use std::sync::Mutex;

    use erp_core::common::time::BusinessDate;
    use erp_core::ids::{FileAssetId, PartyBankAccountId, SupplierAccountId};

    use super::*;

    #[tokio::test]
    async fn refund_from_merged_payment_only_reverses_selected_purchase() {
        let mut e = ReadExecutor::default();
        let mut port = port(&mut e);
        port.split_accounts = true;
        let mut request = input();
        request.target_account_id = Some("account".into());
        request.amount = amount("40");
        persist_refund(&port, &request, &payment(), "actor", &mut e).await.unwrap();

        let rows = &port.recorded.lock().unwrap().allocations;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].payable_entry_id.as_ref(), "entry2");
        assert_eq!(rows[0].allocated_amount, amount("40"));
    }
    #[tokio::test]
    async fn target_refund_cannot_borrow_other_purchase_balance() {
        let mut e = ReadExecutor::default();
        let mut port = port(&mut e);
        port.split_accounts = true;
        let mut request = input();
        request.target_account_id = Some("account".into());
        request.amount = amount("41");

        assert!(persist_refund(&port, &request, &payment(), "actor", &mut e).await.is_err());
        assert!(port.recorded.lock().unwrap().allocations.is_empty());
    }

    use crate::entity::payable::{
        EntryDirection as PayableEntryDirection, PayableAccountData, PayableEntryData, PayableEntryOffset,
        PayableEntryType, PayableSourceType, PendingPaymentAllocation, SupplierPaymentData,
    };

    fn amount(value: &str) -> Amount {
        Amount::from_str(value).unwrap()
    }
    fn payment() -> SupplierPayment {
        let mut payment = SupplierPayment::new(
            SupplierPaymentId::new("pay"),
            SupplierPaymentData {
                payment_no: "PAY-1".into(),
                supplier_id: SupplierAccountId::new("supplier"),
                payee_bank_account_id: PartyBankAccountId::new("bank"),
                paid_at: Instant::from_unix_secs(1),
                amount: amount("100"),
                bank_reference: None,
                bank_receipt_asset_id: FileAssetId::new("file"),
            },
            "creator",
        )
        .unwrap();
        payment.payment_request_id = Some("request-1".into());
        payment.payer_party_id = Some("company-1".into());
        payment.payer_party_name = Some("我方公司".into());
        payment.request_allocations = vec![crate::entity::payable::PaymentRequestAllocation {
            payable_account_id: "account-1".into(),
            amount: amount("100"),
        }];
        payment
            .post_from_execution(
                &[PendingPaymentAllocation::new(PayableEntryId::new("entry"), amount("100")).unwrap()],
                "executor",
                Instant::from_unix_secs(2),
            )
            .unwrap();
        payment
    }
    fn allocation(id: &str, entry: &str, seq: u32, value: &str) -> PaymentAllocation {
        PaymentAllocation::new(
            PaymentAllocationId::new(id),
            PaymentAllocationData {
                source: SupplierPaymentId::new("pay").into(),
                payable_entry_id: PayableEntryId::new(entry),
                allocation_seq: seq,
                allocation_action: PayableAllocationAction::Apply,
                allocated_amount: amount(value),
                allocated_at: Instant::from_unix_secs(1),
                reverses_allocation_id: None,
            },
        )
        .unwrap()
    }
    fn facts(supplier: &str) -> OffsetFacts<PayableEntry, PayableAccount> {
        let account = PayableAccount::new(
            PayableAccountId::new("account"),
            PayableAccountData {
                source_document_id: "po".into(),
                supplier_id: SupplierAccountId::new(supplier),
                source_type: PayableSourceType::PurchaseOrder,
                gross_total: amount("100"),
                settled_total: amount("100"),
                invoiceable_total: amount("100"),
                invoiced_total: amount("0"),
            },
            "actor",
        )
        .unwrap();
        let entries = ["entry1", "entry2"]
            .into_iter()
            .map(|id| {
                let entry = PayableEntry::new(
                    PayableEntryId::new(id),
                    PayableEntryData {
                        payable_account_id: PayableAccountId::new("account"),
                        entry_type: PayableEntryType::Original,
                        direction: PayableEntryDirection::Increase,
                        amount: amount("100"),
                        due_date: BusinessDate::from_str("2026-09-01").unwrap(),
                        source_fact_type: "purchase_order".into(),
                        source_document_id: "po".into(),
                        source_revision_id: "rev".into(),
                        source_sequence: 1,
                        posted_at: Instant::from_unix_secs(1),
                    },
                )
                .unwrap();
                (id.to_string(), entry)
            })
            .collect();
        OffsetFacts { entries, accounts: HashMap::from([("account".into(), account)]) }
    }
    use persistence_core::ReadExecutor;

    use crate::Error;
    #[derive(Default)]
    struct Recorded {
        calls: Vec<&'static str>,
        io: usize,
        ids: usize,
        offsets: Vec<PayableEntryOffset>,
        entries: Vec<PayableEntry>,
        allocations: Vec<PaymentAllocation>,
    }
    struct RecordingPort {
        identity: usize,
        fail: Option<usize>,
        supplier: &'static str,
        revert: bool,
        split_accounts: bool,
        recorded: Mutex<Recorded>,
    }
    impl RecordingPort {
        fn io(&self, name: &'static str, e: &mut dyn Executor) -> Result<()> {
            assert_eq!(e as *mut dyn Executor as *mut () as usize, self.identity);
            let mut state = self.recorded.lock().unwrap();
            let index = state.io;
            state.io += 1;
            state.calls.push(name);
            if self.fail == Some(index) {
                return Err(Error::ConflictError(format!("failure {index}")));
            }
            Ok(())
        }
    }
    #[async_trait::async_trait]
    impl RefundPostingPort for RecordingPort {
        async fn allocations(
            &self,
            _: &SupplierPaymentId,
            e: &mut dyn Executor,
        ) -> Result<Vec<PaymentAllocation>> {
            self.io("allocations", e)?;
            Ok(vec![allocation("apply1", "entry1", 1, "60"), allocation("apply2", "entry2", 2, "40")])
        }
        async fn facts(
            &self,
            _: Vec<PayableEntryId>,
            e: &mut dyn Executor,
        ) -> Result<OffsetFacts<PayableEntry, PayableAccount>> {
            self.io("facts", e)?;
            let mut value = facts(self.supplier);
            if self.split_accounts {
                value.entries.get_mut("entry1").unwrap().payable_account_id = PayableAccountId::new("other");
                let mut account = value.accounts["account"].clone();
                account.base.id = "other".into();
                value.accounts.insert("other".into(), account);
            }
            Ok(value)
        }
        async fn revert_settlement(
            &self,
            _: &PayableAccountId,
            _: &Amount,
            _: &str,
            e: &mut dyn Executor,
        ) -> Result<bool> {
            self.io("settlement", e)?;
            Ok(self.revert)
        }
        async fn allocation(&self, allocation: &PaymentAllocation, e: &mut dyn Executor) -> Result<()> {
            self.io("reverse", e)?;
            self.recorded.lock().unwrap().allocations.push(allocation.clone());
            Ok(())
        }
        fn next_id(&self) -> String {
            let mut state = self.recorded.lock().unwrap();
            state.calls.push("id");
            state.ids += 1;
            format!("id{}", state.ids)
        }
    }
    fn input() -> SupplierRefundPostingFact {
        SupplierRefundPostingFact {
            target_account_id: None,
            refund_id: "refund".into(),
            amount: amount("80"),
            occurred_at: Instant::from_unix_secs(10),
        }
    }
    fn port(executor: &mut ReadExecutor) -> RecordingPort {
        RecordingPort {
            identity: (executor as *mut ReadExecutor) as usize,
            fail: None,
            supplier: "supplier",
            revert: true,
            split_accounts: false,
            recorded: Mutex::new(Recorded::default()),
        }
    }

    #[tokio::test]
    async fn refund_reverses_settlement_without_reducing_purchase_liability_twice() {
        let mut e = ReadExecutor::default();
        let port = port(&mut e);
        let payment = payment();
        persist_refund(&port, &input(), &payment, "actor", &mut e).await.unwrap();

        let state = port.recorded.lock().unwrap();
        assert_eq!(
            state.calls,
            ["allocations", "facts", "settlement", "settlement", "id", "reverse", "id", "reverse"]
        );
        assert!(state.entries.is_empty());
        assert!(state.offsets.is_empty());
        let total = state.allocations.iter().fold(amount("0"), |a, row| a.checked_add(row.allocated_amount));
        assert_eq!(total, amount("80"));
        let offset_total = state.offsets.iter().fold(amount("0"), |a, row| a.checked_add(row.offset_amount));
        assert_eq!(offset_total, amount("0"));
        assert_eq!(state.allocations.iter().map(|row| row.allocation_seq).collect::<Vec<_>>(), [3, 4]);
        assert!(
            state.allocations.iter().all(|row| row.allocation_action == PayableAllocationAction::Reverse
                && row.reverses_allocation_id.is_some())
        );
        assert_eq!(payment.status, SupplierPaymentStatus::Posted);
    }

    #[tokio::test]
    async fn supplier_refund_finance_stops_at_each_io_failure() {
        for fail in 0..6 {
            let mut e = ReadExecutor::default();
            let mut port = port(&mut e);
            port.fail = Some(fail);
            let error = persist_refund(&port, &input(), &payment(), "actor", &mut e).await.unwrap_err();
            assert!(matches!(error,Error::ConflictError(message) if message==format!("failure {fail}")));
            assert_eq!(port.recorded.lock().unwrap().io, fail + 1);
        }
    }

    #[tokio::test]
    async fn supplier_and_conditional_settlement_guards_precede_ids_and_offsets() {
        for foreign in [true, false] {
            let mut e = ReadExecutor::default();
            let mut port = port(&mut e);
            port.supplier = if foreign { "other" } else { "supplier" };
            port.revert = false;
            let error = persist_refund(&port, &input(), &payment(), "actor", &mut e).await.unwrap_err();
            assert!(
                matches!(error,Error::BusinessLogicError(message) if message==if foreign{"禁止跨供应商退款"}else{"退款冲减超过已核销金额"})
            );
            let state = port.recorded.lock().unwrap();
            assert_eq!(state.ids, 0);
            assert!(state.offsets.is_empty());
            assert!(state.entries.is_empty());
            assert!(state.allocations.is_empty());
        }
    }
}
