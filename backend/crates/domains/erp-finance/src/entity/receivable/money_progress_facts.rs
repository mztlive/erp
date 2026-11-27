//! 按账户发布、供消费方计算进度的款项事实。

use erp_core::money::Amount;

use super::ReceivableAccount;

/// Preserve each account, including accounts whose balances are all zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceivableMoneyProgressFact {
    /// Amount not yet settled.
    pub open_total: Amount,
    /// Amount already settled.
    pub settled_total: Amount,
    /// Excess settlement awaiting a customer refund.
    pub over_settled_total: Amount,
    /// Amount remaining invoiceable.
    pub open_invoiceable_total: Amount,
    /// Amount already invoiced.
    pub invoiced_total: Amount,
    /// Excess invoicing awaiting a red invoice.
    pub over_invoiced_total: Amount,
}
impl From<&ReceivableAccount> for ReceivableMoneyProgressFact {
    fn from(account: &ReceivableAccount) -> Self {
        Self {
            open_total: account.open_total,
            settled_total: account.settled_total,
            over_settled_total: account.over_settled_total,
            open_invoiceable_total: account.open_invoiceable_total,
            invoiced_total: account.invoiced_total,
            over_invoiced_total: account.over_invoiced_total,
        }
    }
}
