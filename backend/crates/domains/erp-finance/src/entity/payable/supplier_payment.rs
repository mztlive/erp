//! `supplier_payment` 供应商付款事实（数据模型 §6.9、无独立审批的付款执行合同）。

use std::collections::HashSet;

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::state::{DocumentState, ensure_transition};
use erp_core::common::time::Instant;
use erp_core::ids::{FileAssetId, PartyBankAccountId, PayableEntryId, SupplierAccountId, SupplierPaymentId};
use erp_core::money::Amount;
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::PaymentRequestAllocation;

/// 付款单号最大长度。
const PAYMENT_NO_MAX_LEN: usize = 64;
/// 银行流水号最大长度。
const BANK_REFERENCE_MAX_LEN: usize = 256;
/// 创建人标识最大长度。
const CREATOR_ID_MAX_LEN: usize = 128;

/// 付款单状态。
///
/// 付款由开放付款执行任务直接形成 `POSTED`，不得进入审批状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupplierPaymentStatus {
    /// 草稿。
    Draft,
    /// 已过账。
    Posted,
    /// 已冲正（存在正式反向事实，原事实不删除）。
    Reversed,
}

impl SupplierPaymentStatus {
    /// 为界面或响应展示提供供应商付款状态的中文名称；机器筛选和存储不使用该名称。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Draft => "草稿",
            Self::Posted => "已过账",
            Self::Reversed => "已冲正",
        }
    }

    /// 将供应商付款状态转成用于持久化和查询的稳定代码，与中文展示文案分开。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Posted => "posted",
            Self::Reversed => "reversed",
        }
    }
}

impl DocumentState for SupplierPaymentStatus {
    // 校验供应商付款状态迁移时查本状态可直接到达的后继状态；无后继即不能再迁移。
    //
    // 正常付款从草稿直接过账；`REVERSED` 是终态。
    // 结果：`Draft` 只返回 `Posted`；`Posted` 只返回 `Reversed`；`Reversed` 返回空切片。
    fn allowed_next(self) -> &'static [Self] {
        match self {
            Self::Draft => &[Self::Posted],
            Self::Posted => &[Self::Reversed],
            Self::Reversed => &[],
        }
    }
}

/// 付款原子过账前的强类型核销分配行。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingPaymentAllocation {
    /// 被核销应付分录。
    pub payable_entry_id: PayableEntryId,
    /// 本次核销金额（正数）。
    pub allocated_amount: Amount,
}

impl PendingPaymentAllocation {
    /// 核销供应商付款之前把请求金额绑定到目标应付分录，先拒绝非正金额。
    /// 结果：金额为正时返回待过账核销行。
    /// 金额非正时返回错误。
    ///
    /// 输入约定：
    /// - `payable_entry_id`：被核销应付分录
    /// - `allocated_amount`：核销金额
    pub fn new(payable_entry_id: PayableEntryId, allocated_amount: Amount) -> Result<Self> {
        ensure_positive_amount(&allocated_amount)?;
        Ok(Self { payable_entry_id, allocated_amount })
    }
}

/// 供应商付款单创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupplierPaymentData {
    /// 付款单号（唯一）。
    pub payment_no: String,
    /// 收款供应商。
    pub supplier_id: SupplierAccountId,
    /// 本次付款冻结的供应商收款银行账户。
    pub payee_bank_account_id: PartyBankAccountId,
    /// 实际付款时间。
    pub paid_at: Instant,
    /// 含税付款金额。
    pub amount: Amount,
    /// 银行流水号。
    pub bank_reference: Option<String>,
    /// 银行回单图片资产。
    pub bank_receipt_asset_id: FileAssetId,
}

/// 银行实际付款用途；充值不冒充逐单采购付款，不提前核销应付。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SupplierPaymentPurpose {
    #[default]
    Purchase,
    SupplierDepositRecharge {
        recharge_request_id: String,
        deposit_account_id: String,
        approval_reference: String,
    },
}

/// 供应商付款单实体（正式事实，数据模型 §6.9）。
///
/// `payment_no` 唯一；付款与应付供应商必须相同、净分配不得超过付款金额和应付
/// 开放余额是跨实体约束，由 P3 分配事务校验（§8.3）。状态机见合同 §4.4：
/// `POSTED` 后内容不可编辑，`REVERSED` 由 `payment_reversal` 过账形成；
/// 错付款使用 `payment_reversal` 或 `supplier_refund`，不删除原付款。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct SupplierPayment {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 不可变创建人；缺失身份为空，不授予创建人参与资格。
    #[serde(default)]
    pub created_by: String,
    /// 不可变过账执行人；草稿及缺失事实为 `None`，不得使用创建人补齐。
    #[serde(default)]
    pub posted_by: Option<String>,
    /// 不可变过账发生时间；区别于实际付款业务时间 `paid_at`。
    #[serde(default)]
    pub posted_at: Option<Instant>,
    /// 付款单状态。
    pub status: SupplierPaymentStatus,
    #[serde(default)]
    pub purpose: SupplierPaymentPurpose,
    /// 同一付款主体的真实银行流水只能形成一份现金来源；旧记录保持未取得。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_source_fingerprint: Option<String>,
    /// 批准本次付款的采购付款申请；普通采购付款必须绑定。
    #[serde(deserialize_with = "present_identity")]
    pub payment_request_id: Option<String>,
    /// 本次实际付款使用的我方主体及名称快照。
    #[serde(deserialize_with = "present_identity")]
    pub payer_party_id: Option<String>,
    #[serde(deserialize_with = "present_identity")]
    pub payer_party_name: Option<String>,
    /// 本次逐申请采购应付付款分配，保留冲正关系及原批准范围。
    pub request_allocations: Vec<PaymentRequestAllocation>,
    /// 付款单号。
    pub payment_no: String,
    /// 收款供应商。
    pub supplier_id: SupplierAccountId,
    /// 本次付款冻结的供应商收款银行账户；异常旧数据可能为空。
    #[serde(default)]
    pub payee_bank_account_id: Option<PartyBankAccountId>,
    /// 实际付款时间。
    pub paid_at: Instant,
    /// 含税付款金额。
    pub amount: Amount,
    /// 已正式冲正的付款金额；部分冲正保留未冲正余额的付款身份。
    pub reversed_amount: Amount,
    /// 实际现金退款累计；留抵不计入本字段。
    #[serde(default = "Amount::zero")]
    pub cash_refunded_amount: Amount,
    /// 银行流水号。
    pub bank_reference: Option<String>,
    /// 银行回单图片资产；异常旧数据可能为空，新付款必须提供。
    #[serde(default)]
    pub bank_receipt_asset_id: Option<FileAssetId>,
}

impl SupplierPayment {
    /// 为后续编辑建立供应商付款单（初始状态为草稿），构造阶段校验输入后再交给调用方保存。
    ///
    /// 完成付款单号与银行流水号的 trim/非空/长度校验和金额正数校验。
    /// 返回新建的付款单实体。
    /// 当付款单号或创建人为空/超长、银行流水号超长或金额非正时返回错误。
    ///
    /// 输入约定：
    /// - `id`：实体主键（`erp_core::ids::SupplierPaymentId`）
    /// - `created_by`：已认证命令操作人，禁止使用可变的付款执行人替代
    pub fn new(
        id: SupplierPaymentId,
        data: SupplierPaymentData,
        created_by: impl Into<String>,
    ) -> Result<Self> {
        let payment_no = normalize_required_text(
            data.payment_no,
            crate::error::messages::payable::PAYMENT_ORDER_REQUIRED,
            PAYMENT_NO_MAX_LEN,
            crate::error::messages::payable::PAYMENT_ORDER_TOO_LONG,
        )?;
        let bank_reference =
            normalize_optional_text(data.bank_reference, "银行流水号", BANK_REFERENCE_MAX_LEN)?;
        ensure_positive_amount(&data.amount)?;
        let created_by = normalize_required_text(
            created_by.into(),
            crate::error::messages::shared::CREATE_REQUIRED,
            CREATOR_ID_MAX_LEN,
            crate::error::messages::shared::CREATE_TOO_LONG,
        )?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            created_by,
            posted_by: None,
            posted_at: None,
            status: SupplierPaymentStatus::Draft,
            purpose: SupplierPaymentPurpose::Purchase,
            cash_source_fingerprint: None,
            payment_request_id: None,
            payer_party_id: None,
            payer_party_name: None,
            request_allocations: Vec::new(),
            payment_no,
            supplier_id: data.supplier_id,
            payee_bank_account_id: Some(data.payee_bank_account_id),
            paid_at: data.paid_at,
            amount: data.amount,
            reversed_amount: Amount::zero(),
            cash_refunded_amount: Amount::zero(),
            bank_reference,
            bank_receipt_asset_id: Some(data.bank_receipt_asset_id),
        })
    }

    /// 返回付款执行所需的银行回单图片资产。
    /// 返回已保存的银行回单图片资产标识。
    /// `bank_receipt_asset_id` 为空时返回错误。
    pub fn require_bank_receipt(&self) -> Result<&FileAssetId> {
        self.bank_receipt_asset_id
            .as_ref()
            .ok_or_else(|| Error::from(crate::error::messages::payable::IMAGE_INVALID))
    }

    /// 处理供应商付款单生命周期动作时，先按固定迁移规则校验目标，再更新状态。
    ///
    /// 按合同 §4.4 固定邻接矩阵校验并应用状态迁移。
    /// 失败条件：目标状态不在邻接矩阵中时返回 [`Error::InvalidStateTransition`]；
    /// 草稿过账必须通过付款执行入口，禁止跳过执行身份事实。
    ///
    /// 输入约定：
    /// - `to`：目标状态
    pub fn transition(&mut self, to: SupplierPaymentStatus) -> Result<()> {
        ensure_transition(self.status, to)?;
        if self.status == SupplierPaymentStatus::Draft && to == SupplierPaymentStatus::Posted {
            return Err(Error::from(crate::error::messages::payable::SUPPLIER_PAYMENT_INVALID));
        }
        self.status = to;
        if to == SupplierPaymentStatus::Reversed {
            self.reversed_amount = self.amount.checked_sub(self.cash_refunded_amount);
        }
        Ok(())
    }

    /// 返回原付款扣除正式冲正后的有效金额。
    /// 返回仍有效的实际付款金额，原付款金额不变。
    /// 冲正规则保持累计金额不超额。
    pub fn effective_amount(&self) -> Amount {
        self.amount.checked_sub(self.reversed_amount).checked_sub(self.cash_refunded_amount)
    }

    /// 证明付款保留完整的原申请、我方主体和逐采购付款依据。
    /// 返回非空原付款申请身份；分配合计始终按原实际付款金额验证。
    /// 身份或主体缺失、分配为空、重复、非正、溢出或金额不一致时拒绝。
    pub fn require_payment_request_basis(&self) -> Result<&str> {
        if self.purpose != SupplierPaymentPurpose::Purchase {
            return Err(Error::from(crate::error::messages::payable::PAYMENT_PROCUREMENT_DISALLOWED));
        }
        let request_id = self
            .payment_request_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .ok_or_else(|| Error::from(crate::error::messages::payable::SUPPLIER_PAYMENT_MISSING))?;
        if self.payer_party_id.as_deref().is_none_or(|id| id.trim().is_empty())
            || self.payer_party_name.as_deref().is_none_or(|name| name.trim().is_empty())
        {
            return Err(Error::from(
                crate::error::messages::payable::REQUIRE_PAYMENT_REQUEST_BASIS_SUPPLIER_PAYMENT_MISSING,
            ));
        }

        if self.request_allocations.is_empty() {
            return Err(Error::from(crate::error::messages::payable::SUPPLIER_PAYMENT_PROCUREMENT_MISSING));
        }
        let mut accounts = HashSet::new();
        let mut total = Amount::zero().to_decimal();
        for allocation in &self.request_allocations {
            if allocation.payable_account_id.trim().is_empty()
                || !accounts.insert(&allocation.payable_account_id)
            {
                return Err(Error::from(crate::error::messages::payable::PROCUREMENT_PAYMENT_EMPTY));
            }
            ensure_positive_amount(&allocation.amount)?;
            total = total
                .checked_add(allocation.amount.to_decimal())
                .ok_or_else(|| Error::from(crate::error::messages::payable::PROCUREMENT_PAYMENT_OVERFLOW))?;
        }
        if total != self.amount.to_decimal() {
            return Err(Error::from(crate::error::messages::payable::PROCUREMENT_PAYMENT_REQUIRED));
        }
        Ok(request_id)
    }

    /// 记录供应商实际现金退回，不把留抵当作银行退款。
    /// 结果：原付款金额保留，有效资金余额相应减少。
    /// 非已过账付款、非正数或超过剩余有效资金时拒绝。
    ///
    /// 输入约定：
    /// - `amount`：已审批实际到账金额。
    pub fn record_cash_refund(&mut self, amount: Amount) -> Result<()> {
        if self.status != SupplierPaymentStatus::Posted
            || amount <= Amount::zero()
            || amount > self.effective_amount()
        {
            return Err(Error::from(crate::error::messages::payable::REFUND_PAYMENT_EXCEEDED));
        }
        self.cash_refunded_amount = self.cash_refunded_amount.checked_add(amount);
        Ok(())
    }

    /// 记录一笔正式冲正，部分冲正后仍允许处理剩余有效付款。
    /// 成功时增加累计冲正；仅在原付款全部失效时变为已冲正。
    /// 失败条件：原付款未过账、非正金额或超过有效付款余额时返回错误且不修改实体。
    ///
    /// 输入约定：
    /// - `amount`：本次正式冲正金额。
    pub fn record_reversal(&mut self, amount: Amount) -> Result<()> {
        if self.status != SupplierPaymentStatus::Posted {
            return Err(Error::from(
                crate::error::messages::payable::RECORD_REVERSAL_REQUIRES_ELIGIBLE_STATE,
            ));
        }
        self.require_payment_request_basis()?;
        ensure_positive_amount(&amount)?;
        if amount > self.effective_amount() {
            return Err(Error::from(crate::error::messages::payable::AMOUNT_PAYMENT_EXCEEDED));
        }
        self.reversed_amount = self.reversed_amount.checked_add(amount);
        if self.effective_amount() == Amount::zero() {
            self.status = SupplierPaymentStatus::Reversed;
        }
        Ok(())
    }

    /// 由付款执行任务直接过账。
    /// 返回带不可变执行身份与时间的已过账付款单。
    /// 失败条件：非草稿、分配非法、执行人无效或已有过账事实时返回错误，不改写原事实。
    ///
    /// 输入约定：
    /// - `allocations`：本次原子写入的付款核销分配
    /// - `actor_id`：本次已认证的付款执行人，与创建人各自保留语义
    /// - `posted_at`：本次实际过账发生时间
    pub fn post_from_execution(
        &mut self,
        allocations: &[PendingPaymentAllocation],
        actor_id: &str,
        posted_at: Instant,
    ) -> Result<()> {
        if self.status != SupplierPaymentStatus::Draft {
            return Err(Error::from(crate::error::messages::payable::POST_FROM_EXECUTION_REQUIRES_DRAFT));
        }
        self.require_payment_request_basis()?;
        ensure_execution_allocations(&self.amount, allocations)?;
        let actor_id = normalize_required_text(
            actor_id.to_string(),
            crate::error::messages::payable::POST_FROM_EXECUTION_PAYMENT_REQUIRED,
            CREATOR_ID_MAX_LEN,
            crate::error::messages::payable::PAYMENT_TOO_LONG,
        )?;
        if self.posted_by.is_some() || self.posted_at.is_some() {
            return Err(Error::from(crate::error::messages::payable::SUPPLIER_PAYMENT_DUPLICATE));
        }
        ensure_transition(self.status, SupplierPaymentStatus::Posted)?;

        self.cash_source_fingerprint = self.cash_source_key();
        self.status = SupplierPaymentStatus::Posted;
        self.posted_by = Some(actor_id);
        self.posted_at = Some(posted_at);
        Ok(())
    }

    /// 判断付款单是否已过账。
    /// 结果：状态为 `Posted` 时返回 `true`。
    pub fn is_posted(&self) -> bool {
        self.status == SupplierPaymentStatus::Posted
    }

    /// 将草稿按明确的充值用途记录为真实银行付款，不核销采购应付。
    /// 结果：保存真实银行付款一次，采购付款申请身份保持空。
    /// 非草稿、已有采购分配、缺证据或用途不合法时拒绝。
    ///
    /// 输入约定：
    /// - `purpose`：经批准的充值申请、目标账户及批准依据。
    /// - `payer` / `payer_name`：已核验付款主体。
    /// - `actor` / `at`：实际付款执行身份及记录时间。
    pub fn post_deposit_recharge(
        &mut self,
        purpose: SupplierPaymentPurpose,
        payer: &str,
        payer_name: &str,
        actor: &str,
        at: Instant,
    ) -> Result<()> {
        if self.status != SupplierPaymentStatus::Draft
            || self.payment_request_id.is_some()
            || !self.request_allocations.is_empty()
        {
            return Err(Error::from(crate::error::messages::payable::PROCUREMENT_PAYMENT_DISALLOWED));
        }

        let SupplierPaymentPurpose::SupplierDepositRecharge {
            recharge_request_id,
            deposit_account_id,
            approval_reference,
        } = &purpose
        else {
            return Err(Error::from(crate::error::messages::payable::POST_DEPOSIT_RECHARGE_INVALID));
        };
        for (value, label) in [
            (recharge_request_id.as_str(), "充值申请"),
            (deposit_account_id.as_str(), "预存款账户"),
            (approval_reference.as_str(), "充值审批记录"),
            (payer, "付款主体"),
            (payer_name, "付款主体名称"),
            (actor, "执行人"),
        ] {
            normalize_required_text(
                value.into(),
                &crate::error::formatting::shared!(required_normalize_required_text, label = label),
                256,
                &crate::error::formatting::shared!(shared_normalize_required_text, label = label),
            )?;
        }

        self.require_bank_receipt()?;
        if self.bank_reference.as_deref().is_none_or(|value| value.trim().is_empty()) {
            return Err(Error::from(
                crate::error::messages::payable::BANK_REFERENCE_AS_DEREF_IS_NONE_OR_INVALID,
            ));
        }

        self.purpose = purpose;
        self.payer_party_id = Some(payer.into());
        self.payer_party_name = Some(payer_name.into());
        self.cash_source_fingerprint = self.cash_source_key();
        self.posted_by = Some(actor.into());
        self.posted_at = Some(at);
        self.status = SupplierPaymentStatus::Posted;
        Ok(())
    }

    fn cash_source_key(&self) -> Option<String> {
        let payer = self.payer_party_id.as_deref()?;
        let reference = self.bank_reference.as_deref()?;
        let mut digest = Sha256::new();
        digest.update(payer.len().to_string().as_bytes());
        digest.update(b":");
        digest.update(payer.as_bytes());
        digest.update(reference.as_bytes());
        Some(hex::encode(digest.finalize()))
    }
}

// 读取付款草稿时允许显式 `null`，但要求身份字段实际存在，避免把不兼容的旧文档当有效草稿。
fn present_identity<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer)
}

// 校验金额为正数。
// 零或负数时返回错误。
fn ensure_positive_amount(amount: &Amount) -> Result<()> {
    if amount.to_decimal().is_sign_negative() || amount.to_decimal().is_zero() {
        return Err(Error::from(crate::error::messages::payable::PAYMENT_AMOUNT_MUST_BE_POSITIVE));
    }
    Ok(())
}

// 校验付款任务核销分配合计等于实际付款金额。
// 无分配行或分配合计不等于付款金额时返回错误。
fn ensure_execution_allocations(amount: &Amount, allocations: &[PendingPaymentAllocation]) -> Result<()> {
    if allocations.is_empty() {
        return Err(Error::from(
            crate::error::messages::payable::ENSURE_EXECUTION_ALLOCATIONS_PAYMENT_WRITE_OFF_INVALID,
        ));
    }
    let mut total = allocations[0].allocated_amount.to_decimal();
    for line in &allocations[1..] {
        total += line.allocated_amount.to_decimal();
    }
    if total != amount.to_decimal() {
        return Err(Error::from(crate::error::messages::payable::WRITE_OFF_PAYMENT_REQUIRED));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[test]
    fn cash_refund_reduces_reusable_funds_and_full_reversal_never_goes_negative() {
        let mut payment = bound_payment();
        let allocations =
            [PendingPaymentAllocation::new(PayableEntryId::new("entry"), Amount::from_str("1000").unwrap())
                .unwrap()];
        payment.post_from_execution(&allocations, "executor", Instant::from_unix_secs(2)).unwrap();
        payment.record_cash_refund(Amount::from_str("175").unwrap()).unwrap();
        assert_eq!(payment.effective_amount(), Amount::from_str("825").unwrap());
        assert!(payment.record_cash_refund(Amount::from_str("826").unwrap()).is_err());
        payment.transition(SupplierPaymentStatus::Reversed).unwrap();
        assert_eq!(payment.effective_amount(), Amount::zero());
    }

    fn data() -> SupplierPaymentData {
        SupplierPaymentData {
            payment_no: " SP-2026-001 ".to_string(),
            supplier_id: SupplierAccountId::new("sup-1"),
            payee_bank_account_id: PartyBankAccountId::new("bank-1"),
            paid_at: Instant::from_unix_secs(1_700_000_000),
            amount: Amount::from_str("1000.00").unwrap(),
            bank_reference: Some(" BANK-1 ".to_string()),
            bank_receipt_asset_id: FileAssetId::new("asset-receipt-1"),
        }
    }

    fn bound_payment() -> SupplierPayment {
        let mut payment = SupplierPayment::new(SupplierPaymentId::new("sp-1"), data(), "creator").unwrap();
        payment.payment_request_id = Some("request-1".into());
        payment.payer_party_id = Some("company-1".into());
        payment.payer_party_name = Some("我方公司".into());
        payment.request_allocations =
            vec![PaymentRequestAllocation { payable_account_id: "account-1".into(), amount: payment.amount }];
        payment
    }

    #[test]
    fn new_trims_text_fields_and_starts_as_draft() {
        let payment = SupplierPayment::new(SupplierPaymentId::new("sp-1"), data(), " creator ").unwrap();

        assert_eq!(payment.created_by, "creator");
        assert_eq!(payment.payment_no, "SP-2026-001");
        assert_eq!(payment.bank_reference.as_deref(), Some("BANK-1"));
        assert_eq!(payment.bank_receipt_asset_id.as_ref().map(AsRef::as_ref), Some("asset-receipt-1"));
        assert_eq!(payment.status, SupplierPaymentStatus::Draft);
        assert!(payment.posted_by.is_none());
        assert!(payment.posted_at.is_none());
        assert_eq!(payment.payee_bank_account_id.as_ref().map(AsRef::as_ref), Some("bank-1"));
        assert!(!payment.is_posted());
    }

    #[test]
    fn new_rejects_missing_or_overlong_creator() {
        assert!(SupplierPayment::new(SupplierPaymentId::new("sp-1"), data(), "   ").is_err());
        assert!(SupplierPayment::new(SupplierPaymentId::new("sp-1"), data(), "x".repeat(129)).is_err());
    }

    #[test]
    fn missing_request_identity_fields_are_not_implicitly_added_for_old_documents() {
        let draft = SupplierPayment::new(SupplierPaymentId::new("sp-1"), data(), "creator").unwrap();
        let serialized = serde_json::to_value(&draft).unwrap();
        assert_eq!(serde_json::from_value::<SupplierPayment>(serialized.clone()).unwrap(), draft);
        for field in ["payment_request_id", "payer_party_id", "payer_party_name"] {
            let mut incomplete = serialized.clone();
            incomplete.as_object_mut().unwrap().remove(field);
            let error = serde_json::from_value::<SupplierPayment>(incomplete).unwrap_err();
            assert!(error.to_string().contains(field));
        }
    }

    #[test]
    fn unbound_or_tampered_basis_cannot_post_or_reverse_money() {
        let allocations = [PendingPaymentAllocation::new(
            PayableEntryId::new("pe-1"),
            Amount::from_str("1000.00").unwrap(),
        )
        .unwrap()];
        let unbound = SupplierPayment::new(SupplierPaymentId::new("sp-1"), data(), "creator").unwrap();
        let mut cases = vec![unbound];
        for edit in [
            |payment: &mut SupplierPayment| payment.payment_request_id = None,
            |payment: &mut SupplierPayment| payment.payment_request_id = Some(" ".into()),
            |payment: &mut SupplierPayment| payment.payer_party_id = None,
            |payment: &mut SupplierPayment| payment.payer_party_id = Some(" ".into()),
            |payment: &mut SupplierPayment| payment.payer_party_name = None,
            |payment: &mut SupplierPayment| payment.payer_party_name = Some(" ".into()),
            |payment: &mut SupplierPayment| payment.request_allocations.clear(),
            |payment: &mut SupplierPayment| payment.request_allocations[0].payable_account_id.clear(),
            |payment: &mut SupplierPayment| payment.request_allocations[0].amount = Amount::zero(),
            |payment: &mut SupplierPayment| {
                payment.request_allocations[0].amount = Amount::from_str("-1.00").unwrap();
            },
            |payment: &mut SupplierPayment| {
                payment.request_allocations[0].amount = Amount::from_str("999.99").unwrap();
            },
            |payment: &mut SupplierPayment| {
                payment.request_allocations[0].amount = Amount::from_str("500.00").unwrap();
                payment.request_allocations.push(payment.request_allocations[0].clone());
            },
        ] {
            let mut payment = bound_payment();
            edit(&mut payment);
            cases.push(payment);
        }

        for mut payment in cases {
            let draft = payment.clone();
            assert!(payment.require_payment_request_basis().is_err());
            assert!(
                payment.post_from_execution(&allocations, "executor", Instant::from_unix_secs(2)).is_err()
            );
            assert_eq!(payment, draft);

            payment.status = SupplierPaymentStatus::Posted;
            let posted = payment.clone();
            assert!(payment.record_reversal(Amount::from_str("1.00").unwrap()).is_err());
            assert_eq!(payment, posted);
        }
    }

    #[test]
    fn partial_reversal_preserves_original_payment_request_basis() {
        let mut payment = bound_payment();
        let original_allocations = payment.request_allocations.clone();
        let allocations = [PendingPaymentAllocation::new(
            PayableEntryId::new("pe-1"),
            Amount::from_str("1000.00").unwrap(),
        )
        .unwrap()];
        payment.post_from_execution(&allocations, "executor", Instant::from_unix_secs(2)).unwrap();
        payment.record_reversal(Amount::from_str("250.00").unwrap()).unwrap();
        assert_eq!(payment.require_payment_request_basis().unwrap(), "request-1");
        assert_eq!(payment.request_allocations, original_allocations);
        assert_eq!(payment.effective_amount(), Amount::from_str("750.00").unwrap());
        assert_eq!(payment.status, SupplierPaymentStatus::Posted);
    }

    #[test]
    fn payment_without_creator_deserializes_without_inventing_identity() {
        let payment = SupplierPayment::new(SupplierPaymentId::new("sp-1"), data(), "creator").unwrap();
        let mut value = serde_json::to_value(payment).unwrap();
        value.as_object_mut().unwrap().remove("created_by");
        let incomplete: SupplierPayment = serde_json::from_value(value).unwrap();
        assert!(incomplete.created_by.is_empty());
    }

    #[test]
    fn legacy_payment_without_bank_receipt_stays_readable_but_cannot_submit() {
        let payment = SupplierPayment::new(SupplierPaymentId::new("sp-legacy"), data(), "creator").unwrap();
        let mut value = serde_json::to_value(payment).unwrap();
        value.as_object_mut().unwrap().remove("bank_receipt_asset_id");

        let legacy: SupplierPayment = serde_json::from_value(value).unwrap();
        assert!(legacy.bank_receipt_asset_id.is_none());
        assert!(legacy.require_bank_receipt().is_err());
    }

    #[test]
    fn new_rejects_blank_no_overlong_reference_and_non_positive() {
        let blank_no = SupplierPaymentData { payment_no: "   ".to_string(), ..data() };
        assert!(SupplierPayment::new(SupplierPaymentId::new("sp-2"), blank_no, "creator").is_err());

        let overlong = SupplierPaymentData { bank_reference: Some("b".repeat(257)), ..data() };
        assert!(SupplierPayment::new(SupplierPaymentId::new("sp-3"), overlong, "creator").is_err());

        let non_positive = SupplierPaymentData { amount: Amount::from_str("0.00").unwrap(), ..data() };
        assert!(SupplierPayment::new(SupplierPaymentId::new("sp-4"), non_positive, "creator").is_err());
    }

    #[test]
    fn payment_is_posted_once_from_execution() {
        let mut payment = bound_payment();
        payment
            .post_from_execution(
                &[PendingPaymentAllocation::new(
                    PayableEntryId::new("pe-1"),
                    Amount::from_str("1000.00").unwrap(),
                )
                .unwrap()],
                "executor",
                Instant::from_unix_secs(2),
            )
            .unwrap();
        assert!(payment.is_posted());
        assert_eq!(payment.created_by, "creator");
        assert_eq!(payment.posted_by.as_deref(), Some("executor"));
        assert_eq!(payment.posted_at, Some(Instant::from_unix_secs(2)));
        assert!(
            payment
                .post_from_execution(
                    &[PendingPaymentAllocation::new(
                        PayableEntryId::new("pe-1"),
                        Amount::from_str("1000.00").unwrap(),
                    )
                    .unwrap()],
                    "executor",
                    Instant::from_unix_secs(2)
                )
                .is_err()
        );
    }

    #[test]
    fn state_machine_edges_are_directed() {
        use SupplierPaymentStatus as S;
        use erp_core::common::state::ensure_transition as tr;

        assert!(tr(S::Draft, S::Posted).is_ok());
        assert!(tr(S::Posted, S::Reversed).is_ok());
        assert!(tr(S::Reversed, S::Reversed).is_ok(), "幂等迁移恒合法");

        assert!(tr(S::Draft, S::Reversed).is_err());
        assert!(tr(S::Posted, S::Draft).is_err());
        assert!(tr(S::Reversed, S::Posted).is_err());
        assert!(tr(S::Reversed, S::Draft).is_err());

        let mut payment = bound_payment();
        assert!(payment.transition(S::Reversed).is_err(), "实体迁移拒绝跨级");
    }

    #[test]
    fn direct_post_requires_allocations_and_cannot_repeat() {
        let mut payment = bound_payment();
        let allocations = [PendingPaymentAllocation::new(
            PayableEntryId::new("pe-1"),
            Amount::from_str("1000.00").unwrap(),
        )
        .unwrap()];
        payment.post_from_execution(&allocations, "executor", Instant::from_unix_secs(2)).unwrap();
        assert_eq!(payment.status, SupplierPaymentStatus::Posted);
        assert!(payment.post_from_execution(&allocations, "executor", Instant::from_unix_secs(2)).is_err());
    }

    #[test]
    fn execution_identity_is_distinct_and_cannot_be_overwritten_by_retry_or_reversal() {
        let mut payment = bound_payment();
        let allocations = [PendingPaymentAllocation::new(
            PayableEntryId::new("pe-1"),
            Amount::from_str("1000.00").unwrap(),
        )
        .unwrap()];
        assert!(payment.transition(SupplierPaymentStatus::Posted).is_err());
        payment.post_from_execution(&allocations, "first-executor", Instant::from_unix_secs(2)).unwrap();
        let before = payment.clone();
        assert!(
            payment.post_from_execution(&allocations, "other-executor", Instant::from_unix_secs(3)).is_err()
        );
        assert_eq!(payment, before);
        payment.transition(SupplierPaymentStatus::Reversed).unwrap();
        assert_eq!(payment.created_by, "creator");
        assert_eq!(payment.posted_by.as_deref(), Some("first-executor"));
        assert_eq!(payment.posted_at, Some(Instant::from_unix_secs(2)));
        assert_ne!(payment.posted_at, Some(payment.paid_at));
    }

    #[test]
    fn invalid_executor_and_partial_existing_facts_leave_draft_unchanged() {
        let allocations = [PendingPaymentAllocation::new(
            PayableEntryId::new("pe-1"),
            Amount::from_str("1000.00").unwrap(),
        )
        .unwrap()];
        for executor in ["   ".to_string(), "x".repeat(129)] {
            let mut payment = bound_payment();
            let before = payment.clone();
            assert!(
                payment.post_from_execution(&allocations, &executor, Instant::from_unix_secs(2)).is_err()
            );
            assert_eq!(payment, before);
        }
        for (posted_by, posted_at) in
            [(Some("old".to_string()), None), (None, Some(Instant::from_unix_secs(1)))]
        {
            let mut payment = bound_payment();
            payment.posted_by = posted_by;
            payment.posted_at = posted_at;
            let before = payment.clone();
            assert!(
                payment.post_from_execution(&allocations, "executor", Instant::from_unix_secs(2)).is_err()
            );
            assert_eq!(payment, before);
        }
    }

    #[test]
    fn direct_post_rejects_empty_under_or_over_allocated_lines() {
        let mut payment = bound_payment();
        assert!(payment.post_from_execution(&[], "executor", Instant::from_unix_secs(2)).is_err());
        assert!(
            payment
                .post_from_execution(
                    &[PendingPaymentAllocation::new(
                        PayableEntryId::new("pe-1"),
                        Amount::from_str("999.99").unwrap(),
                    )
                    .unwrap()],
                    "executor",
                    Instant::from_unix_secs(2)
                )
                .is_err()
        );
        assert!(
            payment
                .post_from_execution(
                    &[PendingPaymentAllocation::new(
                        PayableEntryId::new("pe-1"),
                        Amount::from_str("1000.01").unwrap(),
                    )
                    .unwrap()],
                    "executor",
                    Instant::from_unix_secs(2)
                )
                .is_err()
        );
    }

    #[test]
    fn status_serializes_with_stable_codes_and_labels() {
        assert_eq!(SupplierPaymentStatus::Posted.label(), "已过账");
        assert_eq!(SupplierPaymentStatus::Reversed.as_str(), "reversed");
        assert_eq!(SupplierPaymentStatus::Draft.as_str(), "draft");
    }

    #[test]
    fn bank_source_identity_is_shared_by_purchase_and_recharge_without_double_cash() {
        let mut purchase = bound_payment();
        let pending = [PendingPaymentAllocation::new(PayableEntryId::new("entry"), purchase.amount).unwrap()];
        purchase.post_from_execution(&pending, "cashier", Instant::from_unix_secs(2)).unwrap();

        let mut recharge =
            SupplierPayment::new(SupplierPaymentId::new("recharge-payment"), data(), "requester").unwrap();
        recharge
            .post_deposit_recharge(
                SupplierPaymentPurpose::SupplierDepositRecharge {
                    recharge_request_id: "recharge".into(),
                    deposit_account_id: "deposit".into(),
                    approval_reference: "approved".into(),
                },
                purchase.payer_party_id.as_deref().unwrap(),
                "我方主体",
                "cashier",
                Instant::from_unix_secs(2),
            )
            .unwrap();

        assert!(purchase.cash_source_fingerprint.is_some());
        assert_eq!(purchase.cash_source_fingerprint, recharge.cash_source_fingerprint);
        assert!(recharge.require_payment_request_basis().is_err());
        assert!(recharge.request_allocations.is_empty());
        assert!(recharge.payment_request_id.is_none());
    }
}
