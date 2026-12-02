//! `sales_return_case` 销售退货/拒收处理单（数据模型 §6.11）。
//!
//! 已接入 BPM 配置化审批（`PROCESS_REQUIRED`）：`Draft` -> `InApproval` ->
//! 审批通过后流转履约执行态（`PendingWarehouseAcceptance` / `PendingProcurement` /
//! `PendingFinance` / `Processing`）；撤回回到 `Draft`，驳回进入 `Rejected`。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::stable::StableBase;
use erp_core::common::time::Instant;
use erp_core::ids::{CustomerAcceptanceId, FileAssetId, PurchaseOrderId, SalesOrderId, SalesReturnCaseId};
use erp_core::money::Amount;
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::common::{ensure_initial_approval, next_approval_version};
use crate::error::messages::sales_return::SALES_RETURN_APPROVAL_STARTED;
mod disposition;

/// 退货处理号最大长度。
const RETURN_NO_MAX_LEN: usize = 64;
/// 原因最大长度。
const REASON_MAX_LEN: usize = 512;
/// 调价说明最大长度。
const ADJUSTMENT_REASON_MAX_LEN: usize = 500;
/// 异常凭证最大附件数。
const MAX_EVIDENCE_ATTACHMENTS: usize = 10;

/// 履约异常/退货处置方式（区分「退货/减量」与「补发/重做」）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionMode {
    /// 退货/减量（退公司仓、直退供应商或无实物退回并走改单/退款）。
    #[default]
    ReturnRefund,
    /// 补发/重做（不改销售单，由采购或仓储补发/重做后客户重新验收）。
    Reship,
}

impl ResolutionMode {
    /// 返回当前取值的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::ReturnRefund => "退货/减量",
            Self::Reship => "补发/重做",
        }
    }

    /// 返回当前取值的稳定代码，供持久化与查询匹配使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ReturnRefund => "return_refund",
            Self::Reship => "reship",
        }
    }
}

/// 退货/拒收处理类型（数据模型 §6.11：退货、拒收、短少、服务不通过）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseType {
    /// 退货。
    Return,
    /// 拒收。
    Reject,
    /// 短少。
    Shortage,
    /// 服务不通过。
    ServiceFailed,
}

impl CaseType {
    /// 返回当前取值的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Return => "退货",
            Self::Reject => "拒收",
            Self::Shortage => "短少",
            Self::ServiceFailed => "服务不通过",
        }
    }

    /// 返回当前取值的稳定代码，供持久化与查询匹配使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Return => "return",
            Self::Reject => "reject",
            Self::Shortage => "shortage",
            Self::ServiceFailed => "service_failed",
        }
    }
}

/// 退货路线（数据模型 §6.11：退公司仓、直退供应商、不发生实物退回）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReturnRoute {
    /// 退公司仓。
    CompanyWarehouse,
    /// 直退供应商。
    DirectToSupplier,
    /// 不发生实物退回。
    NoPhysicalReturn,
}

impl ReturnRoute {
    /// 返回当前取值的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::CompanyWarehouse => "退公司仓",
            Self::DirectToSupplier => "直退供应商",
            Self::NoPhysicalReturn => "不发生实物退回",
        }
    }

    /// 返回当前取值的稳定代码，供持久化与查询匹配使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::CompanyWarehouse => "company_warehouse",
            Self::DirectToSupplier => "direct_to_supplier",
            Self::NoPhysicalReturn => "no_physical_return",
        }
    }
}

/// 处理单状态（数据模型 §6.11：草稿、审批中、已驳回、待仓储验收、待采购处理、待财务处理、
/// 处理中、已完成、作废）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SalesReturnCaseStatus {
    /// 草稿。
    #[default]
    Draft,
    /// 审批中。
    InApproval,
    /// 已驳回。
    Rejected,
    /// 待仓储验收。
    PendingWarehouseAcceptance,
    /// 待采购处理。
    PendingProcurement,
    /// 待财务处理。
    PendingFinance,
    /// 处理中。
    Processing,
    /// 已完成。
    Completed,
    /// 作废。
    Voided,
}

impl SalesReturnCaseStatus {
    /// 返回销售退货单状态的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Draft => "草稿",
            Self::InApproval => "审批中",
            Self::Rejected => "已驳回",
            Self::PendingWarehouseAcceptance => "待仓储验收",
            Self::PendingProcurement => "待采购处理",
            Self::PendingFinance => "待财务处理",
            Self::Processing => "处理中",
            Self::Completed => "已完成",
            Self::Voided => "作废",
        }
    }

    /// 返回销售退货单状态的稳定代码，供持久化与查询匹配使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InApproval => "in_approval",
            Self::Rejected => "rejected",
            Self::PendingWarehouseAcceptance => "pending_warehouse_acceptance",
            Self::PendingProcurement => "pending_procurement",
            Self::PendingFinance => "pending_finance",
            Self::Processing => "processing",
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

/// 销售退货/拒收处理单创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SalesReturnCaseData {
    /// 销售退货/拒收处理号（唯一）。
    pub return_no: String,
    /// 原销售单。
    pub sales_order_id: SalesOrderId,
    /// 验收依据（可选；正向验收后退货时可关联）。
    pub acceptance_id: Option<CustomerAcceptanceId>,
    /// 处理类型。
    pub case_type: CaseType,
    /// 处置方式（补发/重做 或 退货/减量）。
    #[serde(default)]
    pub resolution_mode: ResolutionMode,
    /// 原因。
    pub reason: String,
    /// 发现时间。
    pub discovered_at: Instant,
    /// 退货路线。
    pub return_route: ReturnRoute,
    /// 异常凭证附件（物流截图、破损照、客户沟通记录等，可选，最多 10 份）。
    #[serde(default)]
    pub evidence_attachment_ids: Vec<FileAssetId>,
}

/// 销售退货/拒收处理单更新数据（终态不可编辑）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SalesReturnCaseUpdate {
    /// 处理类型；`None` 表示不修改。
    pub case_type: Option<CaseType>,
    /// 处置方式；`None` 表示不修改。
    pub resolution_mode: Option<ResolutionMode>,
    /// 原因；`None` 表示不修改。
    pub reason: Option<String>,
    /// 发现时间；`None` 表示不修改。
    pub discovered_at: Option<Instant>,
    /// 退货路线；`None` 表示不修改。
    pub return_route: Option<ReturnRoute>,
    /// 异常凭证附件；`None` 表示不修改。
    pub evidence_attachment_ids: Option<Vec<FileAssetId>>,
    /// 拟红字冲减/退款含税总额；`Some(None)` 表示清空，`None` 表示不修改。
    pub credit_amount: Option<Option<Amount>>,
    /// 金额调整说明；`Some(None)` 表示清空，`None` 表示不修改。
    pub amount_adjustment_reason: Option<Option<String>>,
    /// 状态；`None` 表示不修改。
    pub status: Option<SalesReturnCaseStatus>,
}

// An explicit null is a confirmed source. A missing field is a historical case without a source decision.
fn deserialize_purchase_source<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Option<PurchaseOrderId>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::deserialize(deserializer).map(Some)
}

/// 销售退货/拒收处理单实体（处理单主表类，数据模型 §6.11）。
#[derive(Debug, Serialize, Deserialize, Clone, Entity)]
pub struct SalesReturnCase {
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub stable: StableBase<SalesReturnCaseStatus>,
    /// 退货处理号。
    pub return_no: String,
    /// 原销售单。
    pub sales_order_id: SalesOrderId,
    /// 原采购来源。缺字段表示未确认，显式 null 表示已确认自有库存。
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_purchase_source"
    )]
    source_purchase_order_id: Option<Option<PurchaseOrderId>>,
    /// 同批拆单关联号。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_batch_id: Option<String>,
    /// 免供应商追偿确认时间。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplier_recovery_waived_at: Option<Instant>,
    /// 免供应商追偿确认人。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplier_recovery_waived_by: Option<String>,
    /// 免供应商追偿说明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplier_recovery_waived_note: Option<String>,
    /// 执行态采购异常退回原因。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub procurement_return_reason: Option<String>,
    /// 验收依据。
    pub acceptance_id: Option<CustomerAcceptanceId>,
    /// 处理类型。
    pub case_type: CaseType,
    /// 处置方式。
    #[serde(default)]
    pub resolution_mode: ResolutionMode,
    /// 原因。
    pub reason: String,
    /// 发现时间。
    pub discovered_at: Instant,
    /// 退货路线。
    pub return_route: ReturnRoute,
    /// 异常凭证附件。
    #[serde(default)]
    pub evidence_attachment_ids: Vec<FileAssetId>,
    /// 审批提交版本，初值 0。
    #[serde(default)]
    pub approval_subject_version: u32,
    /// 拟红字冲减/退款含税总额（退货/减量模式使用，补发模式为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_amount: Option<Amount>,
    /// 金额调整说明（相对参考单价合计微调时必填）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount_adjustment_reason: Option<String>,
    /// 已过账红字应收金额（阶段 3 写入）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_posted_amount: Option<Amount>,
    /// 已过账红字应收时间（阶段 3 写入）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_posted_at: Option<Instant>,
    /// 少收确认时另行核定金额的说明，审批金额及其说明保持冻结。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_posted_adjustment_reason: Option<String>,
    /// 采购确认留仓自售的时间。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_in_warehouse_confirmed_at: Option<Instant>,
    /// 采购确认留仓自售的操作人。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_in_warehouse_confirmed_by: Option<String>,
    /// 采购确认留仓自售的备注。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_in_warehouse_note: Option<String>,
    /// 作废原因（作废时落盘持久化，历史文档为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub void_reason: Option<String>,
    /// 最近一次仓储验收备注（历史文档为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspection_note: Option<String>,
    /// 结案备注（人工结案时落盘持久化，历史文档为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_note: Option<String>,
}

impl PartialEq for SalesReturnCase {
    // 全字段语义相等。
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.stable.status == other.stable.status
            && self.stable.current_revision_id == other.stable.current_revision_id
            && self.stable.created_by == other.stable.created_by
            && self.stable.updated_by == other.stable.updated_by
            && self.return_no == other.return_no
            && self.sales_order_id == other.sales_order_id
            && self.source_purchase_order_id == other.source_purchase_order_id
            && self.application_batch_id == other.application_batch_id
            && self.supplier_recovery_waived_at == other.supplier_recovery_waived_at
            && self.supplier_recovery_waived_by == other.supplier_recovery_waived_by
            && self.supplier_recovery_waived_note == other.supplier_recovery_waived_note
            && self.procurement_return_reason == other.procurement_return_reason
            && self.acceptance_id == other.acceptance_id
            && self.case_type == other.case_type
            && self.resolution_mode == other.resolution_mode
            && self.reason == other.reason
            && self.discovered_at == other.discovered_at
            && self.return_route == other.return_route
            && self.evidence_attachment_ids == other.evidence_attachment_ids
            && self.approval_subject_version == other.approval_subject_version
            && self.credit_amount == other.credit_amount
            && self.amount_adjustment_reason == other.amount_adjustment_reason
            && self.credit_posted_amount == other.credit_posted_amount
            && self.credit_posted_at == other.credit_posted_at
            && self.credit_posted_adjustment_reason == other.credit_posted_adjustment_reason
            && self.keep_in_warehouse_confirmed_at == other.keep_in_warehouse_confirmed_at
            && self.keep_in_warehouse_confirmed_by == other.keep_in_warehouse_confirmed_by
            && self.keep_in_warehouse_note == other.keep_in_warehouse_note
            && self.void_reason == other.void_reason
            && self.inspection_note == other.inspection_note
            && self.completion_note == other.completion_note
    }
}

impl Eq for SalesReturnCase {}

impl SalesReturnCase {
    /// 创建销售退货/拒收/履约异常处理单。
    pub fn new(
        id: SalesReturnCaseId,
        data: SalesReturnCaseData,
        created_by: impl Into<String>,
    ) -> Result<Self> {
        let return_no = normalize_required_text(
            data.return_no,
            crate::error::messages::returns::RETURN_HANDLE_REQUIRED,
            RETURN_NO_MAX_LEN,
            crate::error::messages::returns::RETURN_HANDLE_TOO_LONG,
        )?;
        let reason = normalize_required_text(
            data.reason,
            crate::error::messages::returns::RETURNS_REASON_REQUIRED,
            REASON_MAX_LEN,
            crate::error::messages::returns::RETURNS_REASON_TOO_LONG,
        )?;
        validate_evidence_attachments(&data.evidence_attachment_ids)?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(SalesReturnCaseStatus::Draft, created_by),
            return_no,
            sales_order_id: data.sales_order_id,
            source_purchase_order_id: None,
            application_batch_id: None,
            supplier_recovery_waived_at: None,
            supplier_recovery_waived_by: None,
            supplier_recovery_waived_note: None,
            procurement_return_reason: None,
            acceptance_id: data.acceptance_id,
            case_type: data.case_type,
            resolution_mode: data.resolution_mode,
            reason,
            discovered_at: data.discovered_at,
            return_route: data.return_route,
            evidence_attachment_ids: data.evidence_attachment_ids,
            approval_subject_version: 0,
            credit_amount: None,
            amount_adjustment_reason: None,
            credit_posted_amount: None,
            credit_posted_at: None,
            credit_posted_adjustment_reason: None,
            keep_in_warehouse_confirmed_at: None,
            keep_in_warehouse_confirmed_by: None,
            keep_in_warehouse_note: None,
            void_reason: None,
            inspection_note: None,
            completion_note: None,
        })
    }

    /// 返回已确认的采购来源，外层为空表示历史单尚未确认。
    pub fn confirmed_purchase_source(&self) -> Option<Option<&PurchaseOrderId>> {
        self.source_purchase_order_id.as_ref().map(Option::as_ref)
    }

    /// 返回已确认的原采购单 ID。
    pub fn source_purchase_order_id(&self) -> Option<&PurchaseOrderId> {
        self.confirmed_purchase_source().flatten()
    }

    /// 保存服务端溯源结果，自有库存持久化为显式 null。
    pub fn set_source_purchase_order(&mut self, po_id: Option<PurchaseOrderId>) {
        self.source_purchase_order_id = Some(po_id);
    }

    /// 根据处置方式、退回路线与补发重新验收进度推导目标状态。
    pub fn derive_next_status(
        &self,
        all_warehouse_inspected: bool,
        reship_and_acceptance_complete: bool,
    ) -> SalesReturnCaseStatus {
        self.derive_next_status_with_receipt(
            all_warehouse_inspected,
            all_warehouse_inspected,
            reship_and_acceptance_complete,
        )
    }

    /// 根据处置方式、退回路线、仓储验收是否足额收货及补发重新验收进度推导目标状态。
    ///
    /// 当退回公司仓发生少收（`!all_warehouse_fully_received`）时，即使补发已全部完成，
    /// 也保持 `Processing` 等待业务核对差异后人工结案。
    pub fn derive_next_status_with_receipt(
        &self,
        all_warehouse_inspected: bool,
        all_warehouse_fully_received: bool,
        reship_and_acceptance_complete: bool,
    ) -> SalesReturnCaseStatus {
        self.derive_next_status_for_return(
            all_warehouse_inspected,
            all_warehouse_fully_received,
            reship_and_acceptance_complete,
            true,
        )
    }

    /// 根据处置方式、退回路线、仓储收货情况、补发进度与是否存在待采购处理环节推导目标状态。
    /// 当 `ReturnRefund` 无需采购侧介入（如纯既有库存仓发或无关联采购单的 `NoPhysicalReturn`）时，直接进入 `PendingFinance`。
    pub fn derive_next_status_for_return(
        &self,
        all_warehouse_inspected: bool,
        all_warehouse_fully_received: bool,
        reship_and_acceptance_complete: bool,
        needs_procurement: bool,
    ) -> SalesReturnCaseStatus {
        if self.return_route == ReturnRoute::CompanyWarehouse && !all_warehouse_inspected {
            return SalesReturnCaseStatus::PendingWarehouseAcceptance;
        }
        match self.resolution_mode {
            ResolutionMode::Reship => {
                if reship_and_acceptance_complete
                    && (self.return_route != ReturnRoute::CompanyWarehouse || all_warehouse_fully_received)
                {
                    SalesReturnCaseStatus::Completed
                } else {
                    SalesReturnCaseStatus::Processing
                }
            },
            ResolutionMode::ReturnRefund => {
                if needs_procurement {
                    SalesReturnCaseStatus::PendingProcurement
                } else {
                    SalesReturnCaseStatus::PendingFinance
                }
            },
        }
    }

    /// 校验乐观锁版本一致且非终态。
    pub fn ensure_mutable_version(&self, expected_version: u64) -> Result<()> {
        if self.stable.status().is_terminal() {
            return Err(Error::from(
                crate::error::messages::returns::ENSURE_MUTABLE_VERSION_VOID_HANDLE_INVALID,
            ));
        }
        if self.base.version != expected_version {
            return Err(Error::from(crate::error::messages::returns::HANDLE_REVISION_CHANGED));
        }
        Ok(())
    }

    /// 校验仍是从未提交审批的初始草稿（用于未提交定义升级）。
    pub fn ensure_initial_approval_state(&self) -> Result<()> {
        ensure_initial_approval(
            self.stable.status() == SalesReturnCaseStatus::Draft,
            self.approval_subject_version,
            SALES_RETURN_APPROVAL_STARTED,
        )
    }

    /// 校验处于可编辑的草稿或已驳回状态且乐观锁版本一致。
    pub fn ensure_editable_draft(&self, expected_version: u64) -> Result<()> {
        if !matches!(self.stable.status(), SalesReturnCaseStatus::Draft | SalesReturnCaseStatus::Rejected) {
            return Err(Error::from(
                crate::error::messages::returns::RETURNS_ENSURE_EDITABLE_DRAFT_REQUIRES_DRAFT,
            ));
        }
        if self.base.version != expected_version {
            return Err(Error::from(crate::error::messages::returns::HANDLE_REVISION_CHANGED));
        }
        Ok(())
    }

    /// 校验当前处于审批中（终审通过前守卫）。
    pub fn ensure_in_approval_for_finalize(&self) -> Result<()> {
        if self.stable.status() != SalesReturnCaseStatus::InApproval {
            return Err(Error::from(crate::error::messages::returns::RETURNS_ENSURE_IN_APPROVAL_FOR_FINALIZE_REQUIRES_PENDING_APPROVAL));
        }
        Ok(())
    }

    /// 提交并启动审批：递增 `approval_subject_version` 并进入 `InApproval`。
    pub fn start_approval(&mut self) -> Result<u32> {
        if !matches!(self.stable.status(), SalesReturnCaseStatus::Draft | SalesReturnCaseStatus::Rejected) {
            return Err(Error::from(
                crate::error::messages::returns::SALES_RETURN_CASE_SUBMISSION_REQUIRES_DRAFT_OR_REJECTED,
            ));
        }
        let next = next_approval_version(self.approval_subject_version)?;
        self.approval_subject_version = next;
        self.stable.status = SalesReturnCaseStatus::InApproval;
        Ok(next)
    }

    /// 撤回审批：回到草稿，`approval_subject_version` 不回退。
    pub fn cancel_approval(&mut self) -> Result<()> {
        if self.stable.status() != SalesReturnCaseStatus::InApproval {
            return Err(Error::from(
                crate::error::messages::returns::SALES_RETURN_CASE_CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL,
            ));
        }
        self.stable.status = SalesReturnCaseStatus::Draft;
        Ok(())
    }

    /// 结束本次审批并标记为已驳回；保持当前内容与版本。
    pub fn reject_approval(&mut self, expected_subject_version: u32) -> Result<()> {
        if self.approval_subject_version != expected_subject_version {
            return Err(Error::from(crate::error::messages::returns::APPROVAL_SUBMISSION_REVISION_CHANGED));
        }
        if self.stable.status() != SalesReturnCaseStatus::InApproval {
            return Err(Error::from(
                crate::error::messages::returns::SALES_RETURN_CASE_REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL,
            ));
        }
        self.stable.status = SalesReturnCaseStatus::Rejected;
        Ok(())
    }

    /// 判断乐观锁版本是否一致。
    pub fn matches_version(&self, expected: u64) -> bool {
        self.base.version == expected
    }

    /// 设置拟红字冲减/退款金额及金额调整说明。
    pub fn set_credit_plan(
        &mut self,
        credit_amount: Option<Amount>,
        amount_adjustment_reason: Option<String>,
    ) -> Result<()> {
        if let Some(amount) = credit_amount
            && amount.to_decimal().is_sign_negative()
        {
            return Err(Error::from(crate::error::messages::returns::SET_CREDIT_PLAN_AMOUNT_DISALLOWED));
        }
        let reason =
            normalize_optional_text(amount_adjustment_reason, "金额调整说明", ADJUSTMENT_REASON_MAX_LEN)?;
        self.credit_amount = credit_amount;
        self.amount_adjustment_reason = reason;
        Ok(())
    }

    /// 记录最近一次仓储验收说明（非空时截断/校验长度并持久化）。
    pub fn record_inspection_note(&mut self, note: Option<&str>) -> Result<()> {
        if let Some(trimmed) = note.map(str::trim).filter(|s| !s.is_empty()) {
            if trimmed.len() > REASON_MAX_LEN {
                return Err(Error::from(crate::error::messages::returns::ACCEPTANCE_NOTE_TOO_LONG));
            }
            self.inspection_note = Some(trimmed.to_string());
        }
        Ok(())
    }

    /// 标记处理单已完成。
    pub fn mark_completed(&mut self, updated_by: impl Into<String>) -> Result<()> {
        self.mark_completed_with_note(updated_by, None)
    }

    /// 标记处理单已完成并持久化结案备注。
    pub fn mark_completed_with_note(
        &mut self,
        updated_by: impl Into<String>,
        note: Option<&str>,
    ) -> Result<()> {
        if self.stable.status().is_terminal() {
            return Err(Error::from(crate::error::messages::returns::VOID_HANDLE_DUPLICATE));
        }
        if let Some(trimmed) = note.map(str::trim).filter(|s| !s.is_empty()) {
            if trimmed.len() > REASON_MAX_LEN {
                return Err(Error::from(
                    crate::error::messages::returns::MARK_COMPLETED_WITH_NOTE_NOTE_TOO_LONG,
                ));
            }
            self.completion_note = Some(trimmed.to_string());
        }
        self.stable.status = SalesReturnCaseStatus::Completed;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 标记处理单已作废。
    pub fn mark_voided(&mut self, updated_by: impl Into<String>) -> Result<()> {
        self.mark_voided_with_reason(updated_by, None)
    }

    /// 标记处理单已作废并持久化作废原因。
    pub fn mark_voided_with_reason(
        &mut self,
        updated_by: impl Into<String>,
        reason: Option<&str>,
    ) -> Result<()> {
        if self.stable.status().is_terminal() {
            return Err(Error::from(crate::error::messages::returns::VOID_HANDLE_INVALID));
        }
        if self.stable.status() == SalesReturnCaseStatus::InApproval {
            return Err(Error::from(crate::error::messages::returns::APPROVAL_SALES_RETURN_INVALID));
        }
        if let Some(trimmed) = reason.map(str::trim).filter(|s| !s.is_empty()) {
            if trimmed.len() > REASON_MAX_LEN {
                return Err(Error::from(crate::error::messages::returns::VOID_REASON_TOO_LONG));
            }
            self.void_reason = Some(trimmed.to_string());
        }
        self.stable.status = SalesReturnCaseStatus::Voided;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 更新退货/拒收处理单。
    pub fn update(&mut self, update: SalesReturnCaseUpdate, updated_by: impl Into<String>) -> Result<()> {
        if self.stable.status().is_terminal() {
            return Err(Error::from(crate::error::messages::returns::UPDATE_VOID_HANDLE_INVALID));
        }

        if let Some(case_type) = update.case_type {
            self.case_type = case_type;
        }
        if let Some(resolution_mode) = update.resolution_mode {
            self.resolution_mode = resolution_mode;
        }
        if let Some(reason) = update.reason {
            self.reason = normalize_required_text(
                reason,
                crate::error::messages::returns::RETURNS_REASON_REQUIRED,
                REASON_MAX_LEN,
                crate::error::messages::returns::RETURNS_REASON_TOO_LONG,
            )?;
        }
        if let Some(discovered_at) = update.discovered_at {
            self.discovered_at = discovered_at;
        }
        if let Some(return_route) = update.return_route {
            self.return_route = return_route;
        }
        if let Some(ids) = update.evidence_attachment_ids {
            validate_evidence_attachments(&ids)?;
            self.evidence_attachment_ids = ids;
        }
        if let Some(credit_amount) = update.credit_amount {
            if let Some(amount) = credit_amount
                && amount.to_decimal().is_sign_negative()
            {
                return Err(Error::from(crate::error::messages::returns::SET_CREDIT_PLAN_AMOUNT_DISALLOWED));
            }
            self.credit_amount = credit_amount;
        }
        if let Some(adjustment_reason) = update.amount_adjustment_reason {
            self.amount_adjustment_reason =
                normalize_optional_text(adjustment_reason, "金额调整说明", ADJUSTMENT_REASON_MAX_LEN)?;
        }
        if let Some(status) = update.status {
            self.stable.status = status;
        }

        self.stable.touch(updated_by);
        Ok(())
    }

    /// 判断处理单是否已完成。
    pub fn is_completed(&self) -> bool {
        self.stable.status() == SalesReturnCaseStatus::Completed
    }
}

fn validate_evidence_attachments(ids: &[FileAssetId]) -> Result<()> {
    if ids.len() > MAX_EVIDENCE_ATTACHMENTS {
        return Err(Error::from(crate::error::messages::returns::ATTACHMENT_FAILED));
    }
    if ids.iter().any(|id| id.as_ref().trim().is_empty()) {
        return Err(Error::from(crate::error::messages::returns::ATTACHMENT_FAILED_REQUIRED));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn data() -> SalesReturnCaseData {
        SalesReturnCaseData {
            return_no: " SR-2026-001 ".to_string(),
            sales_order_id: SalesOrderId::new("so-1"),
            acceptance_id: Some(CustomerAcceptanceId::new("ac-1")),
            case_type: CaseType::Return,
            resolution_mode: ResolutionMode::ReturnRefund,
            reason: " 商品破损 ".to_string(),
            discovered_at: Instant::from_unix_secs(1_700_000_000),
            return_route: ReturnRoute::CompanyWarehouse,
            evidence_attachment_ids: Vec::new(),
        }
    }

    #[test]
    fn new_trims_text_fields_and_starts_as_draft() {
        let case = SalesReturnCase::new(SalesReturnCaseId::new("src-1"), data(), "admin-1").unwrap();

        assert_eq!(case.return_no, "SR-2026-001");
        assert_eq!(case.reason, "商品破损");
        assert_eq!(case.stable.status(), SalesReturnCaseStatus::Draft);
        assert_eq!(case.resolution_mode, ResolutionMode::ReturnRefund);
        assert!(!case.is_completed());
    }

    #[test]
    fn derive_next_status_covers_reship_and_warehouse_return_flows() {
        let reship_no_return = SalesReturnCase::new(
            SalesReturnCaseId::new("src-r1"),
            SalesReturnCaseData {
                resolution_mode: ResolutionMode::Reship,
                return_route: ReturnRoute::NoPhysicalReturn,
                ..data()
            },
            "sales",
        )
        .unwrap();
        assert_eq!(reship_no_return.derive_next_status(false, false), SalesReturnCaseStatus::Processing);
        assert_eq!(reship_no_return.derive_next_status(false, true), SalesReturnCaseStatus::Completed);

        let reship_with_warehouse = SalesReturnCase::new(
            SalesReturnCaseId::new("src-r2"),
            SalesReturnCaseData {
                resolution_mode: ResolutionMode::Reship,
                return_route: ReturnRoute::CompanyWarehouse,
                ..data()
            },
            "sales",
        )
        .unwrap();
        assert_eq!(
            reship_with_warehouse.derive_next_status(false, false),
            SalesReturnCaseStatus::PendingWarehouseAcceptance
        );
        assert_eq!(reship_with_warehouse.derive_next_status(true, false), SalesReturnCaseStatus::Processing);
        assert_eq!(reship_with_warehouse.derive_next_status(true, true), SalesReturnCaseStatus::Completed);
        // 仓储少收（all_warehouse_fully_received = false）时，即使补发全部完成也不得自动结案。
        assert_eq!(
            reship_with_warehouse.derive_next_status_with_receipt(true, false, true),
            SalesReturnCaseStatus::Processing
        );
        assert_eq!(
            reship_with_warehouse.derive_next_status_with_receipt(true, true, true),
            SalesReturnCaseStatus::Completed
        );
    }

    #[test]
    fn new_rejects_blank_no_and_overlong_reason() {
        let blank_no = SalesReturnCaseData { return_no: "   ".to_string(), ..data() };
        assert!(SalesReturnCase::new(SalesReturnCaseId::new("src-2"), blank_no, "admin").is_err());

        let overlong = SalesReturnCaseData { reason: "r".repeat(513), ..data() };
        assert!(SalesReturnCase::new(SalesReturnCaseId::new("src-3"), overlong, "admin").is_err());
    }

    #[test]
    fn update_applies_draft_changes_and_rejects_terminal() {
        let mut case = SalesReturnCase::new(SalesReturnCaseId::new("src-1"), data(), "admin-1").unwrap();

        case.update(
            SalesReturnCaseUpdate {
                reason: Some(" 客户拒收 ".to_string()),
                return_route: Some(ReturnRoute::DirectToSupplier),
                status: Some(SalesReturnCaseStatus::Processing),
                ..Default::default()
            },
            "admin-2",
        )
        .unwrap();
        assert_eq!(case.reason, "客户拒收");
        assert_eq!(case.stable.status(), SalesReturnCaseStatus::Processing);
        assert_eq!(case.stable.updated_by, "admin-2");
        assert_eq!(case.return_no, "SR-2026-001", "关键字段不改");

        case.update(
            SalesReturnCaseUpdate { status: Some(SalesReturnCaseStatus::Completed), ..Default::default() },
            "admin-2",
        )
        .unwrap();
        assert!(case.is_completed());
        assert!(
            case.update(
                SalesReturnCaseUpdate { reason: Some("新原因".to_string()), ..Default::default() },
                "admin-3",
            )
            .is_err()
        );
    }

    #[test]
    fn enums_serialize_with_stable_codes_and_labels() {
        assert_eq!(serde_json::to_string(&CaseType::Shortage).unwrap(), "\"shortage\"");
        assert_eq!(serde_json::to_string(&ResolutionMode::Reship).unwrap(), "\"reship\"");
        assert_eq!(serde_json::to_string(&ReturnRoute::NoPhysicalReturn).unwrap(), "\"no_physical_return\"");
        assert_eq!(
            serde_json::to_string(&SalesReturnCaseStatus::PendingFinance).unwrap(),
            "\"pending_finance\""
        );

        assert_eq!(CaseType::ServiceFailed.label(), "服务不通过");
        assert_eq!(ResolutionMode::Reship.label(), "补发/重做");
        assert_eq!(ReturnRoute::CompanyWarehouse.label(), "退公司仓");
        assert_eq!(SalesReturnCaseStatus::Voided.label(), "作废");
        assert_eq!(SalesReturnCaseStatus::InApproval.label(), "审批中");
        assert_eq!(SalesReturnCaseStatus::Rejected.label(), "已驳回");
        assert!(SalesReturnCaseStatus::Completed.is_terminal());
        assert!(!SalesReturnCaseStatus::Draft.is_terminal());
    }

    #[test]
    fn approval_lifecycle_transitions_and_guards() {
        let mut case = SalesReturnCase::new(SalesReturnCaseId::new("src-app-1"), data(), "sales-1").unwrap();
        assert_eq!(case.approval_subject_version, 0);
        assert!(case.ensure_initial_approval_state().is_ok());

        let v1 = case.start_approval().unwrap();
        assert_eq!(v1, 1);
        assert_eq!(case.stable.status(), SalesReturnCaseStatus::InApproval);
        assert!(case.ensure_initial_approval_state().is_err());
        assert!(case.mark_voided_with_reason("sales-1", Some("误建")).is_err());

        case.cancel_approval().unwrap();
        assert_eq!(case.stable.status(), SalesReturnCaseStatus::Draft);
        assert_eq!(case.approval_subject_version, 1);

        let v2 = case.start_approval().unwrap();
        assert_eq!(v2, 2);
        assert!(case.reject_approval(1).is_err());
        case.reject_approval(2).unwrap();
        assert_eq!(case.stable.status(), SalesReturnCaseStatus::Rejected);
        assert!(case.ensure_editable_draft(case.base.version).is_ok());

        let v3 = case.start_approval().unwrap();
        assert_eq!(v3, 3);
        assert!(case.ensure_in_approval_for_finalize().is_ok());
    }
}
