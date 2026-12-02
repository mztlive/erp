//! `purchase_return_order` 采购退货单（数据模型 §6.11）。
//!
//! 已接入 BPM 配置化审批（`PROCESS_REQUIRED`）：`Draft` -> `InApproval` ->
//! 终审通过进入执行态（`PendingExecution` / `Returned`）。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::stable::StableBase;
use erp_core::common::time::Instant;
use erp_core::ids::{PurchaseOrderId, PurchaseReturnOrderId, SalesReturnCaseId};
use erp_core::money::Amount;
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::common::{ensure_initial_approval, next_approval_version};
use crate::error::messages::purchase_return::PURCHASE_RETURN_APPROVAL_STARTED;

/// 采购退货单号最大长度。
const RETURN_NO_MAX_LEN: usize = 64;
/// 调价或供应商确认最大长度。
const NOTE_MAX_LEN: usize = 500;

/// 退货模式（数据模型 §6.11：公司仓退供应商、客户直退供应商、不发生实物退回）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReturnMode {
    /// 公司仓退供应商。
    CompanyWarehouseToSupplier,
    /// 客户直退供应商。
    DirectToSupplier,
    /// 不发生实物退回（电子/服务/纯折让）。
    NoPhysicalReturn,
}

impl ReturnMode {
    /// 返回当前取值的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::CompanyWarehouseToSupplier => "公司仓退供应商",
            Self::DirectToSupplier => "客户直退供应商",
            Self::NoPhysicalReturn => "不发生实物退回",
        }
    }

    /// 返回当前取值的稳定代码，供持久化与查询匹配使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::CompanyWarehouseToSupplier => "company_warehouse_to_supplier",
            Self::DirectToSupplier => "direct_to_supplier",
            Self::NoPhysicalReturn => "no_physical_return",
        }
    }
}

/// 采购退货单状态（草稿、审批中、已驳回、待执行、已退货、已完成、作废）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PurchaseReturnStatus {
    /// 草稿。
    #[default]
    Draft,
    /// 审批中。
    InApproval,
    /// 已驳回。
    Rejected,
    /// 待执行。
    PendingExecution,
    /// 已退货。
    Returned,
    /// 已完成。
    Completed,
    /// 作废。
    Voided,
}

impl PurchaseReturnStatus {
    /// 返回当前取值的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Draft => "草稿",
            Self::InApproval => "审批中",
            Self::Rejected => "已驳回",
            Self::PendingExecution => "待执行",
            Self::Returned => "已退货",
            Self::Completed => "已完成",
            Self::Voided => "作废",
        }
    }

    /// 返回当前取值的稳定代码，供持久化与查询匹配使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InApproval => "in_approval",
            Self::Rejected => "rejected",
            Self::PendingExecution => "pending_execution",
            Self::Returned => "returned",
            Self::Completed => "completed",
            Self::Voided => "voided",
        }
    }

    /// 判断是否处于终态。
    /// 状态为 `Completed` 或 `Voided` 时返回 `true`。
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Voided)
    }
}

/// 采购退货单创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseReturnOrderData {
    /// 采购退货单号（唯一）。
    pub purchase_return_no: String,
    /// 原采购单。
    pub purchase_order_id: PurchaseOrderId,
    /// 客户侧依据（销售退货/拒收处理单，可空）。
    pub sales_return_case_id: Option<SalesReturnCaseId>,
    /// 退货模式。
    pub return_mode: ReturnMode,
}

/// 采购退货单更新数据（终态不可编辑）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PurchaseReturnOrderUpdate {
    /// 退货模式；`None` 表示不修改。
    pub return_mode: Option<ReturnMode>,
    /// 拟红字应付冲减含税总额；`Some(None)` 清空，`None` 不修改。
    pub debit_amount: Option<Option<Amount>>,
    /// 金额调整说明；`Some(None)` 清空，`None` 不修改。
    pub amount_adjustment_reason: Option<Option<String>>,
    /// 供应商退货确认依据；`Some(None)` 清空，`None` 不修改。
    pub supplier_confirmation: Option<Option<String>>,
    /// 状态；`None` 表示不修改。
    pub status: Option<PurchaseReturnStatus>,
}

/// 采购退货单实体（处理单主表类，数据模型 §6.11）。
#[derive(Debug, Serialize, Deserialize, Clone, Entity)]
pub struct PurchaseReturnOrder {
    /// 已核实客户直退供应商凭据；旧数据为空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_return: Option<super::DirectReturnEvidence>,
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub stable: StableBase<PurchaseReturnStatus>,
    /// 采购退货单号。
    pub purchase_return_no: String,
    /// 原采购单。
    pub purchase_order_id: PurchaseOrderId,
    /// 客户侧依据。
    pub sales_return_case_id: Option<SalesReturnCaseId>,
    /// 退货模式。
    pub return_mode: ReturnMode,
    /// 审批提交版本，初值 0。
    #[serde(default)]
    pub approval_subject_version: u32,
    /// 拟红字应付冲减含税总额。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debit_amount: Option<Amount>,
    /// 金额调整说明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount_adjustment_reason: Option<String>,
    /// 供应商确认凭据。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplier_confirmation: Option<String>,
    /// 已过账红字应付金额（阶段 3 写入）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debit_posted_amount: Option<Amount>,
    /// 已过账红字应付时间（阶段 3 写入）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debit_posted_at: Option<Instant>,
    /// 作废原因（作废时持久化，历史文档为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub void_reason: Option<String>,
    /// 出库备注（仓库退货出库时持久化，历史文档为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outbound_note: Option<String>,
    /// 结案备注（确认完成时持久化，历史文档为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_note: Option<String>,
}

impl PartialEq for PurchaseReturnOrder {
    // 全字段语义相等。
    fn eq(&self, other: &Self) -> bool {
        self.direct_return == other.direct_return
            && self.base == other.base
            && self.stable.status == other.stable.status
            && self.stable.current_revision_id == other.stable.current_revision_id
            && self.stable.created_by == other.stable.created_by
            && self.stable.updated_by == other.stable.updated_by
            && self.purchase_return_no == other.purchase_return_no
            && self.purchase_order_id == other.purchase_order_id
            && self.sales_return_case_id == other.sales_return_case_id
            && self.return_mode == other.return_mode
            && self.approval_subject_version == other.approval_subject_version
            && self.debit_amount == other.debit_amount
            && self.amount_adjustment_reason == other.amount_adjustment_reason
            && self.supplier_confirmation == other.supplier_confirmation
            && self.debit_posted_amount == other.debit_posted_amount
            && self.debit_posted_at == other.debit_posted_at
            && self.void_reason == other.void_reason
            && self.outbound_note == other.outbound_note
            && self.completion_note == other.completion_note
    }
}

impl Eq for PurchaseReturnOrder {}

impl PurchaseReturnOrder {
    /// 创建采购退货单。
    pub fn new(
        id: PurchaseReturnOrderId,
        data: PurchaseReturnOrderData,
        created_by: impl Into<String>,
    ) -> Result<Self> {
        let purchase_return_no = normalize_required_text(
            data.purchase_return_no,
            crate::error::messages::returns::PURCHASE_RETURN_ORDER_NO_REQUIRED,
            RETURN_NO_MAX_LEN,
            crate::error::messages::returns::PURCHASE_RETURN_ORDER_NO_TOO_LONG,
        )?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            direct_return: None,
            stable: StableBase::new(PurchaseReturnStatus::Draft, created_by),
            purchase_return_no,
            purchase_order_id: data.purchase_order_id,
            sales_return_case_id: data.sales_return_case_id,
            return_mode: data.return_mode,
            approval_subject_version: 0,
            debit_amount: None,
            amount_adjustment_reason: None,
            supplier_confirmation: None,
            debit_posted_amount: None,
            debit_posted_at: None,
            void_reason: None,
            outbound_note: None,
            completion_note: None,
        })
    }

    /// 更新采购退货单。
    pub fn update(&mut self, update: PurchaseReturnOrderUpdate, updated_by: impl Into<String>) -> Result<()> {
        if self.stable.status().is_terminal() {
            return Err(Error::from(crate::error::messages::returns::VOID_RETURN_ORDER_INVALID));
        }

        if let Some(return_mode) = update.return_mode {
            self.return_mode = return_mode;
        }
        if let Some(debit_amount) = update.debit_amount {
            if let Some(amount) = debit_amount
                && amount.to_decimal().is_sign_negative()
            {
                return Err(Error::from(crate::error::messages::returns::PAYABLE_AMOUNT_DISALLOWED));
            }
            self.debit_amount = debit_amount;
        }
        if let Some(reason) = update.amount_adjustment_reason {
            self.amount_adjustment_reason = normalize_optional_text(reason, "金额调整说明", NOTE_MAX_LEN)?;
        }
        if let Some(confirmation) = update.supplier_confirmation {
            self.supplier_confirmation =
                normalize_optional_text(confirmation, "供应商确认凭据", NOTE_MAX_LEN)?;
        }
        if let Some(status) = update.status {
            self.stable.status = status;
        }

        self.stable.touch(updated_by);
        Ok(())
    }

    /// 校验仍是从未提交审批的初始草稿（用于未提交定义升级）。
    pub fn ensure_initial_approval_state(&self) -> Result<()> {
        ensure_initial_approval(
            self.stable.status() == PurchaseReturnStatus::Draft,
            self.approval_subject_version,
            PURCHASE_RETURN_APPROVAL_STARTED,
        )
    }

    /// 校验处于可编辑的草稿或已驳回状态且乐观锁版本一致。
    pub fn ensure_editable_draft(&self, expected_version: u64) -> Result<()> {
        if !matches!(self.stable.status(), PurchaseReturnStatus::Draft | PurchaseReturnStatus::Rejected) {
            return Err(Error::from(crate::error::messages::returns::ENSURE_EDITABLE_DRAFT_REQUIRES_DRAFT));
        }
        if self.base.version != expected_version {
            return Err(Error::from(crate::error::messages::returns::PURCHASE_RETURN_REVISION_CHANGED));
        }
        Ok(())
    }

    /// 校验当前处于审批中（终审通过前守卫）。
    pub fn ensure_in_approval_for_finalize(&self) -> Result<()> {
        if self.stable.status() != PurchaseReturnStatus::InApproval {
            return Err(Error::from(
                crate::error::messages::returns::ENSURE_IN_APPROVAL_FOR_FINALIZE_REQUIRES_PENDING_APPROVAL,
            ));
        }
        Ok(())
    }

    /// 提交并启动审批：递增 `approval_subject_version` 并进入 `InApproval`。
    pub fn start_approval(&mut self) -> Result<u32> {
        if !matches!(self.stable.status(), PurchaseReturnStatus::Draft | PurchaseReturnStatus::Rejected) {
            return Err(Error::from(
                crate::error::messages::returns::PURCHASE_RETURN_SUBMISSION_REQUIRES_DRAFT_OR_REJECTED,
            ));
        }
        let next = next_approval_version(self.approval_subject_version)?;
        self.approval_subject_version = next;
        self.stable.status = PurchaseReturnStatus::InApproval;
        Ok(next)
    }

    /// 撤回审批：回到草稿，`approval_subject_version` 不回退。
    pub fn cancel_approval(&mut self) -> Result<()> {
        if self.stable.status() != PurchaseReturnStatus::InApproval {
            return Err(Error::from(
                crate::error::messages::returns::PURCHASE_RETURN_CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL,
            ));
        }
        self.stable.status = PurchaseReturnStatus::Draft;
        Ok(())
    }

    /// 结束本次审批并标记为已驳回；保持当前内容与版本。
    pub fn reject_approval(&mut self, expected_subject_version: u32) -> Result<()> {
        if self.approval_subject_version != expected_subject_version {
            return Err(Error::from(crate::error::messages::returns::APPROVAL_SUBMISSION_REVISION_CHANGED));
        }
        if self.stable.status() != PurchaseReturnStatus::InApproval {
            return Err(Error::from(
                crate::error::messages::returns::PURCHASE_RETURN_REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL,
            ));
        }
        self.stable.status = PurchaseReturnStatus::Rejected;
        Ok(())
    }

    /// 判断乐观锁版本是否一致。
    pub fn matches_version(&self, expected: u64) -> bool {
        self.base.version == expected
    }

    /// 设置拟红字应付冲减金额、调整说明及供应商确认凭据。
    pub fn set_debit_plan(
        &mut self,
        debit_amount: Option<Amount>,
        amount_adjustment_reason: Option<String>,
        supplier_confirmation: Option<String>,
    ) -> Result<()> {
        if let Some(amount) = debit_amount
            && amount.to_decimal().is_sign_negative()
        {
            return Err(Error::from(crate::error::messages::returns::PAYABLE_AMOUNT_DISALLOWED));
        }
        self.debit_amount = debit_amount;
        self.amount_adjustment_reason =
            normalize_optional_text(amount_adjustment_reason, "金额调整说明", NOTE_MAX_LEN)?;
        self.supplier_confirmation =
            normalize_optional_text(supplier_confirmation, "供应商确认凭据", NOTE_MAX_LEN)?;
        Ok(())
    }

    /// 仓库出库时若原单未登记供应商确认凭据，允许按长度约束补充一次。
    pub fn record_outbound_supplier_confirmation(&mut self, confirmation: Option<String>) -> Result<()> {
        if self.supplier_confirmation.is_some() {
            return Ok(());
        }
        let normalized = normalize_optional_text(confirmation, "供应商确认凭据", NOTE_MAX_LEN)?;
        if let Some(value) = normalized {
            self.supplier_confirmation = Some(value);
        }
        Ok(())
    }

    /// 记录与采购退货同一事务内的红字过账凭据。零额确认无需写财务分录。
    pub fn record_debit_posting(&mut self, amount: Amount, posted_at: Instant) -> Result<()> {
        if self.stable.status() != PurchaseReturnStatus::Returned
            || self.debit_posted_at.is_some()
            || self.debit_posted_amount.is_some()
        {
            return Err(Error::from(crate::error::messages::returns::PURCHASE_RETURN_RECORD_DISALLOWED));
        }
        if amount < Amount::zero() || self.debit_amount != Some(amount) {
            return Err(Error::from(crate::error::messages::returns::PURCHASE_RETURN_AMOUNT_REQUIRED));
        }
        self.debit_posted_amount = Some(amount);
        self.debit_posted_at = Some(posted_at);
        Ok(())
    }

    /// 判断退货单是否已完成。
    pub fn is_completed(&self) -> bool {
        self.stable.status() == PurchaseReturnStatus::Completed
    }

    /// 校验采购退货单可执行公司仓退货出库（必须审批通过进入待执行）。
    pub fn ensure_outbound_executable(&self, expected_version: u64) -> Result<()> {
        if self.return_mode != ReturnMode::CompanyWarehouseToSupplier {
            return Err(Error::from(crate::error::messages::returns::SUPPLIER_PURCHASE_RETURN_INVALID));
        }
        if self.stable.status() != PurchaseReturnStatus::PendingExecution {
            return Err(Error::from(
                crate::error::messages::returns::ENSURE_OUTBOUND_EXECUTABLE_PURCHASE_RETURN_STATUS_DISALLOWED,
            ));
        }
        if self.base.version != expected_version {
            return Err(Error::from(crate::error::messages::returns::PURCHASE_RETURN_REVISION_CHANGED));
        }
        Ok(())
    }

    /// 标记采购退货单待仓库执行出库（草稿或审批通过后）。
    pub fn mark_pending_execution(&mut self, updated_by: impl Into<String>) -> Result<()> {
        if !matches!(self.stable.status(), PurchaseReturnStatus::Draft | PurchaseReturnStatus::InApproval) {
            return Err(Error::from(
                crate::error::messages::returns::MARK_PENDING_EXECUTION_REQUIRES_PENDING_APPROVAL,
            ));
        }
        self.stable.status = PurchaseReturnStatus::PendingExecution;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 仓库出库或直退/无实物终审后标记采购退货单为已退货。
    pub fn mark_returned(&mut self, updated_by: impl Into<String>) -> Result<()> {
        self.mark_returned_with_note(updated_by, None)
    }

    /// 仓库出库后标记采购退货单为已退货并持久化出库备注。
    pub fn mark_returned_with_note(
        &mut self,
        updated_by: impl Into<String>,
        note: Option<&str>,
    ) -> Result<()> {
        if !matches!(
            self.stable.status(),
            PurchaseReturnStatus::Draft
                | PurchaseReturnStatus::InApproval
                | PurchaseReturnStatus::PendingExecution
        ) {
            return Err(Error::from(
                crate::error::messages::returns::PURCHASE_RETURN_STATUS_RETURN_DISALLOWED,
            ));
        }
        if let Some(trimmed) = note.map(str::trim).filter(|s| !s.is_empty()) {
            if trimmed.len() > 512 {
                return Err(Error::from(crate::error::messages::returns::NOTE_TOO_LONG));
            }
            self.outbound_note = Some(trimmed.to_string());
        }
        self.stable.status = PurchaseReturnStatus::Returned;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 校验采购退货单可手动确认结案（已出库/已退货且乐观锁版本一致）。
    pub fn ensure_completable(&self, expected_version: u64) -> Result<()> {
        if self.return_mode == ReturnMode::DirectToSupplier {
            return Err(Error::from(crate::error::messages::returns::CUSTOMER_SUPPLIER_INVALID));
        }
        if self.stable.status().is_terminal() {
            return Err(Error::from(crate::error::messages::returns::VOID_PURCHASE_RETURN_DUPLICATE));
        }
        if self.stable.status() != PurchaseReturnStatus::Returned {
            return Err(Error::from(crate::error::messages::returns::PURCHASE_RETURN_RETURN_INCOMPLETE));
        }
        if self.base.version != expected_version {
            return Err(Error::from(crate::error::messages::returns::PURCHASE_RETURN_REVISION_CHANGED));
        }
        Ok(())
    }

    /// 校验采购退货单可作废（草稿、已驳回，或公司仓待执行且尚未出库）。
    pub fn ensure_voidable(&self, expected_version: u64) -> Result<()> {
        if self.stable.status().is_terminal() {
            return Err(Error::from(crate::error::messages::returns::VOID_PURCHASE_RETURN_INVALID));
        }
        if self.stable.status() == PurchaseReturnStatus::InApproval {
            return Err(Error::from(crate::error::messages::returns::APPROVAL_PURCHASE_RETURN_INVALID));
        }
        if self.return_mode == ReturnMode::DirectToSupplier
            && !matches!(self.stable.status(), PurchaseReturnStatus::Draft | PurchaseReturnStatus::Rejected)
        {
            return Err(Error::from(crate::error::messages::returns::CUSTOMER_SUPPLIER_DISALLOWED));
        }
        if !matches!(
            self.stable.status(),
            PurchaseReturnStatus::Draft
                | PurchaseReturnStatus::Rejected
                | PurchaseReturnStatus::PendingExecution
        ) {
            return Err(Error::from(crate::error::messages::returns::RETURN_PURCHASE_RETURN_DISALLOWED));
        }
        if self.base.version != expected_version {
            return Err(Error::from(crate::error::messages::returns::PURCHASE_RETURN_REVISION_CHANGED));
        }
        Ok(())
    }

    /// 标记采购退货单已完成。
    pub fn mark_completed(&mut self, updated_by: impl Into<String>) -> Result<()> {
        self.mark_completed_with_note(updated_by, None)
    }

    /// 标记采购退货单已完成并持久化结案备注。
    pub fn mark_completed_with_note(
        &mut self,
        updated_by: impl Into<String>,
        note: Option<&str>,
    ) -> Result<()> {
        if self.stable.status() != PurchaseReturnStatus::Returned {
            return Err(Error::from(
                crate::error::messages::returns::MARK_COMPLETED_WITH_NOTE_REQUIRES_ELIGIBLE_STATE,
            ));
        }
        if let Some(trimmed) = note.map(str::trim).filter(|s| !s.is_empty()) {
            if trimmed.len() > 512 {
                return Err(Error::from(
                    crate::error::messages::returns::MARK_COMPLETED_WITH_NOTE_NOTE_TOO_LONG,
                ));
            }
            self.completion_note = Some(trimmed.to_string());
        }
        self.stable.status = PurchaseReturnStatus::Completed;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 标记采购退货单已作废。
    pub fn mark_voided(&mut self, updated_by: impl Into<String>) -> Result<()> {
        self.mark_voided_with_reason(updated_by, None)
    }

    /// 标记采购退货单已作废并持久化作废原因。
    pub fn mark_voided_with_reason(
        &mut self,
        updated_by: impl Into<String>,
        reason: Option<&str>,
    ) -> Result<()> {
        if !matches!(
            self.stable.status(),
            PurchaseReturnStatus::Draft
                | PurchaseReturnStatus::Rejected
                | PurchaseReturnStatus::PendingExecution
        ) || (self.direct_return.is_some()
            && !matches!(self.stable.status(), PurchaseReturnStatus::Draft | PurchaseReturnStatus::Rejected))
        {
            return Err(Error::from(crate::error::messages::returns::PURCHASE_RETURN_STATUS_DISALLOWED));
        }
        if let Some(trimmed) = reason.map(str::trim).filter(|s| !s.is_empty()) {
            if trimmed.len() > 512 {
                return Err(Error::from(crate::error::messages::returns::VOID_REASON_TOO_LONG));
            }
            self.void_reason = Some(trimmed.to_string());
        }
        self.stable.status = PurchaseReturnStatus::Voided;
        self.stable.touch(updated_by);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> PurchaseReturnOrderData {
        PurchaseReturnOrderData {
            purchase_return_no: " PR-2026-001 ".to_string(),
            purchase_order_id: PurchaseOrderId::new("po-1"),
            sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
            return_mode: ReturnMode::CompanyWarehouseToSupplier,
        }
    }

    #[test]
    fn new_trims_text_fields_and_starts_as_draft() {
        let order = PurchaseReturnOrder::new(PurchaseReturnOrderId::new("pro-1"), data(), "admin-1").unwrap();

        assert_eq!(order.purchase_return_no, "PR-2026-001");
        assert_eq!(order.return_mode, ReturnMode::CompanyWarehouseToSupplier);
        assert_eq!(order.stable.status(), PurchaseReturnStatus::Draft);
        assert!(!order.is_completed());
    }

    #[test]
    fn debit_receipt_requires_returned_state_and_exact_approved_amount() {
        let mut order =
            PurchaseReturnOrder::new(PurchaseReturnOrderId::new("pro-1"), data(), "buyer").unwrap();
        let now = Instant::from_unix_secs(1_700_000_001);
        order.set_debit_plan(Some(Amount::zero()), None, None).unwrap();
        assert!(order.record_debit_posting(Amount::zero(), now).is_err());
        order.mark_returned("warehouse").unwrap();
        assert!(order.record_debit_posting("1".parse().unwrap(), now).is_err());
        order.record_debit_posting(Amount::zero(), now).unwrap();
        assert_eq!(order.debit_posted_at, Some(now));
        assert_eq!(order.debit_posted_amount, Some(Amount::zero()));
        assert!(order.record_debit_posting(Amount::zero(), now).is_err());
    }

    #[test]
    fn new_rejects_blank_no() {
        let blank = PurchaseReturnOrderData { purchase_return_no: "   ".to_string(), ..data() };
        assert!(PurchaseReturnOrder::new(PurchaseReturnOrderId::new("pro-2"), blank, "admin").is_err());

        let overlong = PurchaseReturnOrderData { purchase_return_no: "x".repeat(65), ..data() };
        assert!(PurchaseReturnOrder::new(PurchaseReturnOrderId::new("pro-3"), overlong, "admin").is_err());
    }

    #[test]
    fn update_applies_changes_and_rejects_terminal() {
        let mut order =
            PurchaseReturnOrder::new(PurchaseReturnOrderId::new("pro-1"), data(), "admin-1").unwrap();

        order
            .update(
                PurchaseReturnOrderUpdate {
                    return_mode: Some(ReturnMode::DirectToSupplier),
                    status: Some(PurchaseReturnStatus::Returned),
                    ..Default::default()
                },
                "admin-2",
            )
            .unwrap();
        assert_eq!(order.return_mode, ReturnMode::DirectToSupplier);
        assert_eq!(order.stable.status(), PurchaseReturnStatus::Returned);
        assert_eq!(order.stable.updated_by, "admin-2");
        assert_eq!(order.purchase_return_no, "PR-2026-001", "关键字段不改");

        order
            .update(
                PurchaseReturnOrderUpdate {
                    status: Some(PurchaseReturnStatus::Completed),
                    ..Default::default()
                },
                "admin-2",
            )
            .unwrap();
        assert!(order.is_completed());
        assert!(
            order
                .update(
                    PurchaseReturnOrderUpdate {
                        status: Some(PurchaseReturnStatus::PendingExecution),
                        ..Default::default()
                    },
                    "admin-3",
                )
                .is_err()
        );
    }

    #[test]
    fn enums_serialize_with_stable_codes_and_labels() {
        assert_eq!(serde_json::to_string(&ReturnMode::DirectToSupplier).unwrap(), "\"direct_to_supplier\"");
        assert_eq!(
            serde_json::to_string(&PurchaseReturnStatus::PendingExecution).unwrap(),
            "\"pending_execution\""
        );

        assert_eq!(ReturnMode::CompanyWarehouseToSupplier.label(), "公司仓退供应商");
        assert_eq!(PurchaseReturnStatus::Returned.label(), "已退货");
        assert!(PurchaseReturnStatus::Voided.is_terminal());
        assert!(!PurchaseReturnStatus::Draft.is_terminal());
    }

    #[test]
    fn complete_and_void_guards_and_transitions_for_purchase_return_order() {
        let mut order =
            PurchaseReturnOrder::new(PurchaseReturnOrderId::new("pro-1"), data(), "buyer").unwrap();
        // Draft / PendingExecution 可作废但不可直接完结。
        assert!(order.ensure_completable(order.base.version).is_err());
        assert!(order.ensure_voidable(order.base.version).is_ok());
        assert!(order.ensure_voidable(order.base.version + 1).is_err());

        order
            .update(
                PurchaseReturnOrderUpdate {
                    status: Some(PurchaseReturnStatus::PendingExecution),
                    ..Default::default()
                },
                "buyer",
            )
            .unwrap();
        assert!(order.ensure_voidable(order.base.version).is_ok());

        let mut voided = order.clone();
        voided.mark_voided("buyer").unwrap();
        assert_eq!(voided.stable.status(), PurchaseReturnStatus::Voided);
        assert!(voided.ensure_voidable(voided.base.version).is_err());

        // Returned 不可作废，必须经 complete 完结。
        order
            .update(
                PurchaseReturnOrderUpdate {
                    status: Some(PurchaseReturnStatus::Returned),
                    ..Default::default()
                },
                "warehouse",
            )
            .unwrap();
        assert!(order.ensure_voidable(order.base.version).is_err());
        assert!(order.ensure_completable(order.base.version).is_ok());
        assert!(order.ensure_completable(order.base.version + 1).is_err());

        order.mark_completed("buyer").unwrap();
        assert_eq!(order.stable.status(), PurchaseReturnStatus::Completed);
        assert!(order.ensure_completable(order.base.version).is_err());

        // DirectToSupplier 模式仅允许在 Draft / Rejected（未进入审批前）作废；进入审批或已退货后禁止手动完结和作废。
        let mut direct = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("pro-direct"),
            PurchaseReturnOrderData { return_mode: ReturnMode::DirectToSupplier, ..data() },
            "buyer",
        )
        .unwrap();
        assert!(direct.ensure_voidable(direct.base.version).is_ok());
        direct.start_approval().unwrap();
        assert!(direct.ensure_voidable(direct.base.version).is_err());
        direct
            .update(
                PurchaseReturnOrderUpdate {
                    status: Some(PurchaseReturnStatus::Returned),
                    ..Default::default()
                },
                "buyer",
            )
            .unwrap();
        assert!(direct.ensure_voidable(direct.base.version).is_err());
        assert!(direct.ensure_completable(direct.base.version).is_err());
    }

    #[test]
    fn outbound_can_record_supplier_confirmation_without_wiping_existing() {
        let mut order =
            PurchaseReturnOrder::new(PurchaseReturnOrderId::new("pro-conf"), data(), "buyer").unwrap();
        assert_eq!(order.supplier_confirmation, None);
        order.record_outbound_supplier_confirmation(Some("  供应商确认回执-001  ".into())).unwrap();
        assert_eq!(order.supplier_confirmation.as_deref(), Some("供应商确认回执-001"));
        // 省略或空白时不覆盖已有凭据。
        order.record_outbound_supplier_confirmation(None).unwrap();
        order.record_outbound_supplier_confirmation(Some("   ".into())).unwrap();
        assert_eq!(order.supplier_confirmation.as_deref(), Some("供应商确认回执-001"));
    }
}
