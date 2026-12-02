//! 供应商现金退款或留抵确认的原子过账。
use erp_core::ids::PurchaseOrderId;
use erp_procure_to_pay::procure_to_pay::return_finance::sync_return_finance;
use erp_returns::entity::returns::SupplierSettlementMethod;
use erp_returns::repository::{ReturnsExt, SupplierRefundPostedTotalsExt};

use erp_returns::service::approval::ensure_approval_subject_version;

use super::*;
use crate::reverse_flow::return_settlement::{create_credit, validate_settlement};
use crate::reverse_flow::sync_purchase_return_completion;
// 在最终通过事务内执行过账副作用并写回退款单。
//
// `refund_id` 为退款单主键；`expected_subject_version` 为审批冻结提交版本；`executor` 为最终通过事务的执行器；本函数不再开启事务。成功时无返回值。退款单已过账并写回。
//
// 非审批中、版本不匹配、原付款不存在、累计超额或仓储失败时返回错误。
pub(in crate::reverse_flow) async fn apply_supplier_refund_final_post(
    db: &Database,
    rbac: &ReverseFlowPorts,
    refund_id: &str,
    expected_subject_version: u32,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut refund =
        ReturnsService::new(db.clone()).prepare_supplier_refund_post(refund_id, executor).await?;
    ensure_approval_subject_version(refund.approval_subject_version, expected_subject_version)?;
    execute_supplier_refund_domain_action(
        &mut refund,
        erp_workflow::service::approval::policy::ApprovalDomainAction::SupplierRefundPost,
    )?;

    let purchase_ids = apply_supplier_refund_posting(db, &refund, actor.id(), executor).await?;
    ReturnsService::new(db.clone()).persist_supplier_refund_post(&mut refund, executor).await?;
    for purchase_id in purchase_ids {
        sync_return_finance(db, rbac.finance_responsibility.as_ref(), purchase_id.as_ref(), executor).await?;
        sync_purchase_return_completion(db, &purchase_id, actor, executor).await?;
    }

    let audit =
        actor.clone().resource_log("supplier_refund.post", "supplier_refund", refund.base.id.clone())?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

// 在调用方事务内写入退款入账副作用。原付款不存在、累计超额或仓储失败时返回错误。
async fn apply_supplier_refund_posting(
    db: &Database,
    refund: &SupplierRefund,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<Vec<PurchaseOrderId>> {
    let account = validate_settlement(db, refund, executor).await?;

    let original_payment_id = erp_returns::service::supplier_refund::original_payment_id(refund)?;
    let mut payment = erp_finance::service::payable::supplier_refund::load_posted_payment_for_refund(
        db,
        &original_payment_id,
        executor,
    )
    .await?;
    ReturnsService::new(db.clone()).validate_supplier_refund_amount(refund, payment.amount, executor).await?;
    payment.cash_refunded_amount = db
        .supplier_refunds()
        .posted_refund_total_by_payment(&original_payment_id, &refund.base.id, executor)
        .await?;

    let purchase_ids = erp_finance::service::payable::supplier_refund::persist_refund_offsets_and_reversals(
        db,
        &erp_finance::service::payable::supplier_refund::SupplierRefundPostingFact {
            refund_id: refund.base.id.clone(),
            target_account_id: account.as_ref().map(|row| row.base.id.clone()),
            amount: refund.amount,
            occurred_at: refund.occurred_at,
        },
        &payment,
        actor_id,
        executor,
    )
    .await?;

    if refund.settlement_method == SupplierSettlementMethod::SupplierCredit {
        let account = account.as_ref().ok_or_else(|| {
            Error::ConflictError(crate::errors::messages::reverse_flow::SOURCE_PAYABLE_MISSING.into())
        })?;
        create_credit(db, refund, &payment, account, executor).await?;
    } else {
        payment.record_cash_refund(refund.amount)?;
    }
    db.supplier_payments().update(&mut payment, executor).await?;

    Ok(purchase_ids)
}
