//! 销售变更应收差额 VO（SALES-E11）。
//!
//! 封装销售变更新版本含税总额与当前生效版本含税总额之间的签约差额方向
//! 与绝对金额。零差额表示无需记账，调用方不得产生分录；正差额为应收增加，
//! 负差额为应收减少。所有金额均为 `Amount`（2 位小数），由领域层保证精度。

use erp_core::money::Amount;
use erp_core::{Error, Result};

use crate::entity::receivable::receivable_account::{
    AccountReviewStatus, ReceivableAccount, ReceivableAccountUpdate,
};
use crate::entity::receivable::{EntryDirection, checked_add_amount, checked_sub_amount};

/// 销售变更应收差额 VO。
///
/// 仅在新旧含税总额不一致时存在；`direction` 表达记账方向，`absolute_amount`
/// 为正数金额，供分录工厂使用。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceivableDelta {
    /// 记账方向。
    direction: EntryDirection,
    /// 绝对金额（恒为正）。
    absolute_amount: Amount,
}

impl ReceivableDelta {
    /// 由新旧含税总额推导应收差额。
    /// 结果：差额为零时返回 `Ok(None)`（无分录）；非零时返回 `Ok(Some(delta))`，
    /// 其中方向与绝对金额已封装。
    /// 绝对金额无法表示为合法 `Amount`（如小数位非法或溢出）时返回错误。
    /// 业务边界：该方法不触及持久化或账户存在性；零差额不得下沉为方向与金额的伪 VO。
    ///
    /// 输入约定：
    /// - `new_gross`：新版本含税总额
    /// - `current_gross`：当前生效版本含税总额
    pub fn try_from_gross(new_gross: Amount, current_gross: Amount) -> Result<Option<Self>> {
        let delta = checked_sub_amount(new_gross, current_gross)?.to_decimal();
        if delta.is_zero() {
            return Ok(None);
        }
        let direction =
            if delta.is_sign_positive() { EntryDirection::Increase } else { EntryDirection::Decrease };
        let absolute = delta.abs();
        let absolute_amount = Amount::try_from(absolute).map_err(|_| {
            Error::from(crate::error::formatting::receivable!(amount_scope_out_of_range, absolute = absolute))
        })?;
        Ok(Some(Self { direction, absolute_amount }))
    }

    /// 返回差额方向。
    /// 结果：`Increase` 表示应收增加，`Decrease` 表示应收冲减。
    pub fn direction(self) -> EntryDirection {
        self.direction
    }

    /// 返回差额绝对金额。
    /// 结果：恒为正数 `Amount`。
    pub fn absolute_amount(self) -> Amount {
        self.absolute_amount
    }

    fn apply_to(self, total: Amount) -> Result<Amount> {
        match self.direction {
            EntryDirection::Increase => checked_add_amount(total, self.absolute_amount),
            EntryDirection::Decrease => checked_sub_amount(total, self.absolute_amount),
        }
    }
}

impl ReceivableAccount {
    pub(crate) fn ensure_sales_change_delta(&self, delta: ReceivableDelta) -> Result<()> {
        let (gross, invoiceable) = self.sales_change_totals(delta)?;
        self.ensure_total_update(gross, invoiceable)
    }

    /// 将销售版本差额叠加到当前应收与可开票净额，并按款票边界校验更新。
    pub(crate) fn apply_sales_change_delta(
        &mut self,
        delta: ReceivableDelta,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        let (gross, invoiceable) = self.sales_change_totals(delta)?;
        self.update(
            ReceivableAccountUpdate {
                gross_total: Some(gross),
                invoiceable_total: Some(invoiceable),
                review_status: Some(AccountReviewStatus::NotApplicable),
                ..Default::default()
            },
            updated_by,
        )
    }

    fn sales_change_totals(&self, delta: ReceivableDelta) -> Result<(Amount, Amount)> {
        Ok((delta.apply_to(self.gross_total)?, delta.apply_to(self.invoiceable_total)?))
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn amt(value: &str) -> Amount {
        Amount::from_str(value).unwrap()
    }

    #[test]
    fn delta_zero_returns_none() {
        let delta = ReceivableDelta::try_from_gross(amt("100.00"), amt("100.00")).unwrap();
        assert!(delta.is_none());
    }

    #[test]
    fn delta_positive_is_increase() {
        let delta = ReceivableDelta::try_from_gross(amt("150.00"), amt("100.00")).unwrap().unwrap();
        assert_eq!(delta.direction(), EntryDirection::Increase);
        assert_eq!(delta.absolute_amount(), amt("50.00"));
    }

    #[test]
    fn delta_negative_is_decrease() {
        let delta = ReceivableDelta::try_from_gross(amt("80.00"), amt("100.00")).unwrap().unwrap();
        assert_eq!(delta.direction(), EntryDirection::Decrease);
        assert_eq!(delta.absolute_amount(), amt("20.00"));
    }

    #[test]
    fn delta_small_precision_boundary() {
        let delta = ReceivableDelta::try_from_gross(amt("100.01"), amt("100.00")).unwrap().unwrap();
        assert_eq!(delta.absolute_amount(), amt("0.01"));
        assert_eq!(delta.direction(), EntryDirection::Increase);
    }

    #[test]
    fn delta_negative_small_precision() {
        let delta = ReceivableDelta::try_from_gross(amt("99.99"), amt("100.00")).unwrap().unwrap();
        assert_eq!(delta.absolute_amount(), amt("0.01"));
        assert_eq!(delta.direction(), EntryDirection::Decrease);
    }

    #[test]
    fn delta_zero_with_large_amounts() {
        let delta = ReceivableDelta::try_from_gross(amt("99999999.99"), amt("99999999.99")).unwrap();
        assert!(delta.is_none());
    }

    #[test]
    fn sales_change_delta_is_applied_to_each_current_total() {
        let mut account = make_account(AccountReviewStatus::Reviewed);
        account.apply_sales_return_reduction(amt("30.00"), "return-clerk").unwrap();
        let delta = ReceivableDelta::try_from_gross(amt("120.00"), amt("100.00")).unwrap().unwrap();

        account.apply_sales_change_delta(delta, "admin-2").unwrap();

        assert_eq!(account.gross_total, amt("90.00"));
        assert_eq!(account.invoiceable_total, amt("90.00"));
        assert_eq!(account.review_status, AccountReviewStatus::NotApplicable);
    }

    #[test]
    fn sales_change_delta_rejects_negative_net_total() {
        let mut account = make_account(AccountReviewStatus::NotApplicable);
        account.apply_sales_return_reduction(amt("80.00"), "return-clerk").unwrap();
        let delta = ReceivableDelta::try_from_gross(amt("70.00"), amt("100.00")).unwrap().unwrap();

        assert!(account.apply_sales_change_delta(delta, "admin-2").is_err());
        assert_eq!(account.gross_total, amt("20.00"));
        assert_eq!(account.invoiceable_total, amt("20.00"));
    }

    fn make_account(status: AccountReviewStatus) -> ReceivableAccount {
        use erp_core::common::time::Instant;
        use erp_core::ids::{
            CustomerAccountId, PartyId, ReceivableAccountId, SalesOrderId, SalesOrderRevisionId,
        };
        let reviewed =
            if status == AccountReviewStatus::Reviewed { Some("reviewer-1".to_string()) } else { None };
        let reviewed_at = if status == AccountReviewStatus::Reviewed {
            Some(Instant::from_unix_secs(1_700_000_000))
        } else {
            None
        };
        let evidence =
            if status == AccountReviewStatus::Reviewed { Some("evid-1".to_string()) } else { None };
        ReceivableAccount::new(
            ReceivableAccountId::new("ra-1"),
            crate::entity::receivable::ReceivableAccountData {
                sales_order_id: SalesOrderId::new("so-1"),
                account_seq: 1,
                customer_id: CustomerAccountId::new("cust-1"),
                counterparty_party_id: PartyId::new("party-1"),
                source_sales_order_revision_id: SalesOrderRevisionId::new("so-1-r1"),
                review_status: status,
                reviewed_by: reviewed,
                reviewed_at,
                review_evidence_reference: evidence,
                gross_total: amt("100.00"),
                settled_total: amt("0.00"),
                invoiceable_total: amt("100.00"),
                invoiced_total: amt("0.00"),
            },
            "admin-1",
        )
        .unwrap()
    }
}
