//! 采购单据的结构化快照（数据模型 §4.4：正式版本内联结构化快照，非 JSON blob）。
//!
//! 快照字段由 P3 在形成提交/版本时填充，P1 只负责定义与校验。

use chrono::{Datelike, Days};
use erp_core::common::time::BusinessDate;
use erp_core::money::{Amount, Rate, round_to_cent};
use erp_core::validation::normalize_required_text;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::entity::facts::PaymentTermFact;

/// 供应商名称最大长度。
const SUPPLIER_NAME_MAX_LEN: usize = 256;
/// 付款条件代码最大长度。
const PAYMENT_TERM_MAX_LEN: usize = 64;

/// 提交/生效时点的供应商快照（§6.6 `supplier_snapshot`）。
///
/// 只保存结构化业务字段（当前为供应商名称），基础资料后续修改不改变历史单据（§4.4）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupplierSnapshot {
    /// 供应商名称。
    pub supplier_name: String,
}

impl SupplierSnapshot {
    /// 创建供应商快照。
    ///
    /// 校验并规范化供应商名称（去首尾空白、非空、长度上限）。
    ///
    /// 返回快照实例。名称为空或超长时返回错误。
    pub fn new(supplier_name: String) -> Result<Self> {
        let supplier_name = normalize_required_text(
            supplier_name,
            crate::error::messages::purchase_order::SUPPLIER_NAME_REQUIRED,
            SUPPLIER_NAME_MAX_LEN,
            crate::error::messages::purchase_order::SUPPLIER_NAME_TOO_LONG,
        )?;
        Ok(Self { supplier_name })
    }
}

/// 付款条件与先款后货门禁快照（§6.6 `payment_term_snapshot`）。
///
/// 保存付款条件代码、是否先款后货（PREPAY）以及履约前最低有效付款金额/比例；
/// 金额/比例为可选的冻结门槛，由 P3 在提交时按供应商商业资料快照填充。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentTermSnapshot {
    /// 付款条件代码。
    pub payment_term_code: String,
    /// 是否先款后货（PREPAY）。
    pub prepay_gate: bool,
    /// 履约前最低有效付款金额。
    pub prepay_minimum_amount: Option<Amount>,
    /// 履约前最低有效付款比例。
    pub prepay_minimum_ratio: Option<Rate>,
}

impl PaymentTermSnapshot {
    /// 创建付款条件快照。
    ///
    /// 校验并规范化付款条件代码，并拒绝负的金额/比例门槛。
    ///
    /// 返回快照实例。代码为空、不是可计算的受控付款条件、门禁与条件不一致，或金额/比例门槛为负时返回错误。
    ///
    /// - `prepay_minimum_amount`：履约前最低有效付款金额（可空）。
    /// - `prepay_minimum_ratio`：履约前最低有效付款比例（可空）。
    /// - `resolve_term`：供应商提供方的历史快照解析回调，在代码规范化后、门禁校验前调用。
    pub fn new(
        payment_term_code: String,
        prepay_gate: bool,
        prepay_minimum_amount: Option<Amount>,
        prepay_minimum_ratio: Option<Rate>,
        resolve_term: impl FnOnce(&str) -> Result<PaymentTermFact>,
    ) -> Result<Self> {
        let payment_term_code = normalize_required_text(
            payment_term_code,
            crate::error::messages::purchase_order::PAYMENT_REQUIRED,
            PAYMENT_TERM_MAX_LEN,
            crate::error::messages::purchase_order::PAYMENT_TOO_LONG,
        )?;
        let payment_term = resolve_term(&payment_term_code)?;
        if payment_term.prepay_gate != prepay_gate {
            return Err(Error::from(crate::error::messages::purchase_order::PAYMENT_MISMATCH));
        }

        if let Some(amount) = prepay_minimum_amount
            && amount.to_decimal() < rust_decimal::Decimal::ZERO
        {
            return Err(Error::from(crate::error::messages::purchase_order::AMOUNT_DISALLOWED));
        }
        // 新版本始终冻结提供方比例；显式门槛仍保留调用方约定。
        let prepay_minimum_ratio = prepay_minimum_ratio.or(payment_term.prepay_minimum_ratio);
        if let Some(ratio) = prepay_minimum_ratio
            && ratio.to_decimal() < rust_decimal::Decimal::ZERO
        {
            return Err(Error::from(crate::error::messages::purchase_order::RATIO_DISALLOWED));
        }

        Ok(Self {
            payment_term_code: payment_term.canonical_code,
            prepay_gate,
            prepay_minimum_amount,
            prepay_minimum_ratio,
        })
    }

    /// 计算当前版本履约前必须达到的累计付款金额。
    ///
    /// 非先款条件返回 `None`；同时冻结金额与比例时取较大门槛。先款门槛缺失、负值或比例运算溢出时返回错误。
    ///
    /// `gross_amount` 为当前生效采购版本含税总额。
    pub fn required_prepayment(&self, gross_amount: Amount) -> Result<Option<Amount>> {
        if !self.prepay_gate {
            return Ok(None);
        }
        if self.prepay_minimum_amount.is_none() && self.prepay_minimum_ratio.is_none() {
            return Err(Error::from(
                crate::error::messages::purchase_order::PREPAY_MINIMUM_AMOUNT_PREPAY_MINIMUM_RATIO_INVALID,
            ));
        }

        let fixed = self.prepay_minimum_amount.unwrap_or(Amount::zero());
        if gross_amount < Amount::zero() || fixed < Amount::zero() {
            return Err(Error::from(crate::error::messages::purchase_order::AMOUNT_DISALLOWED));
        }

        let proportional = match self.prepay_minimum_ratio {
            Some(ratio) if ratio.to_decimal().is_sign_negative() => {
                return Err(Error::from(crate::error::messages::purchase_order::RATIO_DISALLOWED));
            },
            Some(ratio) => {
                let value = gross_amount.to_decimal().checked_mul(ratio.to_decimal()).ok_or_else(|| {
                    Error::from(crate::error::messages::purchase_order::AMOUNT_SCOPE_OUT_OF_RANGE)
                })?;
                Amount::try_from(round_to_cent(value))?
            },
            None => Amount::zero(),
        };
        Ok(Some(fixed.max(proportional)))
    }

    /// 计算采购应付的计划付款日。
    ///
    /// 先款/现结条件以采购最终通过日为付款日；货到 15/30 天条件以提交行中最晚预计交付日为基准。未知付款条件不得静默回退为当天。
    ///
    /// 返回由冻结付款条件确定的计划付款日。后付条件缺少预计交付日、条件未登记规则或日期溢出时返回错误。
    ///
    /// - `approved_on`：采购单最终通过的业务日期。
    /// - `resolve_term`：供应商提供方的历史快照解析回调，先于交付日期校验调用。
    pub fn payable_due_date(
        &self,
        approved_on: BusinessDate,
        expected_delivery_on: Option<BusinessDate>,
        resolve_term: impl FnOnce(&str) -> Result<PaymentTermFact>,
    ) -> Result<BusinessDate> {
        let payment_term = resolve_term(&self.payment_term_code)?;

        if let Some((period, days)) = payment_term.calendar_due {
            let base = period.end(
                expected_delivery_on.ok_or(crate::error::messages::purchase_order::SETTLEMENT_MISSING)?,
            )?;
            let due = base
                .as_naive_date()
                .checked_add_days(Days::new(u64::from(days)))
                .ok_or(crate::error::messages::purchase_order::PAYMENT_SCOPE_OUT_OF_RANGE)?;
            return BusinessDate::from_ymd(due.year(), due.month(), due.day())
                .ok_or_else(|| Error::from(crate::error::messages::purchase_order::PAYMENT_INVALID));
        }

        let Some(days) = payment_term.days_after_delivery else {
            return Ok(approved_on);
        };
        let delivery_on =
            expected_delivery_on.ok_or(crate::error::messages::purchase_order::PAYABLE_DUE_DATE_OK_OR)?;
        let due = delivery_on
            .as_naive_date()
            .checked_add_days(Days::new(days))
            .ok_or(crate::error::messages::purchase_order::PAYMENT_SCOPE_OUT_OF_RANGE)?;
        BusinessDate::from_ymd(due.year(), due.month(), due.day())
            .ok_or_else(|| Error::from(crate::error::messages::purchase_order::PAYMENT_INVALID))
    }
}

#[cfg(test)]
mod tests {

    use erp_core::common::time::BusinessDate;

    use super::{PaymentTermSnapshot, SupplierSnapshot};

    #[test]
    fn required_prepayment_uses_frozen_thresholds_and_cent_rounding() {
        let mut snapshot = PaymentTermSnapshot {
            payment_term_code: "PREPAY_50".into(),
            prepay_gate: true,
            prepay_minimum_amount: None,
            prepay_minimum_ratio: Some("0.5".parse().unwrap()),
        };
        assert_eq!(snapshot.required_prepayment("60".parse().unwrap()).unwrap(), Some("30".parse().unwrap()));
        assert_eq!(
            snapshot.required_prepayment("0.03".parse().unwrap()).unwrap(),
            Some("0.02".parse().unwrap())
        );

        snapshot.prepay_minimum_amount = Some("40".parse().unwrap());
        assert_eq!(snapshot.required_prepayment("60".parse().unwrap()).unwrap(), Some("40".parse().unwrap()));

        snapshot.prepay_minimum_amount = None;
        snapshot.prepay_minimum_ratio = None;
        assert!(snapshot.required_prepayment("60".parse().unwrap()).is_err());
        snapshot.prepay_minimum_ratio = Some("-0.5".parse().unwrap());
        assert!(snapshot.required_prepayment("60".parse().unwrap()).is_err());

        snapshot.prepay_gate = false;
        assert_eq!(snapshot.required_prepayment("60".parse().unwrap()).unwrap(), None);
    }

    #[test]
    fn supplier_snapshot_trims_and_requires_name() {
        let snapshot = SupplierSnapshot::new(" 北京华联供应商 ".to_string()).unwrap();
        assert_eq!(snapshot.supplier_name, "北京华联供应商");
        assert!(SupplierSnapshot::new("   ".to_string()).is_err());
    }

    #[test]
    fn payment_term_snapshot_normalizes_and_rejects_negative_gates() {
        use std::str::FromStr;

        use erp_core::money::Amount;

        let snapshot = PaymentTermSnapshot::new(
            " PREPAY-30 ".to_string(),
            true,
            Some(Amount::from_str("100.00").unwrap()),
            None,
            crate::entity::test_support::payment_term,
        );
        assert!(snapshot.is_ok());
        assert_eq!(snapshot.unwrap().payment_term_code, "PREPAY_30");

        let negative = PaymentTermSnapshot::new(
            "P30".to_string(),
            true,
            Some(Amount::from_str("-1.00").unwrap()),
            None,
            crate::entity::test_support::payment_term,
        );
        assert!(negative.is_err());
    }

    #[test]
    fn payment_term_computes_prepay_and_postpay_due_dates() {
        let approved = BusinessDate::from_ymd(2026, 8, 26).unwrap();
        let delivery = BusinessDate::from_ymd(2026, 9, 1).unwrap();
        let prepay = PaymentTermSnapshot::new(
            "PREPAY_30".to_string(),
            true,
            None,
            None,
            crate::entity::test_support::payment_term,
        )
        .unwrap();
        let cash = PaymentTermSnapshot::new(
            "CASH_ON_APPROVAL".to_string(),
            false,
            None,
            None,
            crate::entity::test_support::payment_term,
        )
        .unwrap();
        let postpay = PaymentTermSnapshot::new(
            "POSTPAY_NET15".to_string(),
            false,
            None,
            None,
            crate::entity::test_support::payment_term,
        )
        .unwrap();

        assert_eq!(
            prepay.payable_due_date(approved, None, crate::entity::test_support::payment_term).unwrap(),
            approved
        );
        assert_eq!(
            cash.payable_due_date(approved, None, crate::entity::test_support::payment_term).unwrap(),
            approved
        );
        assert_eq!(
            postpay
                .payable_due_date(approved, Some(delivery), crate::entity::test_support::payment_term)
                .unwrap(),
            BusinessDate::from_ymd(2026, 9, 16).unwrap()
        );
    }

    #[test]
    fn payment_term_rejects_ambiguous_terms_before_approval() {
        let approved = BusinessDate::from_ymd(2026, 8, 26).unwrap();
        let postpay = PaymentTermSnapshot::new(
            "NET-30".to_string(),
            false,
            None,
            None,
            crate::entity::test_support::payment_term,
        )
        .unwrap();

        assert!(postpay.payable_due_date(approved, None, crate::entity::test_support::payment_term).is_err());
        assert!(
            PaymentTermSnapshot::new(
                "先用后付".to_string(),
                false,
                None,
                None,
                crate::entity::test_support::payment_term
            )
            .is_err()
        );
        assert!(
            PaymentTermSnapshot::new(
                "CONTRACT".to_string(),
                false,
                None,
                None,
                crate::entity::test_support::payment_term
            )
            .is_err()
        );
    }

    #[test]
    fn payment_term_requires_matching_prepay_gate() {
        assert!(
            PaymentTermSnapshot::new(
                "PREPAY_30".to_string(),
                false,
                None,
                None,
                crate::entity::test_support::payment_term
            )
            .is_err()
        );
        assert!(
            PaymentTermSnapshot::new(
                "POSTPAY_NET30".to_string(),
                true,
                None,
                None,
                crate::entity::test_support::payment_term
            )
            .is_err()
        );
    }
    #[test]
    fn periodic_due_dates_use_delivery_period_and_require_delivery() {
        use erp_core::common::calendar::CalendarPeriod;

        use crate::entity::facts::PaymentTermFact;
        let approved = BusinessDate::from_ymd(2026, 8, 26).unwrap();
        let delivery = BusinessDate::from_ymd(2026, 9, 10).unwrap();
        for (period, expected) in [
            (CalendarPeriod::Week, (2026, 9, 28)),
            (CalendarPeriod::Month, (2026, 10, 15)),
            (CalendarPeriod::Quarter, (2026, 10, 15)),
            (CalendarPeriod::HalfYear, (2027, 1, 15)),
            (CalendarPeriod::Year, (2027, 1, 15)),
        ] {
            let resolve = |_: &str| Ok(PaymentTermFact::new("period").with_calendar_due((period, 15)));
            let snapshot = PaymentTermSnapshot::new("period".into(), false, None, None, resolve).unwrap();
            assert_eq!(
                snapshot.payable_due_date(approved, Some(delivery), resolve).unwrap(),
                BusinessDate::from_ymd(expected.0, expected.1, expected.2).unwrap()
            );
            assert!(snapshot.payable_due_date(approved, None, resolve).is_err());
        }
    }
}
