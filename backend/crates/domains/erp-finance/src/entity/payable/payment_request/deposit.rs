//! 预存款和普通付款共用的逐申请执行额度锁。

use erp_core::money::Amount;
use erp_core::{Error, Result};

use super::types::{positive, required, sum};
use super::{
    PaymentRequestAllocation, PaymentRequestDepositReservation, PaymentRequestExecutionMethod,
    PurchasePaymentRequest, PurchasePaymentRequestStatus,
};
use crate::entity::supplier_deposit::{DepositAccountIdentity, DepositReservationBasis};
use crate::{Error as FinanceError, Result as FinanceResult};

impl PurchasePaymentRequest {
    // 预存款执行前核对占用与原批准主体、提交版本及采购修订，禁止把已批额度转给不同账户或来源。
    // 结果：冻结依据与当前申请一致时成功；已付申请仍可核验原执行。
    // 失败条件：账户依据缺失、申请关闭或冻结归属变化时保留原分类与首错。
    //
    // 输入约定：
    // - `account_id` / `identity`：当前资金账户及真实归属。
    // - `basis`：原执行组冻结的付款与采购依据。
    pub(crate) fn ensure_deposit_reservation(
        &self,
        account_id: &str,
        identity: &DepositAccountIdentity,
        basis: &DepositReservationBasis,
    ) -> FinanceResult<()> {
        let frozen_account = self.require_deposit_account(account_id)?;
        if &frozen_account.identity != identity {
            return Err(FinanceError::BusinessLogicError(
                crate::error::messages::payable::ACCOUNT_MISMATCH.into(),
            ));
        }

        if !matches!(
            self.status,
            PurchasePaymentRequestStatus::Approved
                | PurchasePaymentRequestStatus::PartiallyPaid
                | PurchasePaymentRequestStatus::Paid
        ) {
            return Err(FinanceError::BusinessLogicError(
                crate::error::messages::payable::ENSURE_DEPOSIT_RESERVATION_PAYMENT_CLOSE_ALREADY_CLOSED
                    .into(),
            ));
        }
        if self.supplier_id != identity.supplier_id
            || self.payer_party_id != identity.payer_party_id
            || self.submission_version != basis.payment_request_version
        {
            return Err(FinanceError::BusinessLogicError(
                crate::error::messages::payable::PAYMENT_SUPPLIER_APPROVAL_MISMATCH.into(),
            ));
        }

        let line =
            self.lines.iter().find(|line| line.payable_account_id == basis.payable_account_id).ok_or_else(
                || {
                    FinanceError::BusinessLogicError(
                        crate::error::messages::payable::PROCUREMENT_PAYMENT_BLOCKED.into(),
                    )
                },
            )?;
        if line.purchase_order_id != basis.purchase_order_id
            || line.purchase_revision_id != basis.purchase_revision_id
        {
            return Err(FinanceError::BusinessLogicError(
                crate::error::messages::payable::PROCUREMENT_SOURCE_MISMATCH.into(),
            ));
        }
        Ok(())
    }

    /// 准备银行付款、留抵或新预存款占用时，从逐采购剩余额度中扣除已有预存款占用，得出可执行金额。
    /// 返回银行、留抵及新占用共同适用的可执行额度。
    /// 不在申请内、投影异常或金额溢出时拒绝。
    ///
    /// 输入约定：
    /// - `account_id`：原申请采购应付身份。
    pub fn available_to_execute(&self, account_id: &str) -> Result<Amount> {
        let line = self.lines.iter().find(|line| line.payable_account_id == account_id).ok_or_else(|| {
            Error::from(crate::error::messages::payable::PROCUREMENT_PAYABLE_PAYMENT_INVALID)
        })?;
        let locked = sum(self
            .deposit_reservations
            .values()
            .filter(|item| item.payable_account_id == account_id)
            .map(|item| item.amount))?;
        if locked > line.remaining() {
            return Err(Error::from(crate::error::messages::payable::RESERVATION_PAYMENT_EXCEEDED));
        }
        Ok(line.remaining().checked_sub(locked))
    }

    /// 已批准通过预存款执行时锁定指定采购的全额预算，登记独立占用但不增加已付款。
    /// 结果：成功增加专属占用，净已付不变。
    /// 未批准、版本漂移、重复占用或不足时拒绝。
    ///
    /// 输入约定：
    /// - `reservation_id`：稳定资金占用身份。
    /// - `account_id`：原申请采购应付。
    /// - `version`：冻结审批提交版本。
    /// - `amount`：全额预算。
    pub fn reserve_deposit(
        &mut self,
        reservation_id: &str,
        account_id: &str,
        version: u32,
        amount: Amount,
    ) -> Result<()> {
        if !matches!(self.data.execution_method, PaymentRequestExecutionMethod::SupplierDeposit { .. }) {
            return Err(Error::from(crate::error::messages::payable::RESERVE_DEPOSIT_PAYMENT_INVALID));
        }
        positive(amount)?;
        required(reservation_id.into(), "预存款占用", 256)?;
        if !matches!(
            self.status,
            PurchasePaymentRequestStatus::Approved | PurchasePaymentRequestStatus::PartiallyPaid
        ) || self.submission_version != version
            || self.deposit_reservations.contains_key(reservation_id)
        {
            return Err(Error::from(crate::error::messages::payable::PAYMENT_APPROVAL_CHANGED));
        }
        if amount > self.available_to_execute(account_id)? {
            return Err(Error::from(crate::error::messages::payable::PAYMENT_INVALID));
        }

        self.deposit_reservations.insert(
            reservation_id.into(),
            PaymentRequestDepositReservation { payable_account_id: account_id.into(), amount },
        );
        Ok(())
    }

    /// 处理确认可解除风险的预存款执行时释放原占用额度，不把释放误计为已付款。
    /// 结果：该金额可再次经正式执行使用。
    /// 身份缺失、非正或超出原占用时拒绝。
    ///
    /// 输入约定：
    /// - `reservation_id`：原资金占用身份。
    /// - `amount`：经资金服务证明可释放的金额。
    pub fn release_deposit(&mut self, reservation_id: &str, amount: Amount) -> Result<()> {
        positive(amount)?;
        let item = self
            .deposit_reservations
            .get_mut(reservation_id)
            .ok_or_else(|| Error::from(crate::error::messages::payable::PAYMENT_RESERVATION_MISSING))?;
        if amount > item.amount {
            return Err(Error::from(crate::error::messages::payable::AMOUNT_RESERVATION_EXCEEDED));
        }
        let remaining = item.amount.checked_sub(amount);
        if remaining == Amount::zero() {
            self.deposit_reservations.remove(reservation_id);
        } else {
            item.amount = remaining;
        }
        Ok(())
    }

    /// 真实扣款核销时，将对应逐采购额度从原占用计入正式已付，而不重新申请批准额度。
    /// 结果：原占用同额减少、净已付增加，调用方须原子写入核销。
    /// 失败条件：原占用不足或申请失效时拒绝，内存实体保持原值。
    ///
    /// 输入约定：
    /// - `reservation_id`：原执行组占用。
    /// - `amount`：与本次正式核销完全相同的金额。
    pub fn settle_deposit(&mut self, reservation_id: &str, amount: Amount) -> Result<()> {
        if !matches!(self.data.execution_method, PaymentRequestExecutionMethod::SupplierDeposit { .. }) {
            return Err(Error::from(crate::error::messages::payable::RESERVE_DEPOSIT_PAYMENT_INVALID));
        }
        let item = self
            .deposit_reservations
            .get(reservation_id)
            .ok_or_else(|| Error::from(crate::error::messages::payable::PAYMENT_RESERVATION_MISSING))?
            .clone();

        let mut candidate = self.clone();
        candidate.release_deposit(reservation_id, amount)?;
        candidate.record_authorized_payment(&[PaymentRequestAllocation {
            payable_account_id: item.payable_account_id,
            amount,
        }])?;

        *self = candidate;
        Ok(())
    }
}
