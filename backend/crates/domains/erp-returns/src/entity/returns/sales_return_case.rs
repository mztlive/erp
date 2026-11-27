//! `sales_return_case` 销售退货/拒收处理单（数据模型 §6.11）。
//!
//! 合同 §4.3 签署为 `NO_APPROVAL`：实体只保留业务状态，不得新增审批绑定字段
//! 或审批状态机。`PendingWarehouseAcceptance` / `PendingProcurement` /
//! `PendingFinance` 是履约与执行分工态，不是审批复核态，状态机不受合同
//! §4.4.2 收敛约束。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::stable::StableBase;
use erp_core::common::time::Instant;
use erp_core::ids::{CustomerAcceptanceId, FileAssetId, SalesOrderId, SalesReturnCaseId};
use erp_core::validation::normalize_required_text;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// 退货处理号最大长度。
const RETURN_NO_MAX_LEN: usize = 64;
/// 原因最大长度。
const REASON_MAX_LEN: usize = 512;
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

/// 处理单状态（数据模型 §6.11：草稿、待仓储验收、待采购处理、待财务处理、
/// 处理中、已完成、作废；第 7 章未定义其状态机，固定枚举）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SalesReturnCaseStatus {
    /// 草稿。
    #[default]
    Draft,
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
    /// 原因；`None` 表示不修改。
    pub reason: Option<String>,
    /// 发现时间；`None` 表示不修改。
    pub discovered_at: Option<Instant>,
    /// 退货路线；`None` 表示不修改。
    pub return_route: Option<ReturnRoute>,
    /// 状态；`None` 表示不修改。
    pub status: Option<SalesReturnCaseStatus>,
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
            && self.acceptance_id == other.acceptance_id
            && self.case_type == other.case_type
            && self.resolution_mode == other.resolution_mode
            && self.reason == other.reason
            && self.discovered_at == other.discovered_at
            && self.return_route == other.return_route
            && self.evidence_attachment_ids == other.evidence_attachment_ids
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
            "退货处理号不能为空",
            RETURN_NO_MAX_LEN,
            "退货处理号过长",
        )?;
        let reason = normalize_required_text(data.reason, "原因不能为空", REASON_MAX_LEN, "原因过长")?;
        if data.evidence_attachment_ids.len() > MAX_EVIDENCE_ATTACHMENTS {
            return Err(Error::from("异常凭证附件不能超过 10 份"));
        }
        if data.evidence_attachment_ids.iter().any(|id| id.as_ref().trim().is_empty()) {
            return Err(Error::from("异常凭证附件标识不能为空"));
        }

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(SalesReturnCaseStatus::Draft, created_by),
            return_no,
            sales_order_id: data.sales_order_id,
            acceptance_id: data.acceptance_id,
            case_type: data.case_type,
            resolution_mode: data.resolution_mode,
            reason,
            discovered_at: data.discovered_at,
            return_route: data.return_route,
            evidence_attachment_ids: data.evidence_attachment_ids,
            void_reason: None,
            inspection_note: None,
            completion_note: None,
        })
    }

    /// 根据处置方式、退回路线与当前执行进度推导目标状态。
    pub fn derive_next_status(
        &self,
        all_warehouse_inspected: bool,
        all_reshipped: bool,
    ) -> SalesReturnCaseStatus {
        self.derive_next_status_with_receipt(all_warehouse_inspected, all_warehouse_inspected, all_reshipped)
    }

    /// 根据处置方式、退回路线、仓储验收是否足额收货及补发进度推导目标状态。
    ///
    /// 当退回公司仓发生少收（`!all_warehouse_fully_received`）时，即使补发已全部完成，
    /// 也不得静默自动结案，保持 `Processing` 等待业务核对差异后人工结案。
    pub fn derive_next_status_with_receipt(
        &self,
        all_warehouse_inspected: bool,
        all_warehouse_fully_received: bool,
        all_reshipped: bool,
    ) -> SalesReturnCaseStatus {
        self.derive_next_status_for_return(
            all_warehouse_inspected,
            all_warehouse_fully_received,
            all_reshipped,
            true,
        )
    }

    /// 根据处置方式、退回路线、仓储收货情况、补发进度与是否存在待采购处理环节推导目标状态。
    /// 当 `ReturnRefund` 无需采购侧介入（如纯既有库存仓发或无关联采购单的 `NoPhysicalReturn`）时，直接进入 `PendingFinance`。
    pub fn derive_next_status_for_return(
        &self,
        all_warehouse_inspected: bool,
        all_warehouse_fully_received: bool,
        all_reshipped: bool,
        needs_procurement: bool,
    ) -> SalesReturnCaseStatus {
        if self.return_route == ReturnRoute::CompanyWarehouse && !all_warehouse_inspected {
            return SalesReturnCaseStatus::PendingWarehouseAcceptance;
        }
        match self.resolution_mode {
            ResolutionMode::Reship => {
                if all_reshipped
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
            return Err(Error::from("已完成或作废的处理单不可继续操作"));
        }
        if self.base.version != expected_version {
            return Err(Error::from("处理单版本已变化，请刷新后重试"));
        }
        Ok(())
    }

    /// 记录最近一次仓储验收说明（非空时截断/校验长度并持久化）。
    pub fn record_inspection_note(&mut self, note: Option<&str>) -> Result<()> {
        if let Some(trimmed) = note.map(str::trim).filter(|s| !s.is_empty()) {
            if trimmed.len() > REASON_MAX_LEN {
                return Err(Error::from("验收备注过长"));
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
            return Err(Error::from("已完成或作废的处理单不可重复结案"));
        }
        if let Some(trimmed) = note.map(str::trim).filter(|s| !s.is_empty()) {
            if trimmed.len() > REASON_MAX_LEN {
                return Err(Error::from("结案备注过长"));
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
            return Err(Error::from("已完成或作废的处理单不可作废"));
        }
        if let Some(trimmed) = reason.map(str::trim).filter(|s| !s.is_empty()) {
            if trimmed.len() > REASON_MAX_LEN {
                return Err(Error::from("作废原因过长"));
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
            return Err(Error::from("已完成或作废的处理单不可编辑"));
        }

        if let Some(reason) = update.reason {
            self.reason = normalize_required_text(reason, "原因不能为空", REASON_MAX_LEN, "原因过长")?;
        }
        if let Some(discovered_at) = update.discovered_at {
            self.discovered_at = discovered_at;
        }
        if let Some(return_route) = update.return_route {
            self.return_route = return_route;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> SalesReturnCaseData {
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
        assert!(SalesReturnCaseStatus::Completed.is_terminal());
        assert!(!SalesReturnCaseStatus::Draft.is_terminal());
    }
}
