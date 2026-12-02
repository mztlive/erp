//! `payable_account` 应付往来子账（数据模型 §6.9）。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::stable::StableBase;
use erp_core::ids::{PayableAccountId, PurchaseOrderId, SupplierAccountId};
use erp_core::money::Amount;
use erp_core::validation::normalize_required_text;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::payable_entry::EntryDirection;

/// 来源单据 ID 最大长度。
const DOCUMENT_ID_MAX_LEN: usize = 128;

/// 应付来源类型（数据模型 §6.9：`PURCHASE_ORDER` 或 `SUPPLIER_SETTLEMENT`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayableSourceType {
    /// 采购单。
    PurchaseOrder,
    /// 第二期供应商结算单。
    SupplierSettlement,
}

impl PayableSourceType {
    /// 为界面或响应展示提供应付来源类型的中文名称；机器筛选和存储不使用该名称。
    pub fn label(&self) -> &'static str {
        match self {
            Self::PurchaseOrder => "采购单",
            Self::SupplierSettlement => "供应商结算单",
        }
    }

    /// 将应付来源类型转成用于持久化和查询的稳定代码，与中文展示文案分开。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PurchaseOrder => "purchase_order",
            Self::SupplierSettlement => "supplier_settlement",
        }
    }
}

/// 应付子账结清状态，由已付与应付总额派生。超付款归零后才可结清。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayableAccountStatus {
    /// 未结。
    Open,
    /// 部分结清。
    PartiallySettled,
    /// 已结清。
    Settled,
    /// 超付待退。
    OverSettled,
}

impl PayableAccountStatus {
    /// 为界面或响应展示提供应付子账结清状态的中文名称；机器筛选和存储不使用该名称。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Open => "未结",
            Self::PartiallySettled => "部分结清",
            Self::Settled => "已结清",
            Self::OverSettled => "超付待退",
        }
    }

    /// 将应付子账结清状态转成用于持久化和查询的稳定代码，与中文展示文案分开。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::PartiallySettled => "partially_settled",
            Self::Settled => "settled",
            Self::OverSettled => "over_settled",
        }
    }
}

/// 应付往来子账创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PayableAccountData {
    /// 来源单据（采购单或第二期供应商结算单）。
    pub source_document_id: String,
    /// 往来供应商。
    pub supplier_id: SupplierAccountId,
    /// 来源类型。
    pub source_type: PayableSourceType,
    /// 含税应付总额。
    pub gross_total: Amount,
    /// 已核销含税总额。
    pub settled_total: Amount,
    /// 可收票含税总额。
    pub invoiceable_total: Amount,
    /// 净已收票含税总额。
    pub invoiced_total: Amount,
}

/// 非零采购变更差额，方向与正数金额共同表达增减事实。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PurchaseChangePayableDelta {
    pub(crate) direction: EntryDirection,
    pub(crate) amount: Amount,
}

impl PurchaseChangePayableDelta {
    // 按冻结基准与目标含税金额计算差额。
    // 结果：零差额返回 `None`，其余返回方向及差额绝对金额。
    // 任一版本金额为负或差额无法表示时返回错误。
    //
    // 输入约定：
    // - `base_gross`：冻结基准版本金额
    // - `new_gross`：本次目标版本金额
    pub(crate) fn between(base_gross: Amount, new_gross: Amount) -> Result<Option<Self>> {
        if base_gross < Amount::zero() || new_gross < Amount::zero() {
            return Err(Error::from(crate::error::messages::payable::PROCUREMENT_REVISION_DISALLOWED));
        }
        let difference = new_gross.to_decimal() - base_gross.to_decimal();
        if difference.is_zero() {
            return Ok(None);
        }
        let direction =
            if difference.is_sign_positive() { EntryDirection::Increase } else { EntryDirection::Decrease };
        Ok(Some(Self { direction, amount: Amount::try_from(difference.abs())? }))
    }

    fn apply_to(self, current: Amount) -> Result<Amount> {
        let total = match self.direction {
            EntryDirection::Increase => current.to_decimal().checked_add(self.amount.to_decimal()),
            EntryDirection::Decrease => current.to_decimal().checked_sub(self.amount.to_decimal()),
        }
        .ok_or_else(|| Error::from(crate::error::messages::payable::PROCUREMENT_PAYABLE_CHANGED))?;
        Amount::try_from(total)
    }
}

/// 应付往来子账实体（稳定主表，数据模型 §6.9）。
///
/// `(source_type, source_document_id)` 唯一；开放余额和超额余额均为非负派生值。
/// `StableBase` 是 P0 冻结基元且未派生 `PartialEq`，因此本实体手工实现
/// `PartialEq`/`Eq`（全字段语义相等）。
#[derive(Debug, Serialize, Deserialize, Clone, Entity)]
pub struct PayableAccount {
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub stable: StableBase<PayableAccountStatus>,
    /// 来源单据 ID。
    pub source_document_id: String,
    /// 往来供应商。
    pub supplier_id: SupplierAccountId,
    /// 来源类型。
    pub source_type: PayableSourceType,
    /// 含税应付总额。
    pub gross_total: Amount,
    /// 已核销含税总额。
    pub settled_total: Amount,
    /// 剩余开放含税余额（`max(gross_total - settled_total, 0)`）。
    pub open_total: Amount,
    /// 超付含税余额（`max(settled_total - gross_total, 0)`）。
    #[serde(default = "Amount::zero")]
    pub over_settled_total: Amount,
    /// 审批中及批准未付申请占用；与付款核销写入共享本账户事务保护。
    pub payment_request_reserved_total: Amount,
    /// 正式采购来源我方结算主体；API 结算来源不适用。
    pub settlement_party_id: Option<String>,
    pub settlement_party_name: Option<String>,
    /// 最新生效的正式采购版本；不能用提交身份或当前草稿替代。
    pub purchase_revision_id: Option<String>,
    /// 可收票含税总额。
    pub invoiceable_total: Amount,
    /// 净已收票含税总额。
    pub invoiced_total: Amount,
    /// 剩余可收票含税额度（`max(invoiceable_total - invoiced_total, 0)`）。
    pub open_invoiceable_total: Amount,
    /// 超收票含税余额（`max(invoiced_total - invoiceable_total, 0)`）。
    #[serde(default = "Amount::zero")]
    pub over_invoiced_total: Amount,
}

impl PartialEq for PayableAccount {
    // 比较两份应付子账是否完全一致，业务字段和持久化元数据都参与比较。
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.stable.status == other.stable.status
            && self.stable.current_revision_id == other.stable.current_revision_id
            && self.stable.created_by == other.stable.created_by
            && self.stable.updated_by == other.stable.updated_by
            && self.source_document_id == other.source_document_id
            && self.supplier_id == other.supplier_id
            && self.source_type == other.source_type
            && self.gross_total == other.gross_total
            && self.settled_total == other.settled_total
            && self.open_total == other.open_total
            && self.over_settled_total == other.over_settled_total
            && self.payment_request_reserved_total == other.payment_request_reserved_total
            && self.settlement_party_id == other.settlement_party_id
            && self.settlement_party_name == other.settlement_party_name
            && self.purchase_revision_id == other.purchase_revision_id
            && self.invoiceable_total == other.invoiceable_total
            && self.invoiced_total == other.invoiced_total
            && self.open_invoiceable_total == other.open_invoiceable_total
            && self.over_invoiced_total == other.over_invoiced_total
    }
}

impl Eq for PayableAccount {}

impl PayableAccount {
    /// 确认采购或结算应付时建立往来子账，按金额派生可核销及可收票额度。
    ///
    /// 完成来源单据 ID 的 trim/非空/长度校验、金额非负与上限校验，并派生
    /// `open_total`、`open_invoiceable_total` 与 `status`。
    /// 返回新建的子账实体。
    /// 当来源单据 ID 为空/超长或金额为负/已核销/已收票超过对应总额时返回错误。
    ///
    /// 输入约定：
    /// - `id`：实体主键（`erp_core::ids::PayableAccountId`）
    /// - `created_by`：创建人（账号或系统身份）
    pub fn new(
        id: PayableAccountId,
        data: PayableAccountData,
        created_by: impl Into<String>,
    ) -> Result<Self> {
        let source_document_id = normalize_required_text(
            data.source_document_id,
            crate::error::messages::shared::NORMALIZE_SOURCE_REQUIRED,
            DOCUMENT_ID_MAX_LEN,
            crate::error::messages::shared::SOURCE_NUMBER_TOO_LONG,
        )?;
        ensure_non_negative_totals(
            data.gross_total,
            data.settled_total,
            data.invoiceable_total,
            data.invoiced_total,
        )?;
        ensure_progress_bounds(
            data.settled_total,
            data.gross_total,
            data.invoiced_total,
            data.invoiceable_total,
        )?;
        let open_total = data.gross_total.checked_sub(data.settled_total);
        let status = derive_status(open_total, data.settled_total, Amount::zero());

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(status, created_by),
            source_document_id,
            supplier_id: data.supplier_id,
            source_type: data.source_type,
            gross_total: data.gross_total,
            settled_total: data.settled_total,
            open_total,
            over_settled_total: Amount::zero(),
            payment_request_reserved_total: Amount::zero(),
            settlement_party_id: None,
            settlement_party_name: None,
            purchase_revision_id: None,
            invoiceable_total: data.invoiceable_total,
            invoiced_total: data.invoiced_total,
            open_invoiceable_total: data.invoiceable_total.checked_sub(data.invoiced_total),
            over_invoiced_total: Amount::zero(),
        })
    }

    /// 过账后同步汇总并派生状态。
    ///
    /// 已有超付或超收票可保持或回冲。新增进度须遵守应付及可收票总额。
    ///
    /// 输入约定：
    /// - `settled_total`：重算后的已核销含税总额
    /// - `invoiced_total`：重算后的净已收票含税总额
    pub fn sync_totals(
        &mut self,
        settled_total: Amount,
        invoiced_total: Amount,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        ensure_progress_bounds(
            settled_total,
            self.gross_total.max(self.settled_total),
            invoiced_total,
            self.invoiceable_total.max(self.invoiced_total),
        )?;
        self.recompute_totals_allowing_over(
            self.gross_total,
            settled_total,
            self.invoiceable_total,
            invoiced_total,
            updated_by,
        )
    }

    /// 以冻结基准与目标版本的差额预检采购改单，减额后仍须覆盖付款、收票和付款申请占用。
    pub fn ensure_purchase_change_amount(&self, base_gross: Amount, new_gross: Amount) -> Result<()> {
        self.purchase_change_targets(base_gross, new_gross)?;
        Ok(())
    }

    pub(crate) fn apply_purchase_change(
        &mut self,
        purchase_order_id: &PurchaseOrderId,
        supplier_id: &SupplierAccountId,
        base_gross: Amount,
        new_gross: Amount,
    ) -> Result<()> {
        if self.source_type != PayableSourceType::PurchaseOrder
            || self.source_document_id != purchase_order_id.as_ref()
            || &self.supplier_id != supplier_id
        {
            return Err(Error::from(
                crate::error::messages::payable::PROCUREMENT_PAYABLE_SOURCE_CHANGED_MISMATCH,
            ));
        }
        let (gross_total, invoiceable_total) = self.purchase_change_targets(base_gross, new_gross)?;
        self.recompute_totals_allowing_over(
            gross_total,
            self.settled_total,
            invoiceable_total,
            self.invoiced_total,
            "system",
        )
    }

    fn purchase_change_targets(&self, base_gross: Amount, new_gross: Amount) -> Result<(Amount, Amount)> {
        let Some(delta) = PurchaseChangePayableDelta::between(base_gross, new_gross)? else {
            return Ok((self.gross_total, self.invoiceable_total));
        };
        let gross_total = delta.apply_to(self.gross_total)?;
        let invoiceable_total = delta.apply_to(self.invoiceable_total)?;
        if gross_total < Amount::zero() || invoiceable_total < Amount::zero() {
            return Err(Error::from(crate::error::messages::payable::PROCUREMENT_PAYABLE_CHANGED_DISALLOWED));
        }

        if delta.direction == EntryDirection::Decrease {
            if gross_total < self.settled_total {
                return Err(Error::from(crate::error::formatting::payable!(
                    payable_payment_invalid,
                    self.settled_total,
                    gross_total = gross_total
                )));
            }
            if invoiceable_total < self.invoiced_total {
                return Err(Error::from(crate::error::formatting::payable!(
                    invoiceable_total_invoiced_total_invalid,
                    self.invoiced_total,
                    invoiceable_total = invoiceable_total
                )));
            }
            self.ensure_payment_reservation_covered(gross_total)?;
        }
        Ok((gross_total, invoiceable_total))
    }

    /// 将已确认采购退货从应付和可收票总额中冲减，保留付款与收票的净发生额。
    pub(crate) fn apply_purchase_return_reduction(&mut self, amount: Amount, updated_by: &str) -> Result<()> {
        if amount <= Amount::zero() {
            return Err(Error::from(crate::error::messages::payable::APPLY_PURCHASE_RETURN_REDUCTION_PURCHASE_RETURN_AMOUNT_MUST_BE_POSITIVE));
        }
        if amount > self.gross_total || amount > self.invoiceable_total {
            return Err(Error::from(crate::error::messages::payable::PURCHASE_RETURN_AMOUNT_DISALLOWED));
        }
        let gross_total = self.gross_total.checked_sub(amount);
        self.ensure_payment_reservation_covered(gross_total)?;
        self.recompute_totals_allowing_over(
            gross_total,
            self.settled_total,
            self.invoiceable_total.checked_sub(amount),
            self.invoiced_total,
            updated_by,
        )
    }

    fn ensure_payment_reservation_covered(&self, gross_total: Amount) -> Result<()> {
        let open_total = gross_total.checked_sub(self.settled_total).max(Amount::zero());
        if open_total < self.payment_request_reserved_total {
            return Err(Error::from(crate::error::messages::payable::PAYMENT_RESERVATION_INVALID));
        }
        Ok(())
    }

    fn recompute_totals_allowing_over(
        &mut self,
        gross_total: Amount,
        settled_total: Amount,
        invoiceable_total: Amount,
        invoiced_total: Amount,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        ensure_non_negative_totals(gross_total, settled_total, invoiceable_total, invoiced_total)?;
        self.gross_total = gross_total;
        self.settled_total = settled_total;
        self.invoiceable_total = invoiceable_total;
        self.invoiced_total = invoiced_total;
        self.open_total = gross_total.checked_sub(settled_total).max(Amount::zero());
        self.over_settled_total = settled_total.checked_sub(gross_total).max(Amount::zero());
        self.open_invoiceable_total = invoiceable_total.checked_sub(invoiced_total).max(Amount::zero());
        self.over_invoiced_total = invoiced_total.checked_sub(invoiceable_total).max(Amount::zero());
        self.stable.status = derive_status(self.open_total, settled_total, self.over_settled_total);
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 判断应付子账的未付余额和超付余额是否都已归零。
    pub fn is_settled(&self) -> bool {
        self.stable.status() == PayableAccountStatus::Settled
    }
}

fn ensure_non_negative_totals(
    gross_total: Amount,
    settled_total: Amount,
    invoiceable_total: Amount,
    invoiced_total: Amount,
) -> Result<()> {
    if [gross_total, settled_total, invoiceable_total, invoiced_total]
        .into_iter()
        .any(|amount| amount < Amount::zero())
    {
        return Err(Error::from(crate::error::messages::shared::TOTAL_AMOUNT_DISALLOWED));
    }
    Ok(())
}

fn ensure_progress_bounds(
    settled_total: Amount,
    settled_limit: Amount,
    invoiced_total: Amount,
    invoiced_limit: Amount,
) -> Result<()> {
    if settled_total > settled_limit {
        return Err(Error::from(crate::error::messages::payable::WRITE_OFF_PAYABLE_DISALLOWED));
    }
    if invoiced_total > invoiced_limit {
        return Err(Error::from(crate::error::messages::payable::AMOUNT_DISALLOWED));
    }
    Ok(())
}

fn derive_status(
    open_total: Amount,
    settled_total: Amount,
    over_settled_total: Amount,
) -> PayableAccountStatus {
    if over_settled_total > Amount::zero() {
        PayableAccountStatus::OverSettled
    } else if open_total == Amount::zero() {
        PayableAccountStatus::Settled
    } else if settled_total == Amount::zero() {
        PayableAccountStatus::Open
    } else {
        PayableAccountStatus::PartiallySettled
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::money::Amount;

    use super::*;

    fn amount(value: &str) -> Amount {
        Amount::from_str(value).unwrap()
    }

    fn data() -> PayableAccountData {
        PayableAccountData {
            source_document_id: " PO-2026-001 ".to_string(),
            supplier_id: SupplierAccountId::new("sup-1"),
            source_type: PayableSourceType::PurchaseOrder,
            gross_total: Amount::from_str("1000.00").unwrap(),
            settled_total: Amount::from_str("0.00").unwrap(),
            invoiceable_total: Amount::from_str("1000.00").unwrap(),
            invoiced_total: Amount::from_str("0.00").unwrap(),
        }
    }

    fn account_with_progress(settled: &str, invoiced: &str) -> PayableAccount {
        PayableAccount::new(
            PayableAccountId::new("pa-1"),
            PayableAccountData { settled_total: amount(settled), invoiced_total: amount(invoiced), ..data() },
            "admin",
        )
        .unwrap()
    }

    #[test]
    fn new_trims_and_derives_open_totals() {
        let account = PayableAccount::new(PayableAccountId::new("pa-1"), data(), "admin-1").unwrap();

        assert_eq!(account.source_document_id, "PO-2026-001");
        assert_eq!(account.open_total, Amount::from_str("1000.00").unwrap());
        assert_eq!(account.open_invoiceable_total, Amount::from_str("1000.00").unwrap());
        assert_eq!(account.stable.status(), PayableAccountStatus::Open);
    }

    #[test]
    fn new_rejects_blank_source_and_invalid_totals() {
        let blank = PayableAccountData { source_document_id: "   ".to_string(), ..data() };
        assert!(PayableAccount::new(PayableAccountId::new("pa-2"), blank, "admin").is_err());

        let overlong = PayableAccountData { source_document_id: "x".repeat(129), ..data() };
        assert!(PayableAccount::new(PayableAccountId::new("pa-3"), overlong, "admin").is_err());

        let over_settled =
            PayableAccountData { settled_total: Amount::from_str("1001.00").unwrap(), ..data() };
        assert!(PayableAccount::new(PayableAccountId::new("pa-4"), over_settled, "admin").is_err());

        let negative = PayableAccountData { invoiced_total: Amount::from_str("-1.00").unwrap(), ..data() };
        assert!(PayableAccount::new(PayableAccountId::new("pa-5"), negative, "admin").is_err());
    }

    // 回归检查：改后金额不得低于已付款和已收票金额，等于时允许。
    #[test]
    fn purchase_change_amount_must_cover_paid_and_invoiced() {
        let account = account_with_progress("300", "500");

        account.ensure_purchase_change_amount(amount("1000"), amount("500")).unwrap();
        let paid = account.ensure_purchase_change_amount(amount("1000"), amount("299.99")).unwrap_err();
        assert!(paid.to_string().contains("供应商退款"));
        let invoiced = account.ensure_purchase_change_amount(amount("1000"), amount("499.99")).unwrap_err();
        assert!(invoiced.to_string().contains("红票"));
    }

    #[test]
    fn sync_totals_recomputes_balance_and_status() {
        let mut account = PayableAccount::new(PayableAccountId::new("pa-1"), data(), "admin-1").unwrap();

        account
            .sync_totals(Amount::from_str("400.00").unwrap(), Amount::from_str("1000.00").unwrap(), "system")
            .unwrap();
        assert_eq!(account.stable.status(), PayableAccountStatus::PartiallySettled);
        assert_eq!(account.open_total, Amount::from_str("600.00").unwrap());
        assert_eq!(account.open_invoiceable_total, Amount::from_str("0.00").unwrap());

        account
            .sync_totals(Amount::from_str("1000.00").unwrap(), Amount::from_str("1000.00").unwrap(), "system")
            .unwrap();
        assert!(account.is_settled());

        assert!(
            account
                .sync_totals(
                    Amount::from_str("1001.00").unwrap(),
                    Amount::from_str("0.00").unwrap(),
                    "system",
                )
                .is_err()
        );
    }

    // 回归检查：所有采购变更校验失败必须发生在账户字段修改之前。
    #[test]
    fn purchase_change_guard_failures_leave_original_account_unchanged() {
        let mut original = account_with_progress("400", "500");
        original.payment_request_reserved_total = amount("200");
        for (order, supplier, base, target, expected) in [
            ("other-po", "sup-1", "1000", "1100", "采购变更应付来源或供应商不一致"),
            ("PO-2026-001", "other-supplier", "1000", "1100", "采购变更应付来源或供应商不一致"),
            ("PO-2026-001", "sup-1", "1000", "399.99", "供应商退款"),
            ("PO-2026-001", "sup-1", "1000", "499.99", "进项红票"),
            ("PO-2026-001", "sup-1", "1000", "599.99", "在途付款申请占用"),
        ] {
            let mut candidate = original.clone();
            let error = candidate
                .apply_purchase_change(
                    &PurchaseOrderId::new(order),
                    &SupplierAccountId::new(supplier),
                    Amount::from_str(base).unwrap(),
                    Amount::from_str(target).unwrap(),
                )
                .unwrap_err();
            assert!(error.to_string().contains(expected));
            assert_eq!(candidate, original);
        }
    }

    #[test]
    fn return_reduction_derives_open_partial_settled_and_over_settled_accounts() {
        for (settled, invoiced, status, open, over_settled, over_invoiced) in [
            ("0", "0", PayableAccountStatus::Open, "800", "0", "0"),
            ("500", "500", PayableAccountStatus::PartiallySettled, "300", "0", "0"),
            ("800", "800", PayableAccountStatus::Settled, "0", "0", "0"),
            ("1000", "1000", PayableAccountStatus::OverSettled, "0", "200", "200"),
            ("800", "900", PayableAccountStatus::Settled, "0", "0", "100"),
        ] {
            let mut account = account_with_progress(settled, invoiced);
            account.apply_purchase_return_reduction(amount("200"), "buyer").unwrap();
            assert_eq!(account.gross_total, amount("800"));
            assert_eq!(account.invoiceable_total, amount("800"));
            assert_eq!(account.settled_total, amount(settled));
            assert_eq!(account.invoiced_total, amount(invoiced));
            assert_eq!(account.open_total, amount(open));
            assert_eq!(account.over_settled_total, amount(over_settled));
            assert_eq!(
                account.open_invoiceable_total,
                amount("800").checked_sub(amount(invoiced)).max(Amount::zero())
            );
            assert_eq!(account.over_invoiced_total, amount(over_invoiced));
            assert_eq!(account.stable.status(), status);
            assert_eq!(account.is_settled(), status == PayableAccountStatus::Settled);
            assert_eq!(account.stable.updated_by, "buyer");
        }
    }

    #[test]
    fn return_reduction_leaves_account_untouched_when_it_would_break_caps_or_reservation() {
        let mut account = PayableAccount::new(
            PayableAccountId::new("pa-1"),
            PayableAccountData { invoiceable_total: amount("900"), settled_total: amount("600"), ..data() },
            "buyer",
        )
        .unwrap();
        account.payment_request_reserved_total = amount("250");
        let original = account.clone();
        for (reduction, message) in [
            ("0", "金额必须大于零"),
            ("-1", "金额必须大于零"),
            ("901", "不得超过应付总额或可收票总额"),
            ("150.01", "在途付款申请占用"),
        ] {
            let error = account.apply_purchase_return_reduction(amount(reduction), "buyer").unwrap_err();
            assert!(error.to_string().contains(message));
            assert_eq!(account, original);
        }
        account.apply_purchase_return_reduction(amount("150"), "buyer").unwrap();
        assert_eq!(account.open_total, account.payment_request_reserved_total);
    }

    #[test]
    fn refund_and_red_invoice_recompute_without_blocking_the_other_overage() {
        let mut account = account_with_progress("1000", "1000");
        account.apply_purchase_return_reduction(amount("200"), "buyer").unwrap();

        account.sync_totals(amount("900"), amount("1000"), "finance").unwrap();
        assert_eq!(account.over_settled_total, amount("100"));
        assert_eq!(account.over_invoiced_total, amount("200"));
        assert_eq!(account.open_total, Amount::zero());
        assert!(account.sync_totals(amount("901"), amount("1000"), "finance").is_err());

        account.sync_totals(amount("900"), amount("800"), "finance").unwrap();
        assert_eq!(account.over_invoiced_total, Amount::zero());
        assert_eq!(account.open_invoiceable_total, Amount::zero());
        assert!(account.sync_totals(amount("900"), amount("801"), "finance").is_err());

        account.sync_totals(amount("800"), amount("800"), "finance").unwrap();
        assert!(account.is_settled());
        assert_eq!(account.over_settled_total, Amount::zero());
        account.sync_totals(amount("790"), amount("790"), "finance").unwrap();
        assert_eq!(account.open_total, amount("10"));
        assert_eq!(account.open_invoiceable_total, amount("10"));
    }

    #[test]
    fn preflight_uses_net_totals_and_the_same_reservation_threshold_as_posting() {
        let mut account = account_with_progress("500", "600");
        account.apply_purchase_return_reduction(amount("200"), "buyer").unwrap();
        account.payment_request_reserved_total = amount("150");
        assert!(account.ensure_purchase_change_amount(amount("1000"), amount("949.99")).is_ok());
        assert!(account.ensure_purchase_change_amount(amount("1000"), amount("849.99")).is_err());
        account.ensure_purchase_change_amount(amount("1000"), amount("850")).unwrap();
        account
            .apply_purchase_change(
                &PurchaseOrderId::new("PO-2026-001"),
                &SupplierAccountId::new("sup-1"),
                amount("1000"),
                amount("850"),
            )
            .unwrap();
        assert_eq!(account.gross_total, amount("650"));
        assert_eq!(account.invoiceable_total, amount("650"));
        assert_eq!(account.open_total, amount("150"));
    }

    #[test]
    fn enums_serialize_with_stable_codes_and_labels() {
        assert_eq!(
            serde_json::to_string(&PayableSourceType::SupplierSettlement).unwrap(),
            "\"supplier_settlement\""
        );
        assert_eq!(
            serde_json::to_string(&PayableAccountStatus::PartiallySettled).unwrap(),
            "\"partially_settled\""
        );
        assert_eq!(PayableSourceType::PurchaseOrder.label(), "采购单");
        assert_eq!(PayableAccountStatus::Settled.label(), "已结清");
        assert_eq!(PayableAccountStatus::OverSettled.label(), "超付待退");
        assert_eq!(PayableAccountStatus::OverSettled.as_str(), "over_settled");
        assert_eq!(PayableSourceType::SupplierSettlement.as_str(), "supplier_settlement");
    }
}
