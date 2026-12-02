use std::collections::HashSet;

use erp_core::ids::{
    CustomerAccountId, CustomerReceiptId, ReceivableAccountId, ReceivableEntryId, SalesOrderId,
    SalesReturnCaseId,
};
use erp_core::money::Amount;
use erp_finance::entity::receivable::CustomerReceipt;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_finance::service::receivable::customer_refund::{
    load_posted_refund_receipt, remaining_refund_amount_for_account,
};
use erp_finance::service::receivable::receipt_reversal::receipt_allocation_sales_order_ids;
use erp_returns::entity::returns::{
    CustomerRefund, CustomerRefundStatus, ReceiptReversalStatus, ResolutionMode, SalesReturnCaseStatus,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::service::ReturnsService;
use erp_sales::repository::SalesOrderExt;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::repository::WorkItemRepositoryExt;
use mongodb::Database;
use persistence_core::Executor;

use super::super::return_closure::guard_sales_order;
#[cfg(test)]
use crate::Error;
use crate::Result;

pub(super) struct ReturnRefundTarget {
    pub(super) sales_order_id: SalesOrderId,
    pub(super) account_id: ReceivableAccountId,
    // 未接入红字的历史退货，继续由原回款额度约束。
    over_settled: Option<Amount>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct InApprovalDeductions {
    /// 同销售单（所有兄弟售后单 + 核销到该应收子账的独立退款）中其他审批中退款合计。
    pub(super) order_in_approval: Amount,
    /// 同一原回款上针对该销售单/子账（含独立退款）的其他审批中退款合计。
    pub(super) receipt_in_approval_for_order: Amount,
    /// 同一原回款上全部其他审批中退款合计（含跨销售单）。
    pub(super) receipt_in_approval_all: Amount,
}

pub(super) async fn load_return_refund_target(
    db: &Database,
    case_id: &SalesReturnCaseId,
    customer_id: &CustomerAccountId,
    executor: &mut dyn Executor,
) -> Result<ReturnRefundTarget> {
    let case = db
        .sales_return_cases()
        .find_by_id(case_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::sales_return_handle_failed)?;
    if case.stable.status() == SalesReturnCaseStatus::Voided {
        return Err(crate::errors::messages::reverse_flow::sales_return_handle_void_failed_already_voided());
    }
    let order = db
        .sales_orders()
        .find_by_id(case.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::sales_return_sales_order_not_found)?;
    if &order.customer_id != customer_id {
        return Err(crate::errors::messages::reverse_flow::sales_return_refund_mismatch());
    }

    if case.resolution_mode != ResolutionMode::ReturnRefund
        || !matches!(
            case.stable.status(),
            SalesReturnCaseStatus::PendingProcurement
                | SalesReturnCaseStatus::PendingFinance
                | SalesReturnCaseStatus::Processing
        )
    {
        return Err(crate::errors::messages::reverse_flow::sales_return_return_disallowed());
    }
    let legacy = case.credit_posted_at.is_none();
    if legacy && case.approval_subject_version > 0 {
        let has_legacy_task = !db
            .work_items()
            .list_open_by_link(
                WorkItemType::SalesReturnCustomerRefund,
                "sales_return_case",
                case_id.as_ref(),
                executor,
            )
            .await?
            .is_empty();
        if !has_legacy_task {
            return Err(crate::errors::messages::reverse_flow::sales_return_customer_blocked());
        }
    }

    let accounts = db.receivable_accounts();
    let account = if legacy {
        accounts.list_by_sales_order(&case.sales_order_id, executor).await?.into_iter().next()
    } else {
        accounts.find_primary_by_sales_order(&case.sales_order_id, executor).await?
    }
    .ok_or_else(crate::errors::messages::reverse_flow::sales_return_receivable_not_found)?;
    Ok(ReturnRefundTarget {
        sales_order_id: case.sales_order_id,
        account_id: ReceivableAccountId::new(account.base.id),
        over_settled: (!legacy).then_some(account.over_settled_total),
    })
}

impl ReturnRefundTarget {
    pub(super) fn ensure_receipt_customer(
        &self,
        refund_customer_id: &CustomerAccountId,
        receipt_customer_id: Option<&CustomerAccountId>,
    ) -> Result<()> {
        match receipt_customer_id {
            Some(receipt_customer_id) if receipt_customer_id == refund_customer_id => Ok(()),
            None => Err(crate::errors::messages::reverse_flow::customer_refund_disallowed()),
            Some(_) => Err(crate::errors::messages::reverse_flow::refund_customer_required()),
        }
    }

    pub(super) fn ensure_over_settled_limit(&self, amount: Amount) -> Result<()> {
        if let Some(over_settled) = self.over_settled {
            ensure_refund_limit(amount, over_settled)?;
        }
        Ok(())
    }

    pub(super) async fn submitted_amount(
        &self,
        db: &Database,
        receipt: &CustomerReceipt,
        requested: Option<Amount>,
        exclude_refund_id: Option<&str>,
        executor: &mut dyn Executor,
    ) -> Result<Option<Amount>> {
        let Some(over_settled) = self.over_settled else {
            return Ok(requested);
        };
        let reversible = remaining_refund_amount_for_account(db, receipt, &self.account_id, executor).await?;
        let receipt_id = CustomerReceiptId::new(receipt.base.id.clone());
        let receipt_remaining =
            load_receipt_remaining_total(db, receipt, exclude_refund_id, executor).await?;
        let deductions =
            load_in_approval_deductions(db, self, &receipt_id, exclude_refund_id, executor).await?;
        let limit = effective_return_refund_limit(over_settled, reversible, receipt_remaining, &deductions);
        let amount = requested.unwrap_or(limit);
        ensure_refund_limit(amount, limit)?;
        Ok(Some(amount))
    }
}

pub(super) fn compute_in_approval_deductions(
    receipt_id: &CustomerReceiptId,
    order_case_ids: &HashSet<String>,
    order_receipt_ids: &HashSet<String>,
    exclude_refund_id: Option<&str>,
    pending_refunds: &[CustomerRefund],
) -> InApprovalDeductions {
    let mut order_in_approval = Amount::zero();
    let mut receipt_in_approval_for_order = Amount::zero();
    let mut receipt_in_approval_all = Amount::zero();
    for row in pending_refunds {
        if row.base.is_deleted()
            || row.status != CustomerRefundStatus::InApproval
            || Some(row.base.id.as_str()) == exclude_refund_id
        {
            continue;
        }
        let on_this_receipt = row.original_receipt_id.as_ref() == Some(receipt_id);
        let belongs_to_order = match row.sales_return_case_id.as_ref() {
            Some(case_id) => order_case_ids.contains(case_id.as_ref()),
            None => {
                row.original_receipt_id.as_ref().is_some_and(|rid| order_receipt_ids.contains(rid.as_ref()))
            },
        };
        if belongs_to_order {
            order_in_approval = order_in_approval.checked_add(row.amount);
        }
        if on_this_receipt {
            receipt_in_approval_all = receipt_in_approval_all.checked_add(row.amount);
            if belongs_to_order {
                receipt_in_approval_for_order = receipt_in_approval_for_order.checked_add(row.amount);
            }
        }
    }
    InApprovalDeductions { order_in_approval, receipt_in_approval_for_order, receipt_in_approval_all }
}

pub(super) fn effective_return_refund_limit(
    over_settled: Amount,
    reversible_on_account: Amount,
    receipt_remaining_total: Amount,
    deductions: &InApprovalDeductions,
) -> Amount {
    let available_over_settled = over_settled.checked_sub(deductions.order_in_approval.min(over_settled));
    let available_on_account = reversible_on_account
        .checked_sub(deductions.receipt_in_approval_for_order.min(reversible_on_account));
    let available_on_receipt =
        receipt_remaining_total.checked_sub(deductions.receipt_in_approval_all.min(receipt_remaining_total));
    available_over_settled.min(available_on_account).min(available_on_receipt)
}

async fn load_receipt_remaining_total(
    db: &Database,
    receipt: &CustomerReceipt,
    exclude_refund_id: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<Amount> {
    let receipt_id = CustomerReceiptId::new(receipt.base.id.clone());
    let refunded_before = db
        .customer_refunds()
        .posted_refund_total_by_receipt(&receipt_id, exclude_refund_id.unwrap_or(""), executor)
        .await?;
    let reversals = db
        .receipt_reversals()
        .find_reversals_by_receipts(std::slice::from_ref(&receipt_id), executor)
        .await?;
    let reversed_before = reversals
        .into_iter()
        .filter(|rev| rev.status == ReceiptReversalStatus::Posted)
        .fold(Amount::zero(), |acc, rev| acc.checked_add(rev.amount));
    let used = refunded_before.checked_add(reversed_before);
    Ok(receipt.amount.checked_sub(used.min(receipt.amount)))
}

async fn load_in_approval_deductions(
    db: &Database,
    target: &ReturnRefundTarget,
    receipt_id: &CustomerReceiptId,
    exclude_refund_id: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<InApprovalDeductions> {
    let order_cases =
        db.sales_return_cases().find_active_by_sales_order(&target.sales_order_id, executor).await?;
    let case_ids: Vec<SalesReturnCaseId> =
        order_cases.iter().map(|case| SalesReturnCaseId::new(case.base.id.clone())).collect();
    let order_case_ids: HashSet<String> = order_cases.into_iter().map(|case| case.base.id).collect();

    let entries = db.receivable_entries().find_entries_by_account(&target.account_id, executor).await?;
    let entry_ids: Vec<ReceivableEntryId> =
        entries.into_iter().map(|entry| ReceivableEntryId::new(entry.base.id)).collect();
    let allocations = db.receipt_allocations().find_allocations_by_entries(&entry_ids, executor).await?;
    let mut order_receipt_ids: HashSet<String> =
        allocations.into_iter().map(|alloc| alloc.customer_receipt_id.to_string()).collect();
    order_receipt_ids.insert(receipt_id.to_string());
    let receipt_ids: Vec<CustomerReceiptId> =
        order_receipt_ids.iter().cloned().map(CustomerReceiptId::new).collect();

    let pending =
        db.customer_refunds().pending_for_sales_order_or_receipts(&case_ids, &receipt_ids, executor).await?;
    Ok(compute_in_approval_deductions(
        receipt_id,
        &order_case_ids,
        &order_receipt_ids,
        exclude_refund_id,
        &pending,
    ))
}

async fn validate_standalone_receipt_limit(
    db: &Database,
    refund: &CustomerRefund,
    reserve: bool,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(receipt_id) = refund.original_receipt_id.as_ref() else {
        return Ok(());
    };
    let receipt = load_posted_refund_receipt(db, receipt_id, executor).await?;
    if reserve {
        let sales_order_ids = receipt_allocation_sales_order_ids(db, receipt_id, executor).await?;
        for sales_order_id in sales_order_ids {
            guard_sales_order(db, &sales_order_id, actor_id, executor).await?;
        }
    }
    let receipt_remaining =
        load_receipt_remaining_total(db, &receipt, Some(&refund.base.id), executor).await?;
    let pending = db
        .customer_refunds()
        .pending_for_sales_order_or_receipts(&[], std::slice::from_ref(receipt_id), executor)
        .await?;
    let in_approval_on_receipt = pending
        .iter()
        .filter(|row| {
            !row.base.is_deleted()
                && row.status == CustomerRefundStatus::InApproval
                && row.base.id != refund.base.id
                && row.original_receipt_id.as_ref() == Some(receipt_id)
        })
        .fold(Amount::zero(), |acc, row| acc.checked_add(row.amount));
    let available = receipt_remaining.checked_sub(in_approval_on_receipt.min(receipt_remaining));
    if refund.amount > available {
        return Err(crate::errors::messages::reverse_flow::customer_refund_exceeded());
    }
    Ok(())
}

pub(super) async fn validate_return_refund_submission(
    db: &Database,
    refund: &CustomerRefund,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(case_id) = refund.sales_return_case_id.as_ref() else {
        return Ok(());
    };
    let target = load_return_refund_target(db, case_id, &refund.customer_id, executor).await?;
    if target.over_settled.is_some() {
        let receipt_id = ReturnsService::customer_refund_receipt_id(refund)?;
        let receipt = load_posted_refund_receipt(db, &receipt_id, executor).await?;
        target.ensure_receipt_customer(&refund.customer_id, receipt.customer_id.as_ref())?;
        target.submitted_amount(db, &receipt, Some(refund.amount), Some(&refund.base.id), executor).await?;
    }
    Ok(())
}

/// 在提交或一次创建提交事务中校验并占用同销售单跨售后单与同回款在途退款额度，并用销售单乐观锁串行并发提交。
pub(super) async fn reserve_customer_refund_limits(
    db: &Database,
    refund: &CustomerRefund,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(case_id) = refund.sales_return_case_id.as_ref() else {
        return validate_standalone_receipt_limit(db, refund, true, actor_id, executor).await;
    };
    let target = load_return_refund_target(db, case_id, &refund.customer_id, executor).await?;
    guard_sales_order(db, &target.sales_order_id, actor_id, executor).await?;
    if target.over_settled.is_some() {
        let receipt_id = ReturnsService::customer_refund_receipt_id(refund)?;
        let receipt = load_posted_refund_receipt(db, &receipt_id, executor).await?;
        target.ensure_receipt_customer(&refund.customer_id, receipt.customer_id.as_ref())?;
        target.submitted_amount(db, &receipt, Some(refund.amount), Some(&refund.base.id), executor).await?;
    } else if refund.original_receipt_id.is_some() {
        validate_standalone_receipt_limit(db, refund, false, actor_id, executor).await?;
    }
    Ok(())
}

fn ensure_refund_limit(amount: Amount, limit: Amount) -> Result<()> {
    if amount > Amount::zero() && amount <= limit {
        return Ok(());
    }
    Err(crate::errors::messages::reverse_flow::return_refund_must_be_positive())
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::ids::CustomerRefundId;
    use erp_returns::entity::returns::CustomerRefundData;

    use super::*;

    fn sample_pending_refund(
        id: &str,
        case_id: Option<&str>,
        receipt_id: &str,
        amount: &str,
        status: CustomerRefundStatus,
    ) -> CustomerRefund {
        let mut refund = CustomerRefund::new(
            CustomerRefundId::new(id),
            CustomerRefundData {
                refund_no: format!("CR-{id}"),
                sales_return_case_id: case_id.map(SalesReturnCaseId::new),
                customer_id: CustomerAccountId::new("customer"),
                original_receipt_id: Some(CustomerReceiptId::new(receipt_id)),
                original_receivable_entry_id: None,
                reason_code: None,
                reason_text: "退货退款".into(),
                amount: amount.parse().unwrap(),
                handled_by: "operator".into(),
                reviewed_by: "reviewer".into(),
                occurred_at: Instant::from_unix_secs(100),
                evidence_attachment_id: None,
            },
            "operator",
        )
        .unwrap();
        refund.status = status;
        refund
    }

    #[test]
    fn receipt_without_customer_is_always_rejected_even_for_legacy_target() {
        let customer = CustomerAccountId::new("customer");
        let other_customer = CustomerAccountId::new("other-customer");
        let mut target = ReturnRefundTarget {
            sales_order_id: SalesOrderId::new("so-1"),
            account_id: ReceivableAccountId::new("receivable"),
            over_settled: None,
        };
        assert!(matches!(
            target.ensure_receipt_customer(&customer, None),
            Err(Error::BusinessLogicError(msg)) if msg == "原回款未关联经营客户，不能退款"
        ));
        assert!(target.ensure_receipt_customer(&customer, Some(&other_customer)).is_err());
        assert!(target.ensure_receipt_customer(&customer, Some(&customer)).is_ok());

        target.over_settled = Some(Amount::zero());
        assert!(matches!(
            target.ensure_receipt_customer(&customer, None),
            Err(Error::BusinessLogicError(msg)) if msg == "原回款未关联经营客户，不能退款"
        ));
        assert!(target.ensure_receipt_customer(&customer, Some(&customer)).is_ok());
    }

    #[test]
    fn linked_return_refund_cannot_exceed_the_current_overage() {
        let mut target = ReturnRefundTarget {
            sales_order_id: SalesOrderId::new("so-1"),
            account_id: ReceivableAccountId::new("receivable"),
            over_settled: Some("40.00".parse().unwrap()),
        };
        assert!(target.ensure_over_settled_limit("40.00".parse().unwrap()).is_ok());
        assert!(matches!(
            target.ensure_over_settled_limit("40.01".parse().unwrap()),
            Err(Error::BusinessLogicError(_))
        ));
        target.over_settled = Some(Amount::zero());
        assert!(matches!(
            target.ensure_over_settled_limit("0.01".parse().unwrap()),
            Err(Error::BusinessLogicError(_))
        ));
        target.over_settled = None;
        assert!(target.ensure_over_settled_limit("40.01".parse().unwrap()).is_ok());
    }

    #[test]
    fn cross_case_and_standalone_in_approval_refunds_reduce_available_limit() {
        let receipt_a = CustomerReceiptId::new("rcpt-a");
        let order_cases = HashSet::from(["case-1".to_string(), "case-2".to_string()]);
        let order_receipts = HashSet::from(["rcpt-a".to_string(), "rcpt-b".to_string()]);
        let pending = vec![
            // 同订单另一售后单在途 30（使用另一笔回款 rcpt-b）：扣减订单超收额度，不扣减 rcpt-a 余额。
            sample_pending_refund(
                "cr-sibling",
                Some("case-2"),
                "rcpt-b",
                "30.00",
                CustomerRefundStatus::InApproval,
            ),
            // 同一回款 rcpt-a 上的独立在途退款 20：既扣减订单超收额度，也扣减 rcpt-a 余额。
            sample_pending_refund("cr-standalone", None, "rcpt-a", "20.00", CustomerRefundStatus::InApproval),
            // 同一回款 rcpt-a 上指向其他销售单售后单的在途退款 15：扣减 rcpt-a 总余额，不扣减本订单超收额。
            sample_pending_refund(
                "cr-other-order",
                Some("case-other"),
                "rcpt-a",
                "15.00",
                CustomerRefundStatus::InApproval,
            ),
            // 非审批中记录及自身不计入占用。
            sample_pending_refund(
                "cr-self",
                Some("case-1"),
                "rcpt-a",
                "10.00",
                CustomerRefundStatus::InApproval,
            ),
            sample_pending_refund("cr-draft", Some("case-1"), "rcpt-a", "50.00", CustomerRefundStatus::Draft),
            sample_pending_refund(
                "cr-posted",
                Some("case-1"),
                "rcpt-a",
                "50.00",
                CustomerRefundStatus::Posted,
            ),
        ];

        let deductions = compute_in_approval_deductions(
            &receipt_a,
            &order_cases,
            &order_receipts,
            Some("cr-self"),
            &pending,
        );
        assert_eq!(deductions.order_in_approval, "50.00".parse().unwrap());
        assert_eq!(deductions.receipt_in_approval_for_order, "20.00".parse().unwrap());
        assert_eq!(deductions.receipt_in_approval_all, "35.00".parse().unwrap());

        // 超收 80 - 50 = 30；子账可退 70 - 20 = 50；回款总余 60 - 35 = 25 → 实际限额取最小值 25。
        let limit = effective_return_refund_limit(
            "80.00".parse().unwrap(),
            "70.00".parse().unwrap(),
            "60.00".parse().unwrap(),
            &deductions,
        );
        assert_eq!(limit, "25.00".parse().unwrap());
    }
}
