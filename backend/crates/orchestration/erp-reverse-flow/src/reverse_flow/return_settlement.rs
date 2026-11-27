//! 采购退货退款及留抵的来源、超付余额与结算凭据。
use entity_core::BaseModel;
use erp_core::ids::{PurchaseOrderId, PurchaseReturnOrderId};
use erp_core::money::Amount;
use erp_finance::entity::payable::supplier_credit::SupplierCredit;
use erp_finance::entity::payable::{PayableAccount, SupplierPayment};
use erp_finance::repository::PayableExt;
use erp_finance::repository::prelude::*;
use erp_finance::repository::supplier_credit::supplier_credits;
use erp_finance::service::payable::supplier_refund::validate_return_refund_allocation;
use erp_procurement::entity::purchase_order::{PurchaseOrder, ReturnSettlementDecision};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::purchase_source_update::find_open_for_purchase;
use erp_read_models::purchase_center::direct_return::direct_return_plan;
use erp_returns::entity::returns::{
    PurchaseReturnOrder, PurchaseReturnStatus, SupplierRefund, SupplierSettlementMethod,
};
use erp_returns::repository::direct_return::purchase_settlements;
use erp_returns::repository::{PurchaseReturnOrderRepositoryExt, ReturnsExt, SupplierRefundRepositoryExt};
use erp_returns::service::supplier_refund::original_payment_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::{Error, Result};

struct ReturnSettlement {
    account: PayableAccount,
    purchase_return_order_id: Option<PurchaseReturnOrderId>,
    supplier_confirmation: String,
}

// 提交时核验余额并冻结供应商凭据，同时占用同采购超付额度，随审批状态写入生效。
pub(super) async fn reserve_settlement(
    db: &Database,
    refund: &mut SupplierRefund,
    executor: &mut dyn Executor,
) -> Result<()> {
    if let Some(settlement) = check_settlement(db, refund, executor).await? {
        if let Some(return_id) = settlement.purchase_return_order_id {
            validate_return_refund_allocation(
                db,
                &original_payment_id(refund)?,
                &settlement.account.base.id,
                refund.amount,
                executor,
            )
            .await?;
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
        return Err(Error::ConflictError("采购退货确认依据与审批时不一致，请重新提交".into()));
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
                .ok_or_else(|| Error::NotFound("采购退货单不存在".into()))?;
            if refund
                .source_purchase_order_id
                .as_deref()
                .is_some_and(|id| id != source.purchase_order_id.as_ref())
            {
                return Err(Error::ConflictError("采购退货单与来源采购不一致".into()));
            }
            source.purchase_order_id
        },
        None => match refund.source_purchase_order_id.as_deref() {
            Some(id) => PurchaseOrderId::new(id),
            None if refund.settlement_method == SupplierSettlementMethod::SupplierCredit => {
                return Err(Error::ValidationError("留抵必须关联采购单或采购退货单".into()));
            },
            None => return Ok(None),
        },
    };

    let mut order = db
        .purchase_orders()
        .find_by_id(purchase_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("来源采购不存在".into()))?;
    let account = db
        .payable_accounts()
        .find_by_purchase_order(&purchase_id, executor)
        .await?
        .ok_or_else(|| Error::NotFound("采购应付不存在".into()))?;
    if order.supplier_id != refund.supplier_id || account.supplier_id != refund.supplier_id {
        return Err(Error::BusinessLogicError("退款供应商与来源采购应付不一致".into()));
    }

    let settlement = if let Some(decision) =
        open_legacy_decision(db, &purchase_id, refund.settlement_decision_key.as_deref(), executor).await?
    {
        validate_legacy_settlement(db, &order, refund, &decision, executor).await?;
        ReturnSettlement {
            account,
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
        .ok_or_else(|| Error::ConflictError("请关联已审批并过账且有供应商确认凭据的采购退货单".into()))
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
    let plan = direct_return_plan(db, order, executor).await?;
    if plan.sales_revision_id != decision.sales_revision_id
        || plan.target_gross != decision.target_gross
        || plan.lines.iter().any(|line| !line.required_return.to_decimal().is_zero())
    {
        return Err(Error::ConflictError("来源或退货结果已变化，请重新核对采购方案".into()));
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
        .ok_or_else(|| Error::ConflictError("原付款缺少我方付款主体，不能转留抵".into()))?;
    if account.settlement_party_id.as_ref() != Some(payer) {
        return Err(Error::ConflictError("原付款与采购的付款主体不一致".into()));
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
}
