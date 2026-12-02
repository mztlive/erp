//! 附件开票按批准额度登记；不虚构票面号码、日期及税额。
use entity_core::BaseModel;
use erp_core::common::stable::StableBase;
use erp_core::common::time::BusinessDate;
use erp_core::ids::{InvoiceId, PartyId, ReceivableAccountId, SalesInvoiceAllocationId};
use erp_core::money::Amount;
use erp_core::validation::normalize_optional_text;
use erp_core::{Error, Result};

use super::invoice::INVOICE_NO_MAX_LEN;
use super::{
    AccountingDirection, AllocationAction, Invoice, InvoiceDirection, InvoiceKind, InvoiceStatus,
    SalesInvoiceAllocation,
};

impl Invoice {
    /// 按批准额度创建附件登记记录。
    /// 结果：票面字段为空的销项蓝票草稿；规范化键仅用于内部唯一性。
    /// 金额非正时拒绝。
    ///
    /// 输入约定：身份、批准申请主体、剩余批准金额和登记人。
    pub fn from_evidence(id: InvoiceId, party_id: PartyId, amount: Amount, actor: &str) -> Result<Self> {
        if amount <= Amount::zero() {
            return Err(Error::from(
                crate::error::messages::receivable::FROM_EVIDENCE_INVOICING_AMOUNT_INVALID,
            ));
        }
        Ok(Self {
            normalized_no: format!("attachment:{id}"),
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(InvoiceStatus::Draft, actor),
            invoice_direction: InvoiceDirection::Sales,
            invoice_kind: InvoiceKind::Blue,
            accounting_direction: AccountingDirection::Increase,
            party_id,
            invoice_code: None,
            invoice_no: None,
            normalized_code: None,
            invoice_date: None,
            gross_amount: amount,
            net_amount: None,
            tax_amount: None,
            rounding_adjustment_amount: Amount::zero(),
            rounding_reason: None,
            original_invoice_id: None,
            sales_invoice_request_id: None,
        })
    }

    /// 读取真实票面税额拆分，禁止将附件登记的未知税额当成零。
    /// 结果：已采集的不含税金额及税额。
    /// 失败条件：附件登记缺少税额时拒绝需要票面税额的操作。
    ///
    /// 输入约定：当前发票。
    pub fn tax_breakdown(&self) -> Result<(Amount, Amount)> {
        self.net_amount
            .zip(self.tax_amount)
            .ok_or_else(|| Error::from(crate::error::messages::receivable::ATTACHMENT_TAX_AMOUNT_UNSUPPORTED))
    }

    /// 创建只包含批准含税金额的应收分配。
    /// 结果：单笔完整额度分配；不含税金额及税额留空。
    /// 非附件销项蓝票或金额非正时拒绝。
    ///
    /// 输入约定：新分配身份和申请绑定的应收。
    pub fn evidence_allocation(
        &self,
        id: SalesInvoiceAllocationId,
        account: ReceivableAccountId,
    ) -> Result<SalesInvoiceAllocation> {
        if self.invoice_direction != InvoiceDirection::Sales
            || self.invoice_kind != InvoiceKind::Blue
            || self.invoice_no.is_some()
            || self.net_amount.is_some()
            || self.tax_amount.is_some()
            || self.gross_amount <= Amount::zero()
        {
            return Err(Error::from(
                crate::error::messages::receivable::EVIDENCE_ALLOCATION_REQUIRES_ELIGIBLE_STATE,
            ));
        }
        Ok(SalesInvoiceAllocation {
            base: BaseModel::new(id.to_string()),
            invoice_id: self.base.id.clone().into(),
            receivable_account_id: account,
            allocation_seq: 1,
            allocation_action: AllocationAction::Apply,
            allocated_gross_amount: self.gross_amount,
            allocated_net_amount: None,
            allocated_tax_amount: None,
            reverses_allocation_id: None,
        })
    }

    /// 按原附件蓝票创建无税额拆分的销项红票草稿；若指定红票号则保留号码并做规范化去重。
    pub fn red_from_evidence(
        id: InvoiceId,
        original: &Invoice,
        red_no: Option<&str>,
        gross_amount: Amount,
        actor: &str,
    ) -> Result<Self> {
        if original.invoice_direction != InvoiceDirection::Sales {
            return Err(Error::from(crate::error::messages::receivable::INVOICE_ATTACHMENT_INVALID));
        }
        if original.invoice_kind != InvoiceKind::Blue {
            return Err(Error::from(crate::error::messages::receivable::INVOICE_KIND_INVALID));
        }
        if gross_amount <= Amount::zero() {
            return Err(Error::from(
                crate::error::messages::receivable::RED_FROM_EVIDENCE_AMOUNT_MUST_BE_POSITIVE,
            ));
        }
        let invoice_no =
            normalize_optional_text(red_no.map(ToOwned::to_owned), "红票号码", INVOICE_NO_MAX_LEN)?;
        let normalized_no =
            invoice_no.as_ref().map(|no| no.to_uppercase()).unwrap_or_else(|| format!("attachment-red:{id}"));

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(InvoiceStatus::Draft, actor),
            invoice_direction: InvoiceDirection::Sales,
            invoice_kind: InvoiceKind::Red,
            accounting_direction: AccountingDirection::Decrease,
            party_id: original.party_id.clone(),
            invoice_code: original.invoice_code.clone(),
            invoice_no,
            normalized_code: original.normalized_code.clone(),
            normalized_no,
            invoice_date: Some(BusinessDate::today()),
            gross_amount,
            net_amount: None,
            tax_amount: None,
            rounding_adjustment_amount: Amount::zero(),
            rounding_reason: None,
            original_invoice_id: Some(original.base.id.clone().into()),
            sales_invoice_request_id: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evidence_preserves_amount_without_inventing_invoice_facts() {
        let invoice = Invoice::from_evidence(
            InvoiceId::new("inv"),
            PartyId::new("party"),
            "165".parse().unwrap(),
            "actor",
        )
        .unwrap();
        let json = serde_json::to_value(&invoice).unwrap();
        for field in ["invoice_no", "invoice_date", "net_amount", "tax_amount"] {
            assert!(json[field].is_null(), "{field} 不得伪造");
        }
        let restored: Invoice = serde_json::from_value(json).unwrap();
        assert_eq!(restored, invoice);
        assert!(invoice.invoice_no.is_none());
        assert!(invoice.invoice_date.is_none());
        assert!(invoice.tax_breakdown().is_err());

        let allocation = invoice
            .evidence_allocation(
                SalesInvoiceAllocationId::new("allocation"),
                ReceivableAccountId::new("account"),
            )
            .unwrap();
        assert_eq!(allocation.allocated_gross_amount, invoice.gross_amount);
        assert!(allocation.allocated_net_amount.is_none());
        assert!(allocation.allocated_tax_amount.is_none());

        assert!(
            Invoice::from_evidence(InvoiceId::new("inv"), PartyId::new("party"), Amount::zero(), "actor")
                .is_err()
        );
        assert!(
            Invoice::from_evidence(
                InvoiceId::new("inv"),
                PartyId::new("party"),
                "-1".parse().unwrap(),
                "actor"
            )
            .is_err()
        );
    }

    #[test]
    fn red_from_evidence_preserves_none_tax_and_supports_optional_number() {
        let blue = Invoice::from_evidence(
            InvoiceId::new("blue-1"),
            PartyId::new("party-1"),
            "165.00".parse().unwrap(),
            "actor",
        )
        .unwrap();

        let red_no_num = Invoice::red_from_evidence(
            InvoiceId::new("red-1"),
            &blue,
            None,
            "65.00".parse().unwrap(),
            "actor",
        )
        .unwrap();
        assert_eq!(red_no_num.invoice_kind, InvoiceKind::Red);
        assert_eq!(red_no_num.original_invoice_id, Some(InvoiceId::new("blue-1")));
        assert_eq!(red_no_num.invoice_no, None);
        assert_eq!(red_no_num.normalized_no, "attachment-red:red-1");
        assert_eq!(red_no_num.net_amount, None);
        assert_eq!(red_no_num.tax_amount, None);

        let red_with_num = Invoice::red_from_evidence(
            InvoiceId::new("red-2"),
            &blue,
            Some("  ht-001 "),
            "100.00".parse().unwrap(),
            "actor",
        )
        .unwrap();
        assert_eq!(red_with_num.invoice_no.as_deref(), Some("ht-001"));
        assert_eq!(red_with_num.normalized_no, "HT-001");
        assert!(red_with_num.tax_breakdown().is_err());
    }
}
