use erp_core::ids::{CustomerAccountId, ReceivableAccountId, SalesReturnCaseId};
use erp_core::money::Amount;
use erp_finance::entity::receivable::CustomerReceipt;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_finance::service::receivable::customer_refund::{
    load_posted_refund_receipt, remaining_refund_amount_for_account,
};
use erp_returns::entity::returns::{CustomerRefund, ResolutionMode, SalesReturnCaseStatus};
use erp_returns::repository::ReturnsExt;
use erp_returns::service::ReturnsService;
use erp_sales::repository::SalesOrderExt;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::repository::WorkItemRepositoryExt;
use mongodb::Database;
use persistence_core::Executor;

use crate::{Error, Result};

pub(super) struct ReturnRefundTarget {
    pub(super) account_id: ReceivableAccountId,
    // 未接入红字的历史退货，继续由原回款额度约束。
    over_settled: Option<Amount>,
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
        .ok_or_else(|| Error::NotFound("关联的销售退货/异常处理单不存在".into()))?;
    if case.stable.status() == SalesReturnCaseStatus::Voided {
        return Err(Error::BusinessLogicError("关联的销售退货/异常处理单已作废，不能关联客户退款".into()));
    }
    let order = db
        .sales_orders()
        .find_by_id(case.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("关联销售退货单对应的销售单不存在".into()))?;
    if &order.customer_id != customer_id {
        return Err(Error::BusinessLogicError("关联的销售退货单与退款客户不一致".into()));
    }

    if case.resolution_mode != ResolutionMode::ReturnRefund
        || !matches!(
            case.stable.status(),
            SalesReturnCaseStatus::PendingProcurement
                | SalesReturnCaseStatus::PendingFinance
                | SalesReturnCaseStatus::Processing
        )
    {
        return Err(Error::BusinessLogicError("关联的销售退货单当前不能办理退货退款".into()));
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
            return Err(Error::BusinessLogicError("销售退货红字过账后才能办理客户退款".into()));
        }
    }

    let accounts = db.receivable_accounts();
    let account = if legacy {
        accounts.list_by_sales_order(&case.sales_order_id, executor).await?.into_iter().next()
    } else {
        accounts.find_primary_by_sales_order(&case.sales_order_id, executor).await?
    }
    .ok_or_else(|| Error::BusinessLogicError("关联销售退货单未找到对应应收子账".into()))?;
    Ok(ReturnRefundTarget {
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
            // 历史回款可以只登记往来主体，过账仍核对同一往来主体和目标子账的原核销分配。
            None if self.over_settled.is_none() => Ok(()),
            _ => Err(Error::BusinessLogicError("退款客户必须与原回款客户一致".into())),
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
        executor: &mut dyn Executor,
    ) -> Result<Option<Amount>> {
        let Some(over_settled) = self.over_settled else {
            return Ok(requested);
        };
        let reversible = remaining_refund_amount_for_account(db, receipt, &self.account_id, executor).await?;
        let limit = over_settled.min(reversible);
        let amount = requested.unwrap_or(limit);
        ensure_refund_limit(amount, limit)?;
        Ok(Some(amount))
    }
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
        target.submitted_amount(db, &receipt, Some(refund.amount), executor).await?;
    }
    Ok(())
}

fn ensure_refund_limit(amount: Amount, limit: Amount) -> Result<()> {
    if amount > Amount::zero() && amount <= limit {
        return Ok(());
    }
    Err(Error::BusinessLogicError("退货退款金额必须大于零且不超过应收超收额及原回款可退余额".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_receipt_may_have_only_a_counterparty_without_a_customer() {
        let customer = CustomerAccountId::new("customer");
        let other_customer = CustomerAccountId::new("other-customer");
        let mut target =
            ReturnRefundTarget { account_id: ReceivableAccountId::new("receivable"), over_settled: None };
        assert!(target.ensure_receipt_customer(&customer, None).is_ok());
        assert!(target.ensure_receipt_customer(&customer, Some(&other_customer)).is_err());

        target.over_settled = Some(Amount::zero());
        assert!(target.ensure_receipt_customer(&customer, None).is_err());
        assert!(target.ensure_receipt_customer(&customer, Some(&customer)).is_ok());
    }

    #[test]
    fn linked_return_refund_cannot_exceed_the_current_overage() {
        let mut target = ReturnRefundTarget {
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
}
