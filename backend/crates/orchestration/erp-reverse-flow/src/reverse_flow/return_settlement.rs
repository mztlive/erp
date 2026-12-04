//! 采购退货退款及留抵的来源、超付余额与结算凭据。
use entity_core::BaseModel;
use erp_core::ids::{PurchaseOrderId, PurchaseReturnOrderId, SupplierPaymentId};
use erp_core::money::Amount;
use erp_finance::entity::payable::supplier_credit::SupplierCredit;
use erp_finance::entity::payable::{PayableAccount, SupplierPayment};
use erp_finance::repository::PayableExt;
use erp_finance::repository::prelude::*;
use erp_finance::repository::supplier_credit::supplier_credits;
use erp_finance::service::payable::supplier_refund::{
    load_posted_payment_for_refund, validate_return_refund_allocation,
};
use erp_procure_to_pay::coverage::DatabaseCoverageSource;
use erp_procurement::entity::purchase_order::{PurchaseOrder, ReturnSettlementDecision};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::purchase_source_update::find_open_for_purchase;
use erp_read_purchase::purchase_center::direct_return::direct_return_plan;
use erp_returns::entity::returns::{
    PaymentReversal, PaymentReversalStatus, PurchaseReturnOrder, PurchaseReturnStatus, SupplierRefund,
    SupplierRefundStatus, SupplierSettlementMethod,
};
use erp_returns::repository::direct_return::purchase_settlements;
use erp_returns::repository::prelude::*;
use erp_returns::repository::{
    PaymentReversalRepositoryExt, PurchaseReturnOrderRepositoryExt, ReturnsExt, SupplierRefundRepositoryExt,
};
use erp_returns::service::supplier_refund::original_payment_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

struct ReturnSettlement {
    account: PayableAccount,
    purchase_id: PurchaseOrderId,
    return_ids: Vec<PurchaseReturnOrderId>,
    purchase_return_order_id: Option<PurchaseReturnOrderId>,
    supplier_confirmation: String,
}

// 汇总同一原付款下处于审批中的其他供应商退款金额：
// 返回 `(占用当前采购子账的在途额, 同一原付款全部在途额)`。
fn payment_in_approval_totals(
    payment_id: &SupplierPaymentId,
    purchase_id: Option<&PurchaseOrderId>,
    return_ids: &[PurchaseReturnOrderId],
    exclude_refund_id: &str,
    refunds: &[SupplierRefund],
) -> (Amount, Amount) {
    let mut for_purchase = Amount::zero();
    let mut all_on_payment = Amount::zero();
    for row in refunds {
        if row.base.id == exclude_refund_id
            || row.base.is_deleted()
            || row.status != SupplierRefundStatus::InApproval
            || row.original_payment_id.as_ref() != Some(payment_id)
        {
            continue;
        }
        all_on_payment = all_on_payment.checked_add(row.amount);
        let touches_purchase = match purchase_id {
            Some(po_id) => {
                row.source_purchase_order_id.as_deref() == Some(po_id.as_ref())
                    || row.purchase_return_order_id.as_ref().is_some_and(|id| return_ids.contains(id))
                    || (row.source_purchase_order_id.is_none() && row.purchase_return_order_id.is_none())
            },
            None => true,
        };
        if touches_purchase {
            for_purchase = for_purchase.checked_add(row.amount);
        }
    }
    (for_purchase, all_on_payment)
}

fn payment_remaining_capacity(
    payment_amount: Amount,
    posted_refunds: Amount,
    reversals: &[PaymentReversal],
    in_approval_all: Amount,
) -> Amount {
    let posted_reversals = reversals
        .iter()
        .filter(|rev| !rev.base.is_deleted() && rev.status == PaymentReversalStatus::Posted)
        .fold(Amount::zero(), |acc, rev| acc.checked_add(rev.amount));
    let total_used = posted_refunds.checked_add(posted_reversals).checked_add(in_approval_all);
    payment_amount.checked_sub(total_used.min(payment_amount))
}

async fn ensure_payment_in_approval_capacity(
    db: &Database,
    refund: &SupplierRefund,
    settlement: Option<&ReturnSettlement>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Ok(payment_id) = original_payment_id(refund) else {
        return Ok(());
    };
    let payment = load_posted_payment_for_refund(db, &payment_id, executor).await?;
    let on_payment = db
        .supplier_refunds()
        .find_refunds_by_originals(std::slice::from_ref(&payment_id), &[], executor)
        .await?;
    let (in_approval_for_purchase, in_approval_all) = payment_in_approval_totals(
        &payment_id,
        settlement.map(|s| &s.purchase_id),
        settlement.map(|s| s.return_ids.as_slice()).unwrap_or(&[]),
        &refund.base.id,
        &on_payment,
    );
    let posted_on_payment =
        db.supplier_refunds().posted_refund_total_by_payment(&payment_id, &refund.base.id, executor).await?;
    let reversals = db
        .payment_reversals()
        .find_reversals_by_payments(std::slice::from_ref(&payment_id), executor)
        .await?;
    let available_on_payment =
        payment_remaining_capacity(payment.amount, posted_on_payment, &reversals, in_approval_all);
    if refund.amount > available_on_payment {
        return Err(crate::errors::messages::reverse_flow::refund_approval_exceeded());
    }
    if let Some(settlement) = settlement {
        let required_on_account = in_approval_for_purchase.checked_add(refund.amount);
        validate_return_refund_allocation(
            db,
            &payment_id,
            &settlement.account.base.id,
            required_on_account,
            executor,
        )
        .await
        .map_err(|_| crate::errors::messages::reverse_flow::payment_purchase_order_conflict())?;
    }
    Ok(())
}

// 提交时核验余额并冻结供应商凭据，同时占用同采购超付额度与同原付款在途额度，随审批状态写入生效。
pub(super) async fn reserve_settlement(
    db: &Database,
    refund: &mut SupplierRefund,
    executor: &mut dyn Executor,
) -> Result<()> {
    let settlement = check_settlement(db, refund, executor).await?;
    ensure_payment_in_approval_capacity(db, refund, settlement.as_ref(), executor).await?;
    if let Some(settlement) = settlement {
        if let Some(return_id) = settlement.purchase_return_order_id {
            refund.purchase_return_order_id = Some(return_id);
        }
        refund.source_purchase_order_id = Some(settlement.account.source_document_id);
        refund.settlement_confirmation = Some(settlement.supplier_confirmation);
    }
    Ok(())
}

// 最终过账在原事务重验同采购超付额度，并核对冻结的退货确认依据。
pub(super) async fn validate_settlement(
    db: &Database,
    refund: &SupplierRefund,
    executor: &mut dyn Executor,
) -> Result<Option<PayableAccount>> {
    let Some(settlement) = check_settlement(db, refund, executor).await? else {
        return Ok(None);
    };
    if let Some(return_id) = settlement.purchase_return_order_id
        && (refund.purchase_return_order_id.as_ref() != Some(&return_id)
            || refund.settlement_confirmation.as_deref() != Some(settlement.supplier_confirmation.as_str()))
    {
        return Err(crate::errors::messages::reverse_flow::purchase_return_approval_mismatch());
    }
    Ok(Some(settlement.account))
}

async fn check_settlement(
    db: &Database,
    refund: &SupplierRefund,
    executor: &mut dyn Executor,
) -> Result<Option<ReturnSettlement>> {
    let purchase_id = match refund.purchase_return_order_id.as_ref() {
        Some(id) => {
            let source = db
                .purchase_return_orders()
                .find_by_id(id.as_ref(), executor)
                .await?
                .ok_or_else(crate::errors::messages::reverse_flow::persist_purchase_return_order_purchase_return_not_found)?;
            if refund
                .source_purchase_order_id
                .as_deref()
                .is_some_and(|id| id != source.purchase_order_id.as_ref())
            {
                return Err(crate::errors::messages::reverse_flow::purchase_return_source_mismatch());
            }
            source.purchase_order_id
        },
        None => match refund.source_purchase_order_id.as_deref() {
            Some(id) => PurchaseOrderId::new(id),
            None if refund.settlement_method == SupplierSettlementMethod::SupplierCredit => {
                return Err(crate::errors::messages::reverse_flow::purchase_order_purchase_return_required());
            },
            None => return Ok(None),
        },
    };

    let mut order = db
        .purchase_orders()
        .find_by_id(purchase_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::source_procurement_not_found)?;
    let account = db
        .payable_accounts()
        .find_by_purchase_order(&purchase_id, executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::procurement_payable_not_found)?;
    if order.supplier_id != refund.supplier_id || account.supplier_id != refund.supplier_id {
        return Err(crate::errors::messages::reverse_flow::refund_supplier_mismatch());
    }

    let settlement = if let Some(decision) =
        open_legacy_decision(db, &purchase_id, refund.settlement_decision_key.as_deref(), executor).await?
    {
        validate_legacy_settlement(db, &order, refund, &decision, executor).await?;
        let returns = db.purchase_return_orders().find_by_purchase_order(&purchase_id, executor).await?;
        let return_ids =
            returns.iter().map(|record| PurchaseReturnOrderId::new(&record.base.id)).collect::<Vec<_>>();
        ReturnSettlement {
            account,
            purchase_id: purchase_id.clone(),
            return_ids,
            purchase_return_order_id: None,
            supplier_confirmation: decision.supplier_confirmation,
        }
    } else {
        let returns = db.purchase_return_orders().find_by_purchase_order(&purchase_id, executor).await?;
        let (source, confirmation) = posted_return_confirmation(refund, &returns)?;
        let return_ids =
            returns.iter().map(|record| PurchaseReturnOrderId::new(&record.base.id)).collect::<Vec<_>>();
        let pending = db.supplier_refunds().pending_for_purchase(&purchase_id, &return_ids, executor).await?;
        refund.ensure_over_settled_limit(account.over_settled_total, &pending)?;
        ReturnSettlement {
            account,
            purchase_id: purchase_id.clone(),
            return_ids,
            purchase_return_order_id: Some(PurchaseReturnOrderId::new(&source.base.id)),
            supplier_confirmation: confirmation.to_owned(),
        }
    };

    // 同一采购的退款、留抵申请和旧方案共用 CAS，跨原付款的并发申请也不能共用同一超付额度。
    db.purchase_orders().update(&mut order, executor).await?;
    Ok(Some(settlement))
}

fn posted_return_confirmation<'a>(
    refund: &SupplierRefund,
    returns: &'a [PurchaseReturnOrder],
) -> Result<(&'a PurchaseReturnOrder, &'a str)> {
    returns
        .iter()
        .filter(|row| {
            refund.purchase_return_order_id.as_ref().is_none_or(|id| id.as_ref() == row.base.id)
                && matches!(
                    row.stable.status,
                    PurchaseReturnStatus::Returned | PurchaseReturnStatus::Completed
                )
                && row.approval_subject_version > 0
                && row.debit_posted_at.is_some()
        })
        .filter_map(|row| {
            row.supplier_confirmation
                .as_deref()
                .filter(|confirmation| !confirmation.trim().is_empty())
                .map(|confirmation| (row, confirmation))
        })
        .max_by_key(|(row, _)| (row.debit_posted_at, row.base.id.as_str()))
        .ok_or_else(crate::errors::messages::reverse_flow::approval_supplier_conflict)
}

async fn open_legacy_decision(
    db: &Database,
    purchase_id: &PurchaseOrderId,
    decision_key: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<Option<ReturnSettlementDecision>> {
    let Some(key) = decision_key else {
        return Ok(None);
    };
    Ok(find_open_for_purchase(db, purchase_id.as_ref(), executor)
        .await?
        .and_then(|update| update.return_settlement)
        .filter(|decision| decision.idempotency_key == key))
}

async fn validate_legacy_settlement(
    db: &Database,
    order: &PurchaseOrder,
    refund: &SupplierRefund,
    decision: &ReturnSettlementDecision,
    executor: &mut dyn Executor,
) -> Result<()> {
    let plan = direct_return_plan(db, &DatabaseCoverageSource::new(db), order, executor).await?;
    if plan.sales_revision_id != decision.sales_revision_id
        || plan.target_gross != decision.target_gross
        || plan.lines.iter().any(|line| !line.required_return.to_decimal().is_zero())
    {
        return Err(crate::errors::messages::reverse_flow::source_return_changed());
    }

    let limit = if refund.settlement_method == SupplierSettlementMethod::SupplierCredit {
        decision.credit_amount
    } else {
        decision.refund_amount
    };
    let settlements = purchase_settlements(db, &order.base.id, executor).await?;
    refund.ensure_settlement_limit(limit, &settlements)?;
    Ok(())
}

// 审批通过后建立留抵余额；该操作不生成现金退款或新付款。
//
// `db` / `executor` 为财务过账事务；`refund` 为已审批的留抵意图；`payment` 为原实际付款；`account` 为经本次事务复核的原应付。
//
// 一份来源唯一、尚未使用的余额。付款主体缺失或与应付主体不一致时拒绝。
pub(super) async fn create_credit(
    db: &Database,
    refund: &SupplierRefund,
    payment: &SupplierPayment,
    account: &PayableAccount,
    executor: &mut dyn Executor,
) -> Result<()> {
    let payer = payment
        .payer_party_id
        .as_ref()
        .filter(|id| !id.is_empty())
        .ok_or_else(crate::errors::messages::reverse_flow::payment_missing_disallowed)?;
    if account.settlement_party_id.as_ref() != Some(payer) {
        return Err(crate::errors::messages::reverse_flow::payment_procurement_mismatch());
    }

    let record = SupplierCredit {
        base: BaseModel::new(format!("SC-{}", refund.base.id)),
        source_refund_id: refund.base.id.clone(),
        source_purchase_order_id: account.source_document_id.clone(),
        original_payment_id: payment.base.id.clone(),
        supplier_id: refund.supplier_id.to_string(),
        payer_party_id: payer.clone(),
        amount: refund.amount,
        used_amount: Amount::zero(),
    };
    supplier_credits(db).create(&record, executor).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::Instant;
    use erp_core::ids::{SupplierAccountId, SupplierPaymentId, SupplierRefundId};
    use erp_returns::entity::returns::{PurchaseReturnOrderData, ReturnMode, SupplierRefundData};

    use super::*;

    fn refund(source: Option<&str>) -> SupplierRefund {
        SupplierRefund::new(
            SupplierRefundId::new("refund"),
            SupplierRefundData {
                refund_no: "SRF-1".into(),
                purchase_return_order_id: source.map(PurchaseReturnOrderId::new),
                supplier_id: SupplierAccountId::new("supplier"),
                original_payment_id: Some(SupplierPaymentId::new("payment")),
                original_payable_entry_id: None,
                reason_code: None,
                reason_text: "退货退款".into(),
                amount: Amount::from_str("10").unwrap(),
                handled_by: "operator".into(),
                reviewed_by: "reviewer".into(),
                occurred_at: Instant::from_unix_secs(100),
                evidence_attachment_id: None,
            },
            "operator",
        )
        .unwrap()
    }

    fn purchase_return(id: &str, approved: bool, posted_at: Option<i64>) -> PurchaseReturnOrder {
        let mut row = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new(id),
            PurchaseReturnOrderData {
                purchase_return_no: format!("PR-{id}"),
                purchase_order_id: PurchaseOrderId::new("purchase"),
                sales_return_case_id: None,
                return_mode: ReturnMode::CompanyWarehouseToSupplier,
            },
            "buyer",
        )
        .unwrap();
        row.stable.status = PurchaseReturnStatus::Returned;
        row.approval_subject_version = u32::from(approved);
        row.debit_posted_at = posted_at.map(Instant::from_unix_secs);
        row.supplier_confirmation = Some(format!("确认凭据-{id}"));
        row
    }

    #[test]
    fn purchase_only_source_uses_latest_approved_return_with_posted_debit() {
        let rows = [
            purchase_return("old", true, Some(11)),
            purchase_return("new", true, Some(12)),
            purchase_return("unapproved", false, Some(13)),
            purchase_return("unposted", true, None),
        ];
        assert_eq!(posted_return_confirmation(&refund(None), &rows).unwrap().1, "确认凭据-new");
    }

    #[test]
    fn explicit_source_never_falls_back_to_another_purchase_return() {
        let mut requested = purchase_return("requested", true, Some(11));
        requested.supplier_confirmation = None;
        let rows = [requested, purchase_return("other", true, Some(12))];

        assert!(posted_return_confirmation(&refund(Some("requested")), &rows).is_err());
        assert_eq!(posted_return_confirmation(&refund(Some("other")), &rows).unwrap().1, "确认凭据-other");
    }

    #[test]
    fn per_payment_in_approval_totals_isolate_purchase_and_other_statuses() {
        let pay_a = SupplierPaymentId::new("pay-a");
        let pay_b = SupplierPaymentId::new("pay-b");
        let po_1 = PurchaseOrderId::new("po-1");
        let ret_1 = PurchaseReturnOrderId::new("ret-1");

        let make = |id: &str,
                    pay: &SupplierPaymentId,
                    po: Option<&str>,
                    ret: Option<&str>,
                    amt: &str,
                    status: SupplierRefundStatus| {
            let mut r = refund(ret);
            r.base.id = id.into();
            r.original_payment_id = Some(pay.clone());
            r.source_purchase_order_id = po.map(str::to_owned);
            r.amount = Amount::from_str(amt).unwrap();
            r.status = status;
            r
        };

        let rows = vec![
            // 同付款同采购在途 30 → 计入采购占用与付款总占用。
            make("r1", &pay_a, Some("po-1"), None, "30.00", SupplierRefundStatus::InApproval),
            // 仅绑定退货单的存量在途 15 → 计入采购占用与付款总占用。
            make("r2", &pay_a, None, Some("ret-1"), "15.00", SupplierRefundStatus::InApproval),
            // 同付款独立退款在途 10（无采购绑定）→ 保守计入采购占用与付款总占用。
            make("r3", &pay_a, None, None, "10.00", SupplierRefundStatus::InApproval),
            // 同付款另一采购在途 25 → 仅计入付款总占用，不占用 po-1 核销额。
            make("r4", &pay_a, Some("po-2"), None, "25.00", SupplierRefundStatus::InApproval),
            // 另一笔付款 pay_b → 不计入 pay_a。
            make("r5", &pay_b, Some("po-1"), None, "40.00", SupplierRefundStatus::InApproval),
            // 非审批中与自身排除。
            make("self", &pay_a, Some("po-1"), None, "20.00", SupplierRefundStatus::InApproval),
            make("draft", &pay_a, Some("po-1"), None, "50.00", SupplierRefundStatus::Draft),
            make("posted", &pay_a, Some("po-1"), None, "50.00", SupplierRefundStatus::Posted),
        ];

        let (for_po, all_on_pay) =
            payment_in_approval_totals(&pay_a, Some(&po_1), std::slice::from_ref(&ret_1), "self", &rows);
        assert_eq!(for_po, Amount::from_str("55.00").unwrap());
        assert_eq!(all_on_pay, Amount::from_str("80.00").unwrap());
    }

    #[test]
    fn payment_remaining_capacity_subtracts_posted_reversals_and_ignores_non_posted() {
        use erp_core::ids::PaymentReversalId;
        use erp_returns::entity::returns::PaymentReversalData;

        let make_rev = |id: &str, amt: &str, status: PaymentReversalStatus| {
            let mut rev = PaymentReversal::new(
                PaymentReversalId::new(id),
                PaymentReversalData {
                    reversal_no: format!("PRV-{id}"),
                    original_supplier_payment_id: SupplierPaymentId::new("pay-1"),
                    reason_code: None,
                    reason_text: "付款冲正".into(),
                    amount: Amount::from_str(amt).unwrap(),
                    handled_by: "operator".into(),
                    reviewed_by: "reviewer".into(),
                    occurred_at: Instant::from_unix_secs(100),
                    evidence_attachment_id: None,
                },
                "operator",
            )
            .unwrap();
            rev.status = status;
            rev
        };

        let mut deleted_posted = make_rev("rev-del", "15.00", PaymentReversalStatus::Posted);
        deleted_posted.base.deleted_at = 1_700_000_001;

        let reversals = vec![
            make_rev("rev-posted-1", "25.00", PaymentReversalStatus::Posted),
            make_rev("rev-posted-2", "10.00", PaymentReversalStatus::Posted),
            make_rev("rev-draft", "40.00", PaymentReversalStatus::Draft),
            make_rev("rev-in-approval", "30.00", PaymentReversalStatus::InApproval),
            make_rev("rev-rejected", "20.00", PaymentReversalStatus::Rejected),
            deleted_posted,
        ];

        // 原付款 100 - 已过账退款 20 - 已过账冲正 35 - 审批中退款 15 = 剩余可用 30
        let remaining = payment_remaining_capacity(
            Amount::from_str("100.00").unwrap(),
            Amount::from_str("20.00").unwrap(),
            &reversals,
            Amount::from_str("15.00").unwrap(),
        );
        assert_eq!(remaining, Amount::from_str("30.00").unwrap());

        // 超出总额时归零不溢出
        let clamped = payment_remaining_capacity(
            Amount::from_str("50.00").unwrap(),
            Amount::from_str("30.00").unwrap(),
            &reversals,
            Amount::from_str("10.00").unwrap(),
        );
        assert_eq!(clamped, Amount::zero());
    }
}
