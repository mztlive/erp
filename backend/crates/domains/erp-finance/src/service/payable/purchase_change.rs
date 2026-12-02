//! 采购变更差额的唯一应付准备与事务内追加；消费冻结金额与稳定来源身份。

use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::{
    PayableAccountId, PayableEntryId, PurchaseOrderId, PurchaseOrderRevisionId, SupplierAccountId,
};
use erp_core::money::Amount;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::entity::payable::{
    PayableAccount, PayableEntry, PayableEntryData, PayableEntryType, PurchaseChangePayableDelta,
};
use crate::repository::PayableExt;
use crate::repository::prelude::*;
use crate::{Error, Result};

/// 差额必须来自变更冻结的基准版本及目标版本；不接收采购聚合。
#[derive(Debug, Clone)]
pub struct PurchaseChangePayableInput {
    /// 原采购单，是账户和差额分录的来源单据。
    pub purchase_order_id: PurchaseOrderId,
    /// 原采购供应商账户。
    pub supplier_id: SupplierAccountId,
    /// 本次目标采购版本。
    pub revision_id: PurchaseOrderRevisionId,
    pub settlement_party_id: String,
    pub settlement_party_name: String,
    /// 冻结基准版本含税金额。
    pub base_gross: Amount,
    /// 目标版本含税金额。
    pub new_gross: Amount,
}

/// 财务持有冻结差额及稳定分录身份；既有子账在写入事务中读取。
#[derive(Debug)]
pub struct PurchaseChangePayableWrite {
    input: PurchaseChangePayableInput,
    delta: PurchaseChangePayableDelta,
    entry_id: PayableEntryId,
    due_date: BusinessDate,
    posted_at: Instant,
}
impl PurchaseChangePayableWrite {
    /// 返回本次差额分录的稳定身份。
    /// 返回已准备的分录身份，不分配第二个身份。
    pub fn entry_id(&self) -> &str {
        self.entry_id.as_ref()
    }

    /// 在调用方事务中读取原子账，追加差额分录并 CAS 更新原子账。
    /// 成功时返回已更新的原应付子账身份，供组合层同步付款任务。
    /// 失败条件：缺少原子账、金额规则、唯一键、CAS 或仓储错误由外层事务回滚。
    ///
    /// 输入约定：
    /// - `db`：财务事实所在数据库
    /// - `executor`：采购变更生效事务的同一执行器
    pub async fn persist(&self, db: &Database, executor: &mut dyn Executor) -> Result<PayableAccountId> {
        let existing =
            db.payable_accounts().find_by_purchase_order(&self.input.purchase_order_id, executor).await?;
        let (mut account, entry) = self.build_posting(existing)?;
        db.payable_entries().create(&entry, executor).await?;
        db.payable_accounts().update(&mut account, executor).await?;
        Ok(account.base.id.into())
    }

    // 用本次事务已读取的原应付子账和冻结采购差额准备后续写入，保持子账金额与差额来源一致。
    fn build_posting(&self, existing: Option<PayableAccount>) -> Result<(PayableAccount, PayableEntry)> {
        let mut account = existing.ok_or_else(
            crate::error::messages::payable::purchase_order_payable_procurement_missing_disallowed,
        )?;
        account
            .apply_purchase_change(
                &self.input.purchase_order_id,
                &self.input.supplier_id,
                self.input.base_gross,
                self.input.new_gross,
            )
            .map_err(|error| Error::BusinessLogicError(error.to_string()))?;
        account.purchase_revision_id = Some(self.input.revision_id.to_string());
        account.settlement_party_id = Some(self.input.settlement_party_id.clone());
        account.settlement_party_name = Some(self.input.settlement_party_name.clone());

        let entry = PayableEntry::new(
            self.entry_id.clone(),
            PayableEntryData {
                payable_account_id: account.base.id.clone().into(),
                entry_type: PayableEntryType::ChangeDelta,
                direction: self.delta.direction,
                amount: self.delta.amount,
                due_date: self.due_date,
                source_fact_type: "purchase_change_order".to_string(),
                source_document_id: self.input.purchase_order_id.to_string(),
                source_revision_id: self.input.revision_id.to_string(),
                source_sequence: 1,
                posted_at: self.posted_at,
            },
        )?;
        Ok((account, entry))
    }
}

/// 准备冻结差额及分录身份；零差额不分配身份、不读取时钟。
/// 结果：零差额返回 `None`，非零返回在调用方事务内追加到原子账的写入计划。
/// 失败条件：版本金额非法时返回错误；原子账及核销约束在事务内读取后校验。
///
/// 输入约定：
/// - `input`：基准与目标采购版本的冻结金额及来源身份
pub fn prepare_purchase_change_payable(
    input: PurchaseChangePayableInput,
) -> Result<Option<PurchaseChangePayableWrite>> {
    build(input, || PayableEntryId::new(next_id()), BusinessDate::today, Instant::now)
}

/// 同步正式采购主体和版本，包括金额未变化的正式变更。
/// 成功时更新既有应付的来源身份并保留金额和占用。
/// 来源缺失或 CAS 写入失败时返回错误。
///
/// 输入约定：
/// - `db`：财务数据库。
/// - `order_id`：采购单身份。
/// - `revision_id`：最新正式采购版本。
/// - `party_id`：正式来源我方主体。
/// - `party_name`：正式主体名称快照。
/// - `executor`：采购变更生效的同一事务执行器。
pub async fn sync_purchase_subject(
    db: &Database,
    order_id: &PurchaseOrderId,
    revision_id: &PurchaseOrderRevisionId,
    party_id: &str,
    party_name: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut account = db
        .payable_accounts()
        .find_by_purchase_order(order_id, executor)
        .await?
        .ok_or_else(crate::error::messages::payable::purchase_order_payable_missing)?;
    account.purchase_revision_id = Some(revision_id.to_string());
    account.settlement_party_id = Some(party_id.to_owned());
    account.settlement_party_name = Some(party_name.to_owned());
    db.payable_accounts().update(&mut account, executor).await?;
    Ok(())
}

// 计算采购变更的应付写入计划时延迟取得新分录身份与时间；允许测试注入固定值验证零差额与非零差额路径。
fn build(
    input: PurchaseChangePayableInput,
    next_identity: impl FnOnce() -> PayableEntryId,
    today: impl FnOnce() -> BusinessDate,
    now: impl FnOnce() -> Instant,
) -> Result<Option<PurchaseChangePayableWrite>> {
    let Some(delta) = PurchaseChangePayableDelta::between(input.base_gross, input.new_gross)? else {
        return Ok(None);
    };
    Ok(Some(PurchaseChangePayableWrite {
        input,
        delta,
        entry_id: next_identity(),
        due_date: today(),
        posted_at: now(),
    }))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::str::FromStr;

    use super::*;
    use crate::entity::payable::{
        EntryDirection, PayableAccountData, PayableAccountStatus, PayableSourceType,
    };

    fn amount(value: &str) -> Amount {
        Amount::from_str(value).unwrap()
    }
    fn input(base: &str, new: &str) -> PurchaseChangePayableInput {
        PurchaseChangePayableInput {
            purchase_order_id: PurchaseOrderId::new("po-1"),
            supplier_id: SupplierAccountId::new("supplier-1"),
            revision_id: PurchaseOrderRevisionId::new("revision-2"),
            settlement_party_id: "company-1".into(),
            settlement_party_name: "我方公司".into(),
            base_gross: amount(base),
            new_gross: amount(new),
        }
    }
    fn account(settled: &str, invoiced: &str) -> PayableAccount {
        let mut account = PayableAccount::new(
            PayableAccountId::new("account-1"),
            PayableAccountData {
                source_document_id: "po-1".into(),
                supplier_id: SupplierAccountId::new("supplier-1"),
                source_type: PayableSourceType::PurchaseOrder,
                gross_total: amount("100"),
                settled_total: amount(settled),
                invoiceable_total: amount("100"),
                invoiced_total: amount(invoiced),
            },
            "creator-1",
        )
        .unwrap();
        account.base.version = 9;
        account.stable.current_revision_id = Some("payable-revision-1".into());
        account
    }
    fn prepared(base: &str, new: &str) -> PurchaseChangePayableWrite {
        build(
            input(base, new),
            || PayableEntryId::new("entry-1"),
            || BusinessDate::from_str("2026-09-07").unwrap(),
            || Instant::from_unix_secs(600),
        )
        .unwrap()
        .unwrap()
    }

    #[test]
    fn positive_and_negative_deltas_update_original_account_and_preserve_finance_facts() {
        for (new, direction, absolute) in
            [("112.34", EntryDirection::Increase, "12.34"), ("87.66", EntryDirection::Decrease, "12.34")]
        {
            let original = account("40", "30");
            let write = prepared("100", new);
            let (account, entry) = write.build_posting(Some(original.clone())).unwrap();
            assert_eq!(account.base, original.base);
            assert_eq!(account.stable.created_by, "creator-1");
            assert_eq!(account.stable.updated_by, "system");
            assert_eq!(account.stable.current_revision_id, original.stable.current_revision_id);
            assert_eq!(account.source_document_id, "po-1");
            assert_eq!(account.supplier_id, original.supplier_id);
            assert_eq!(account.source_type, PayableSourceType::PurchaseOrder);
            assert_eq!(account.gross_total, amount(new));
            assert_eq!(account.invoiceable_total, amount(new));
            assert_eq!(account.settled_total, amount("40"));
            assert_eq!(account.invoiced_total, amount("30"));
            assert_eq!(account.open_total.checked_add(account.settled_total), account.gross_total);
            assert_eq!(
                account.open_invoiceable_total.checked_add(account.invoiced_total),
                account.invoiceable_total
            );
            assert_eq!(account.stable.status, PayableAccountStatus::PartiallySettled);
            assert_eq!(write.entry_id(), "entry-1");
            assert_eq!(entry.payable_account_id.as_ref(), "account-1");
            assert_eq!(entry.direction, direction);
            assert_eq!(entry.amount, amount(absolute));
            assert_eq!(entry.entry_type, PayableEntryType::ChangeDelta);
            assert_eq!(entry.source_fact_type, "purchase_change_order");
            assert_eq!(entry.source_document_id, "po-1");
            assert_eq!(entry.source_revision_id, "revision-2");
            assert_eq!(entry.source_sequence, 1);
            assert_eq!(entry.due_date, BusinessDate::from_str("2026-09-07").unwrap());
            assert_eq!(entry.posted_at, Instant::from_unix_secs(600));
            let signed_delta = match entry.direction {
                EntryDirection::Increase => entry.amount,
                EntryDirection::Decrease => amount("0").checked_sub(entry.amount),
            };
            assert_eq!(original.gross_total.checked_add(signed_delta), account.gross_total);
        }
    }

    #[test]
    fn zero_delta_never_allocates_identity_or_reads_clock() {
        let result = build(
            input("100", "100"),
            || panic!("零差额不得分配 ID"),
            || panic!("零差额不得读日期"),
            || panic!("零差额不得取时"),
        )
        .unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn nonzero_delta_allocates_only_entry_identity_before_clock() {
        let calls = RefCell::new(Vec::new());
        let write = build(
            input("100", "99"),
            || {
                calls.borrow_mut().push("entry");
                PayableEntryId::new("entry-1")
            },
            || {
                calls.borrow_mut().push("date");
                BusinessDate::from_str("2026-09-07").unwrap()
            },
            || {
                calls.borrow_mut().push("now");
                Instant::from_unix_secs(600)
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(*calls.borrow(), vec!["entry", "date", "now"]);
        assert_eq!(write.delta.direction, EntryDirection::Decrease);
        assert_eq!(write.delta.amount, amount("1"));
    }

    #[test]
    fn missing_original_account_fails_closed_without_fabricating_delta_account() {
        for target in ["101", "99"] {
            let error = prepared("100", target).build_posting(None).unwrap_err();
            assert!(matches!(error, Error::BusinessLogicError(message)
                if message == "采购单缺少正式应付子账，不能生效采购变更"));
        }
    }

    #[test]
    fn reducing_below_settled_or_invoiced_facts_is_rejected() {
        for (settled, invoiced, target, message) in [
            ("60", "0", "59.99", "供应商退款"),
            ("0", "60", "59.99", "进项红票"),
            ("100", "0", "0", "供应商退款"),
        ] {
            let error = prepared("100", target).build_posting(Some(account(settled, invoiced))).unwrap_err();
            assert!(matches!(error, Error::BusinessLogicError(ref actual) if actual.contains(message)));
        }

        let (updated, _) = prepared("100", "60").build_posting(Some(account("60", "60"))).unwrap();
        assert_eq!(updated.open_total, amount("0"));
        assert_eq!(updated.open_invoiceable_total, amount("0"));
        assert_eq!(updated.stable.status, PayableAccountStatus::Settled);
    }

    #[test]
    fn wrong_source_or_supplier_rejects_original_account() {
        let original = account("0", "0");
        let candidates = [
            PayableAccount { source_document_id: "other-po".into(), ..original.clone() },
            PayableAccount { supplier_id: SupplierAccountId::new("other-supplier"), ..original.clone() },
            PayableAccount { source_type: PayableSourceType::SupplierSettlement, ..original.clone() },
        ];
        for candidate in candidates {
            let error = prepared("100", "101").build_posting(Some(candidate)).unwrap_err();
            assert!(matches!(error, Error::BusinessLogicError(ref message)
                if message == "采购变更应付来源或供应商不一致"));
        }
    }

    #[test]
    fn zero_target_keeps_original_identity_and_appends_full_decrease() {
        let (account, entry) = prepared("100", "0").build_posting(Some(account("0", "0"))).unwrap();
        assert_eq!(account.base.id, "account-1");
        assert_eq!(account.gross_total, amount("0"));
        assert_eq!(account.invoiceable_total, amount("0"));
        assert_eq!(account.open_total, amount("0"));
        assert_eq!(account.open_invoiceable_total, amount("0"));
        assert_eq!(account.stable.status, PayableAccountStatus::Settled);
        assert_eq!(entry.direction, EntryDirection::Decrease);
        assert_eq!(entry.amount, amount("100"));
    }

    #[test]
    fn same_plan_keeps_entry_identity_and_revision_payload_deterministic() {
        let write = prepared("100", "112.34");
        let original = account("0", "0");
        let first = write.build_posting(Some(original.clone())).unwrap();
        let second = write.build_posting(Some(original)).unwrap();
        assert_eq!(first.0, second.0);
        assert_eq!(first.1.base.id, second.1.base.id);
        assert_eq!(first.1.payable_account_id, second.1.payable_account_id);
        assert_eq!(first.1.source_fact_type, second.1.source_fact_type);
        assert_eq!(first.1.source_document_id, second.1.source_document_id);
        assert_eq!(first.1.source_revision_id, second.1.source_revision_id);
        assert_eq!(first.1.source_sequence, second.1.source_sequence);
        assert_eq!(first.1.entry_type, second.1.entry_type);
        assert_eq!(first.1.direction, second.1.direction);
        assert_eq!(first.1.amount, second.1.amount);
        assert_eq!(first.1.due_date, second.1.due_date);
        assert_eq!(first.1.posted_at, second.1.posted_at);
    }

    #[test]
    fn change_delta_applies_to_the_net_totals_after_a_return() {
        for (target, net, direction) in
            [("115", "95", EntryDirection::Increase), ("85", "65", EntryDirection::Decrease)]
        {
            let mut original = account("50", "60");
            original.apply_purchase_return_reduction(amount("20"), "buyer").unwrap();
            let (updated, entry) = prepared("100", target).build_posting(Some(original)).unwrap();
            assert_eq!(updated.gross_total, amount(net));
            assert_eq!(updated.invoiceable_total, amount(net));
            assert_eq!(entry.amount, amount("15"));
            assert_eq!(entry.direction, direction);
        }
    }

    #[test]
    fn increasing_an_oversettled_account_reduces_excess_and_decreasing_fails() {
        let mut original = account("100", "100");
        original.apply_purchase_return_reduction(amount("20"), "buyer").unwrap();
        assert!(prepared("100", "99").build_posting(Some(original.clone())).is_err());

        let (updated, _) = prepared("100", "115").build_posting(Some(original)).unwrap();
        assert_eq!(updated.gross_total, amount("95"));
        assert_eq!(updated.over_settled_total, amount("5"));
        assert_eq!(updated.over_invoiced_total, amount("5"));
        assert_eq!(updated.open_total, Amount::zero());
        assert_eq!(updated.stable.status(), PayableAccountStatus::OverSettled);

        let (updated, _) = prepared("115", "120").build_posting(Some(updated)).unwrap();
        assert_eq!(updated.gross_total, amount("100"));
        assert_eq!(updated.over_settled_total, Amount::zero());
        assert_eq!(updated.over_invoiced_total, Amount::zero());
        assert!(updated.is_settled());
    }

    #[test]
    fn negative_frozen_amounts_fail_before_identity_and_clock() {
        for (base, target) in [("-1", "1"), ("100", "-1")] {
            let error = build(
                input(base, target),
                || panic!("非法版本金额不得分配 ID"),
                || panic!("非法版本金额不得读日期"),
                || panic!("非法版本金额不得取时"),
            )
            .unwrap_err();
            assert!(matches!(error, Error::Logic(_)));
        }
    }
    #[test]
    fn return_27_of_47_refund_175_then_change_closes_payable_at_1000() {
        let mut original = PayableAccount::new(
            PayableAccountId::new("account-1"),
            PayableAccountData {
                source_document_id: "po-1".into(),
                supplier_id: SupplierAccountId::new("supplier-1"),
                source_type: PayableSourceType::PurchaseOrder,
                gross_total: amount("2350"),
                settled_total: amount("1175"),
                invoiceable_total: amount("2350"),
                invoiced_total: amount("0"),
            },
            "buyer",
        )
        .unwrap();
        let change = prepared("2350", "1000");
        assert!(change.build_posting(Some(original.clone())).is_err());

        // 原付款部分退款只回冲已核销金额；不改采购金额。
        original
            .sync_totals(
                original.settled_total.checked_sub(amount("175")),
                original.invoiced_total,
                "finance",
            )
            .unwrap();
        assert_eq!(original.gross_total, amount("2350"));

        let (settled, delta) = change.build_posting(Some(original)).unwrap();
        assert_eq!(delta.amount, amount("1350"));
        assert_eq!(settled.gross_total, amount("1000"));
        assert_eq!(settled.settled_total, amount("1000"));
        assert_eq!(settled.open_total, amount("0"));
        assert_eq!(settled.stable.status, PayableAccountStatus::Settled);
    }
}
