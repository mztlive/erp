//! 采购与供应商确认的退货款处置意图，不代表资金或余额已入账。
use erp_core::money::Amount;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// 采购提交的不可变处置方案。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReturnSettlementDecision {
    pub idempotency_key: String,
    pub sales_revision_id: String,
    pub target_gross: Amount,
    pub refund_amount: Amount,
    pub credit_amount: Amount,
    pub supplier_confirmation: String,
}
/// 复核历史退货款处置时使用的当前采购依据。
pub struct ReturnSettlementBasis {
    pub sales_revision_id: String,
    pub target_gross: Amount,
    pub physical_complete: bool,
}

impl ReturnSettlementDecision {
    /// 判断当前采购是否可交接财务办理。方案与当前依据匹配且实物已完成时返回真。
    ///
    /// * `revision` / `target` - 当前销售依据及采购目标。
    ///
    /// * `pending` / `physical_complete` - 已登记退货未结案，且应退实物已全部确认。
    pub fn ready_for_finance(
        decision: Option<&Self>,
        revision: &str,
        target: Amount,
        pending: bool,
        physical_complete: bool,
    ) -> bool {
        pending && physical_complete && decision.is_some_and(|value| value.matches_source(revision, target))
    }

    /// 实物已退完并且来源版本、采购目标金额与已确认方案一致时才允许继续结算。
    pub fn accepts_basis(&self, basis: &ReturnSettlementBasis) -> bool {
        basis.physical_complete && self.matches_source(&basis.sales_revision_id, basis.target_gross)
    }

    /// 计算本次需处理的款票差额。大于目标的部分，否则为零。
    ///
    /// * `total` / `target` - 当前净额及目标。
    pub fn excess(total: Amount, target: Amount) -> Amount {
        if total > target { total.checked_sub(target) } else { Amount::zero() }
    }

    /// 核对本次方案与当前来源及多付金额完全一致。
    ///
    /// 金额守恒且依据完整时成功。版本过期、负数、金额不守恒或缺少依据时拒绝。
    ///
    /// * `revision` / `target` - 当前来源版本与调整目标。
    ///
    /// `excess` 为当前需退款或转留抵的金额。
    pub fn validate(&self, revision: &str, target: Amount, excess: Amount) -> Result<()> {
        if !self.matches_source(revision, target) {
            return Err(Error::from(crate::error::messages::purchase_order::SALES_ORDER_AMOUNT_CHANGED));
        }

        if self.idempotency_key.trim().is_empty()
            || self.idempotency_key.len() > 128
            || self.supplier_confirmation.trim().is_empty()
            || self.supplier_confirmation.len() > 1500
        {
            return Err(Error::from(crate::error::messages::purchase_order::SUPPLIER_SUBMISSION_INVALID));
        }

        if self.refund_amount < Amount::zero()
            || self.credit_amount < Amount::zero()
            || self.refund_amount.to_decimal().checked_add(self.credit_amount.to_decimal())
                != Some(excess.to_decimal())
        {
            return Err(Error::from(crate::error::messages::purchase_order::REFUND_AMOUNT_REQUIRED));
        }
        Ok(())
    }

    fn matches_source(&self, revision: &str, target: Amount) -> bool {
        self.sales_revision_id == revision && self.target_gross == target
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;
    fn amount(value: &str) -> Amount {
        Amount::from_str(value).unwrap()
    }
    fn decision() -> ReturnSettlementDecision {
        ReturnSettlementDecision {
            idempotency_key: "key".into(),
            sales_revision_id: "r2".into(),
            target_gross: amount("1000"),
            refund_amount: amount("75"),
            credit_amount: amount("100"),
            supplier_confirmation: "供应商确认退货及留抵".into(),
        }
    }
    #[test]
    fn finance_handoff_requires_current_decision_and_confirmed_physical_return() {
        let plan = decision();
        assert!(ReturnSettlementDecision::ready_for_finance(Some(&plan), "r2", amount("1000"), true, true));
        for (decision, revision, pending, returned) in [
            (None, "r2", true, true),
            (Some(&plan), "r3", true, true),
            (Some(&plan), "r2", false, true),
            (Some(&plan), "r2", true, false),
        ] {
            assert!(!ReturnSettlementDecision::ready_for_finance(
                decision,
                revision,
                amount("1000"),
                pending,
                returned
            ));
        }

        assert_eq!(ReturnSettlementDecision::excess(amount("1175"), amount("1000")), amount("175"));
        assert_eq!(ReturnSettlementDecision::excess(amount("900"), amount("1000")), amount("0"));
    }
    #[test]
    fn settlement_requires_the_frozen_revision_amount_and_completed_returns() {
        let plan = decision();
        let mut basis = ReturnSettlementBasis {
            sales_revision_id: "r2".into(),
            target_gross: amount("1000"),
            physical_complete: true,
        };
        assert!(plan.accepts_basis(&basis));
        basis.physical_complete = false;
        assert!(!plan.accepts_basis(&basis));
        basis.physical_complete = true;
        basis.target_gross = amount("999");
        assert!(!plan.accepts_basis(&basis));
        basis.target_gross = plan.target_gross;
        basis.sales_revision_id = "r3".into();
        assert!(!plan.accepts_basis(&basis));
    }

    #[test]
    fn split_cash_and_credit_must_conserve_excess() {
        let mut plan = decision();
        assert!(plan.validate("r2", amount("1000"), amount("175")).is_ok());
        plan.credit_amount = amount("101");
        assert!(plan.validate("r2", amount("1000"), amount("175")).is_err());
        plan.credit_amount = amount("-1");
        assert!(plan.validate("r2", amount("1000"), amount("74")).is_err());
    }
    #[test]
    fn changed_basis_or_missing_evidence_is_rejected() {
        let mut plan = decision();
        assert!(plan.validate("r3", amount("1000"), amount("175")).is_err());
        assert!(plan.validate("r2", amount("900"), amount("175")).is_err());

        plan.supplier_confirmation.clear();
        assert!(plan.validate("r2", amount("1000"), amount("175")).is_err());
    }
}
