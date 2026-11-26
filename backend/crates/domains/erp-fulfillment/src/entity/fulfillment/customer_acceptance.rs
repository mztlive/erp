//! `customer_acceptance` / `customer_acceptance_line`：客户验收单及行（数据模型 §6.7）。
//!
//! 合同 §4.3 签署为 `NO_APPROVAL`：实体只保留业务状态，不得新增审批绑定字段
//! 或审批状态机。
//!
//! 状态机按 §7.5：草稿 → 已过账 → 已冲正（`POSTED` 后不可编辑，误录时新增
//! 反向验收及反向分配，不覆盖原行）。非卡券明细只有累计净有效验收通过数量
//! 达到当前有效履约数量时才算履约完成；短少、拒收和服务不通过只记录结果，
//! 不直接改库存、应收或采购。Service 负责加载履约事实与分配，本实体负责草稿/
//! 过账/冲正资格、表头行归属及分配数量守恒。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::state::{DocumentState, ensure_transition};
use erp_core::common::time::Instant;
use erp_core::ids::{
    CustomerAcceptanceId, CustomerAcceptanceLineId, FileAssetId, SalesOrderId, SalesOrderLineId,
};
use erp_core::money::Quantity;
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// 验收单号最大长度。
const ACCEPTANCE_NO_MAX_LEN: usize = 64;
/// 依据说明最大长度。
const REASON_MAX_LEN: usize = 512;

/// 客户验收单状态（数据模型 §6.7：草稿、已过账、已冲正）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CustomerAcceptanceState {
    /// 草稿。
    Draft,
    /// 已过账（不可编辑，误录走反向验收）。
    Posted,
    /// 已冲正（不可逆终态）。
    Reversed,
}

impl CustomerAcceptanceState {
    /// 返回客户验收单状态的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Draft => "草稿",
            Self::Posted => "已过账",
            Self::Reversed => "已冲正",
        }
    }

    /// 返回客户验收单状态的稳定代码，供持久化与查询匹配使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "DRAFT",
            Self::Posted => "POSTED",
            Self::Reversed => "REVERSED",
        }
    }

    /// 编辑入口据此判断是否能继续修改当前记录；仅草稿状态允许。
    pub fn is_editable(&self) -> bool {
        matches!(self, Self::Draft)
    }
}

impl DocumentState for CustomerAcceptanceState {
    // 固定邻接矩阵（§7.5 定向链，`REVERSED` 为不可逆终态）。
    // `Draft` 只允许进入 `Posted`；`Posted` 只允许进入 `Reversed`；`Reversed` 没有后继。
    fn allowed_next(self) -> &'static [Self] {
        match self {
            Self::Draft => &[Self::Posted],
            Self::Posted => &[Self::Reversed],
            Self::Reversed => &[],
        }
    }
}

/// 验收结果（数据模型 §6.7：通过、短少、拒收、服务不通过）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AcceptanceResult {
    /// 通过。
    Passed,
    /// 短少。
    Shortage,
    /// 拒收。
    Rejected,
    /// 服务不通过。
    ServiceFailed,
}

impl AcceptanceResult {
    /// 返回客户验收结果的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Passed => "通过",
            Self::Shortage => "短少",
            Self::Rejected => "拒收",
            Self::ServiceFailed => "服务不通过",
        }
    }

    /// 返回客户验收结果的稳定代码，供持久化与查询匹配使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Passed => "PASSED",
            Self::Shortage => "SHORTAGE",
            Self::Rejected => "REJECTED",
            Self::ServiceFailed => "SERVICE_FAILED",
        }
    }
}

/// 客户验收单创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomerAcceptanceData {
    /// 客户验收单号（全局唯一）。
    pub acceptance_no: String,
    /// 销售单。
    pub sales_order_id: SalesOrderId,
    /// 验收时间。
    pub accepted_at: Instant,
    /// 验收结果。
    pub result: AcceptanceResult,
    /// 签收单凭证；历史记录可为空，新签收过账时必填。
    #[serde(default)]
    pub evidence_attachment_id: Option<FileAssetId>,
}

/// 客户验收单更新数据（仅草稿可更新）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomerAcceptanceUpdate {
    /// 验收时间；`None` 表示不修改。
    pub accepted_at: Option<Instant>,
    /// 验收结果；`None` 表示不修改。
    pub result: Option<AcceptanceResult>,
    /// 签收单凭证；`None` 表示不修改。
    pub evidence_attachment_id: Option<FileAssetId>,
}

/// 客户验收单实体（数据模型 §6.7 表头）。
///
/// `reversal_of_acceptance_id` 记录误录验收的反向事实（可空），由冲正动作写入；
/// 已过账/已冲正不设业务软删除（§4.5.1）。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct CustomerAcceptance {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 客户验收单号。
    pub acceptance_no: String,
    /// 销售单。
    pub sales_order_id: SalesOrderId,
    /// 验收时间。
    pub accepted_at: Instant,
    /// 验收结果。
    pub result: AcceptanceResult,
    /// 签收单凭证；历史记录可为空，新签收过账时必填。
    #[serde(default)]
    pub evidence_attachment_id: Option<FileAssetId>,
    /// 当前状态。
    pub status: CustomerAcceptanceState,
    /// 误录验收的反向事实。
    pub reversal_of_acceptance_id: Option<CustomerAcceptanceId>,
}

impl CustomerAcceptance {
    /// 创建客户验收单（初始状态为草稿）。
    /// 完成验收单号规范化。
    /// 返回新建的验收单实体。
    /// `id` 为实体主键（`erp_core::ids::CustomerAcceptanceId`）。
    /// 验收单号为空或超长时返回错误。
    pub fn new(id: CustomerAcceptanceId, data: CustomerAcceptanceData) -> Result<Self> {
        let acceptance_no = normalize_required_text(
            data.acceptance_no,
            "客户验收单号不能为空",
            ACCEPTANCE_NO_MAX_LEN,
            "客户验收单号过长",
        )?;
        Ok(Self {
            base: BaseModel::new(id.to_string()),
            acceptance_no,
            sales_order_id: data.sales_order_id,
            accepted_at: data.accepted_at,
            result: data.result,
            evidence_attachment_id: data.evidence_attachment_id,
            status: CustomerAcceptanceState::Draft,
            reversal_of_acceptance_id: None,
        })
    }

    /// 更新客户验收单（仅草稿）。
    /// 已过账验收不可编辑（§6.7），误录时新增反向验收及反向分配。
    /// 状态不可编辑，或签收凭证身份为空白时返回错误。
    pub fn update(&mut self, update: CustomerAcceptanceUpdate) -> Result<()> {
        self.ensure_editable()?;
        if let Some(id) = update.evidence_attachment_id {
            if id.as_ref().trim().is_empty() {
                return Err(Error::from("请上传签收单凭证（图片或 PDF）"));
            }
            self.evidence_attachment_id = Some(id);
        }
        if let Some(accepted_at) = update.accepted_at {
            self.accepted_at = accepted_at;
        }
        if let Some(result) = update.result {
            self.result = result;
        }
        Ok(())
    }

    /// 读取新签收必须提供的凭证身份。
    /// 返回非空的签收单文件资产身份。
    /// 缺少凭证或身份为空时拒绝签收。
    pub fn require_evidence(&self) -> Result<&FileAssetId> {
        self.evidence_attachment_id
            .as_ref()
            .filter(|id| !id.as_ref().trim().is_empty())
            .ok_or_else(|| Error::from("请上传签收单凭证（图片或 PDF）"))
    }

    /// 判断既有验收单是否属于同一业务身份。
    /// 销售单一致，且提供单号时单号也一致，返回 `true`。
    /// `sales_order_id` 为请求声明的销售单；`acceptance_no` 为请求可选的验收单号。
    pub fn matches_business_identity(
        &self,
        sales_order_id: &SalesOrderId,
        acceptance_no: Option<&str>,
    ) -> bool {
        self.sales_order_id == *sales_order_id
            && acceptance_no.is_none_or(|acceptance_no| self.acceptance_no == acceptance_no)
    }

    /// 判断验收单是否已经过账。
    /// 状态为 `Posted` 时返回 `true`。
    pub fn is_posted(&self) -> bool {
        self.status == CustomerAcceptanceState::Posted
    }

    /// 校验已有验收草稿可按期望版本完整替换。
    /// 草稿且版本一致时返回 `Ok(())`。
    /// `expected_version` 为调用方提交的乐观锁版本。
    /// 状态或版本不满足时返回错误。
    pub fn ensure_draft_version(&self, expected_version: u64) -> Result<()> {
        if self.status != CustomerAcceptanceState::Draft {
            return Err(Error::from("只有草稿状态的客户验收单可以登记"));
        }
        if self.base.version != expected_version {
            return Err(Error::from("客户验收草稿已变化，请刷新后重试"));
        }
        Ok(())
    }

    /// 校验验收单仍为草稿。
    /// 草稿状态返回 `Ok(())`。
    /// 非草稿状态返回错误。
    pub fn ensure_draft(&self) -> Result<()> {
        if self.status != CustomerAcceptanceState::Draft {
            return Err(Error::from("只有草稿状态的客户验收单可以过账"));
        }
        Ok(())
    }

    /// 校验已加载验收行完整且全部归属本单。
    /// 至少一行且全部行归属本单时返回 `Ok(())`。
    /// `lines` 为已在事务内加载的验收行。
    /// 空行或行表头关联不一致时返回错误。
    pub fn ensure_posting_lines(&self, lines: &[CustomerAcceptanceLine]) -> Result<()> {
        if lines.is_empty() {
            return Err(Error::from("客户验收单没有行，无法过账"));
        }
        if lines.iter().any(|line| line.customer_acceptance_id.as_ref() != self.base.id) {
            return Err(Error::from("客户验收行与验收单关联不一致"));
        }
        Ok(())
    }

    /// 校验验收单可按期望版本冲正。
    /// 已过账且版本一致时返回 `Ok(())`。
    /// `expected_version` 为调用方提交的乐观锁版本。
    /// 状态或版本不满足时返回错误。
    pub fn ensure_reversible(&self, expected_version: u64) -> Result<()> {
        if self.base.version != expected_version {
            return Err(Error::from("数据已被其他请求修改，请刷新后重试"));
        }
        if self.status != CustomerAcceptanceState::Posted {
            return Err(Error::from("只有已过账的客户验收单可以冲正"));
        }
        Ok(())
    }

    /// 过账验收（草稿 → 已过账）。
    /// 过账时写 `acceptance_fulfillment_allocation` 的 `APPLY`/`REVERSE` 并重算两侧净数量上限——由 P3 在过账事务中完成（§8.2 第 5 条）。
    /// 迁移成功返回 `Ok(())`。已过账再次过账按幂等成功。
    /// 已冲正不能过账时返回错误。
    pub fn mark_posted(&mut self) -> Result<()> {
        ensure_transition(self.status, CustomerAcceptanceState::Posted)?;
        self.status = CustomerAcceptanceState::Posted;
        Ok(())
    }

    /// 冲正验收（已过账 → 已冲正，终态）。
    /// 误录时新增反向验收及反向分配，不覆盖原行（§6.7）；本方法登记反向验收单引用并迁移状态，反向分配由 P3 形成。
    /// `reversal_of_acceptance_id` 为反向验收单主键。
    /// 当前状态不允许迁移到已冲正，或反向验收引用与自身相同时返回错误。已冲正再次冲正不因状态失败。
    pub fn reverse(&mut self, reversal_of_acceptance_id: CustomerAcceptanceId) -> Result<()> {
        ensure_transition(self.status, CustomerAcceptanceState::Reversed)?;
        if reversal_of_acceptance_id.as_ref() == self.base.id {
            return Err(Error::from("反向验收不能引用自身"));
        }

        self.reversal_of_acceptance_id = Some(reversal_of_acceptance_id);
        self.status = CustomerAcceptanceState::Reversed;
        Ok(())
    }

    /// 编辑入口据此判断是否能继续修改当前记录；仅草稿状态允许。
    pub fn is_editable(&self) -> bool {
        self.status.is_editable()
    }

    // 校验当前状态可编辑。
    // 已过账/已冲正的验收单不可编辑时返回错误。
    fn ensure_editable(&self) -> Result<()> {
        if !self.is_editable() {
            return Err(Error::from("已过账或已冲正的客户验收单不可编辑"));
        }
        Ok(())
    }
}

/// 客户验收行创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomerAcceptanceLineData {
    /// 验收单。
    pub customer_acceptance_id: CustomerAcceptanceId,
    /// 稳定行号（单内从 1 递增）。
    pub line_no: u32,
    /// 验收明细。
    pub sales_order_line_id: SalesOrderLineId,
    /// 通过数量。
    pub accepted_quantity: Quantity,
    /// 短少数量。
    pub short_quantity: Quantity,
    /// 拒收数量。
    pub rejected_quantity: Quantity,
    /// 依据说明。
    pub reason: Option<String>,
    /// 业务凭证。
    pub evidence_attachment_id: Option<FileAssetId>,
}

/// 客户验收行实体（数据模型 §6.7 行）。
///
/// 三个结果数量均不得为负；短少、拒收和服务不通过只记录结果，不直接改库存、
/// 应收或采购。Service 加载分配后，由本实体校验分配合计等于通过数量，并校验
/// 履约事实销售明细与验收行一致。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct CustomerAcceptanceLine {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 验收单。
    pub customer_acceptance_id: CustomerAcceptanceId,
    /// 稳定行号。
    pub line_no: u32,
    /// 验收明细。
    pub sales_order_line_id: SalesOrderLineId,
    /// 通过数量。
    pub accepted_quantity: Quantity,
    /// 短少数量。
    pub short_quantity: Quantity,
    /// 拒收数量。
    pub rejected_quantity: Quantity,
    /// 依据说明。
    pub reason: Option<String>,
    /// 业务凭证。
    pub evidence_attachment_id: Option<FileAssetId>,
}

impl CustomerAcceptanceLine {
    /// 创建客户验收行。
    /// 完成行号、依据说明规范化与数量非负校验。行级约束 `(customer_acceptance_id, line_no)` 唯一由唯一索引保证；验收单已过账后行不可再变更由 P3 按表头状态把关（§6.7）。
    /// 返回新建的验收行实体。
    /// `id` 为实体主键（`erp_core::ids::CustomerAcceptanceLineId`）。
    /// 行号小于 1、结果数量为负或依据说明超长时返回错误。
    pub fn new(id: CustomerAcceptanceLineId, data: CustomerAcceptanceLineData) -> Result<Self> {
        let reason = normalize_optional_text(data.reason, "依据说明", REASON_MAX_LEN)?;
        if data.line_no < 1 {
            return Err(Error::from("行号必须从 1 开始"));
        }
        if data.accepted_quantity.to_decimal() < rust_decimal::Decimal::ZERO
            || data.short_quantity.to_decimal() < rust_decimal::Decimal::ZERO
            || data.rejected_quantity.to_decimal() < rust_decimal::Decimal::ZERO
        {
            return Err(Error::from("验收行结果数量不得为负"));
        }
        if data.accepted_quantity.to_decimal() == rust_decimal::Decimal::ZERO
            && data.short_quantity.to_decimal() == rust_decimal::Decimal::ZERO
            && data.rejected_quantity.to_decimal() == rust_decimal::Decimal::ZERO
        {
            return Err(Error::from("验收行通过、短少和拒收数量不能同时为 0"));
        }

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            customer_acceptance_id: data.customer_acceptance_id,
            line_no: data.line_no,
            sales_order_line_id: data.sales_order_line_id,
            accepted_quantity: data.accepted_quantity,
            short_quantity: data.short_quantity,
            rejected_quantity: data.rejected_quantity,
            reason,
            evidence_attachment_id: data.evidence_attachment_id,
        })
    }

    /// 是否存在正数通过数量；有通过数量时必须携带履约分配。
    pub fn has_positive_accepted(&self) -> bool {
        self.accepted_quantity.to_decimal() > rust_decimal::Decimal::ZERO
    }

    /// 是否存在短少或拒收异常数量。
    pub fn has_exception(&self) -> bool {
        self.short_quantity.to_decimal() > rust_decimal::Decimal::ZERO
            || self.rejected_quantity.to_decimal() > rust_decimal::Decimal::ZERO
    }

    /// 校验验收行至少存在一项正数结果数量（通过、短少或拒收）。
    pub fn ensure_has_outcome(&self) -> Result<()> {
        if !self.has_positive_accepted() && !self.has_exception() {
            return Err(Error::from("验收行通过、短少和拒收数量不能同时为 0"));
        }
        Ok(())
    }

    /// 校验履约分配合计等于本行通过数量。
    /// 分配合计守恒时返回 `Ok(())`。
    /// `allocated_quantities` 为本行全部拟应用分配数量。
    /// 数量求和失败或合计不等于通过数量时返回错误。
    pub fn ensure_allocation_conserved<I>(&self, allocated_quantities: I) -> Result<()>
    where
        I: IntoIterator<Item = Quantity>,
    {
        let total =
            allocated_quantities.into_iter().try_fold(rust_decimal::Decimal::ZERO, |total, quantity| {
                Quantity::try_from(total + quantity.to_decimal())
                    .map(|quantity| quantity.to_decimal())
                    .map_err(|error| Error::from(error.to_string()))
            })?;
        if total != self.accepted_quantity.to_decimal() {
            return Err(Error::from("验收行分配合计必须等于通过数量"));
        }
        Ok(())
    }
    /// 校验过账分配与草稿验收行一一对应：有通过数量的行必须携带分配，纯异常行（0 通过）不得携带分配（§8.2 第 5 条「锁定验收行」）。
    /// 纯规则：只比较销售明细归属与每行分配条数，不触 I/O；DTO 形态由 Service 投影为 `(销售明细, 分配条数)` 对后传入，本方法不依赖 DTO 类型。
    /// 一致返回 `Ok(())`。
    /// `lines` 为草稿验收行；`inputs` 为（销售明细，分配条数）对。
    /// 行数不一致、某行缺失、有通过数量的行分配为空，或纯异常行错误携带分配时返回错误。
    pub fn ensure_post_inputs_match(lines: &[Self], inputs: &[(SalesOrderLineId, usize)]) -> Result<()> {
        if lines.len() != inputs.len() {
            return Err(Error::from("过账分配与验收行数量不一致"));
        }
        for line in lines {
            line.ensure_has_outcome()?;
            let count = inputs
                .iter()
                .find(|(sales_order_line_id, _)| *sales_order_line_id == line.sales_order_line_id)
                .map(|(_, count)| *count)
                .ok_or_else(|| Error::from("过账分配缺少验收行"))?;
            if line.has_positive_accepted() {
                if count == 0 {
                    return Err(Error::from("验收行缺少履约分配"));
                }
            } else if count > 0 {
                return Err(Error::from("无通过数量的异常验收行不能包含履约分配"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::str::FromStr;

    use erp_core::ids::CustomerAcceptanceId;

    use super::*;

    pub(crate) fn data() -> CustomerAcceptanceData {
        CustomerAcceptanceData {
            acceptance_no: " CA-2026-001 ".to_string(),
            sales_order_id: SalesOrderId::new("so-1"),
            accepted_at: Instant::from_unix_secs(1_700_000_000),
            result: AcceptanceResult::Passed,
            evidence_attachment_id: None,
        }
    }

    #[test]
    fn signature_requires_non_blank_evidence_and_keeps_legacy_readable() {
        let mut acceptance =
            CustomerAcceptance::new(CustomerAcceptanceId::new("acceptance-1"), data()).unwrap();
        assert!(acceptance.require_evidence().is_err());
        acceptance.evidence_attachment_id = Some(FileAssetId::new("  "));
        assert!(acceptance.require_evidence().is_err());

        acceptance
            .update(CustomerAcceptanceUpdate {
                evidence_attachment_id: Some(FileAssetId::new("file-signature")),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(acceptance.require_evidence().unwrap().as_ref(), "file-signature");

        let mut legacy = serde_json::to_value(&acceptance).unwrap();
        legacy.as_object_mut().unwrap().remove("evidence_attachment_id");
        let decoded: CustomerAcceptance = serde_json::from_value(legacy).unwrap();
        assert!(decoded.evidence_attachment_id.is_none());
    }

    #[test]
    fn invalid_signature_update_keeps_draft_unchanged() {
        let mut acceptance =
            CustomerAcceptance::new(CustomerAcceptanceId::new("acceptance-1"), data()).unwrap();
        let original = acceptance.clone();
        assert!(
            acceptance
                .update(CustomerAcceptanceUpdate {
                    accepted_at: Some(Instant::now()),
                    evidence_attachment_id: Some(FileAssetId::new("  ")),
                    ..Default::default()
                })
                .is_err()
        );
        assert_eq!(acceptance, original);
    }

    fn line_data() -> CustomerAcceptanceLineData {
        CustomerAcceptanceLineData {
            customer_acceptance_id: CustomerAcceptanceId::new("acceptance-1"),
            line_no: 1,
            sales_order_line_id: SalesOrderLineId::new("so-line-1"),
            accepted_quantity: Quantity::from_str("9").unwrap(),
            short_quantity: Quantity::from_str("1").unwrap(),
            rejected_quantity: Quantity::from_str("0").unwrap(),
            reason: Some(" 部分短少 ".to_string()),
            evidence_attachment_id: None,
        }
    }

    // 验证单号规范化、初始草稿、过账与冲正（登记反向验收）全链路。
    #[test]
    fn new_normalizes_no_and_drives_state_machine() {
        let mut acceptance =
            CustomerAcceptance::new(CustomerAcceptanceId::new("acceptance-1"), data()).unwrap();
        assert_eq!(acceptance.acceptance_no, "CA-2026-001");
        assert_eq!(acceptance.status, CustomerAcceptanceState::Draft);
        assert!(acceptance.reversal_of_acceptance_id.is_none());

        acceptance.mark_posted().unwrap();
        assert_eq!(acceptance.status, CustomerAcceptanceState::Posted);

        acceptance.reverse(CustomerAcceptanceId::new("acceptance-2")).unwrap();
        assert_eq!(acceptance.status, CustomerAcceptanceState::Reversed);
        assert_eq!(acceptance.reversal_of_acceptance_id.unwrap().as_ref(), "acceptance-2");
    }

    // 验证必填空（单号空白）、超长、反向验收引用自身。
    #[test]
    fn new_rejects_invalid_inputs() {
        let blank_no = CustomerAcceptanceData { acceptance_no: "  ".to_string(), ..data() };
        assert!(CustomerAcceptance::new(CustomerAcceptanceId::new("a2"), blank_no).is_err());

        let overlong_no = CustomerAcceptanceData { acceptance_no: "x".repeat(65), ..data() };
        assert!(CustomerAcceptance::new(CustomerAcceptanceId::new("a3"), overlong_no).is_err());

        let mut acceptance = CustomerAcceptance::new(CustomerAcceptanceId::new("a4"), data()).unwrap();
        assert!(acceptance.reverse(CustomerAcceptanceId::new("a4")).is_err(), "不能引用自身");
        assert!(acceptance.reverse(CustomerAcceptanceId::new("other")).is_err(), "草稿不能冲正");
    }

    // 验证合法迁移、非法迁移和终态边界（含幂等迁移）。
    #[test]
    fn state_machine_directed_edges() {
        let mut acceptance = CustomerAcceptance::new(CustomerAcceptanceId::new("a5"), data()).unwrap();
        assert!(
            acceptance
                .update(CustomerAcceptanceUpdate {
                    result: Some(AcceptanceResult::Shortage),
                    ..Default::default()
                })
                .is_ok()
        );
        assert_eq!(acceptance.result, AcceptanceResult::Shortage);

        acceptance.mark_posted().unwrap();
        // from == to 幂等迁移恒合法（state.rs 契约）；POSTED 不可编辑由 update 把关。
        assert!(acceptance.mark_posted().is_ok());
        assert!(acceptance.update(CustomerAcceptanceUpdate::default()).is_err(), "已过账不可编辑");

        assert!(acceptance.reverse(CustomerAcceptanceId::new("a6")).is_ok());
        assert!(
            acceptance.reverse(CustomerAcceptanceId::new("a7")).is_ok(),
            "REVERSED 幂等迁移合法，且无法迁移到其他状态"
        );

        assert!(ensure_transition(CustomerAcceptanceState::Draft, CustomerAcceptanceState::Posted).is_ok());
        assert!(
            ensure_transition(CustomerAcceptanceState::Posted, CustomerAcceptanceState::Reversed).is_ok()
        );
        assert!(
            ensure_transition(CustomerAcceptanceState::Draft, CustomerAcceptanceState::Reversed).is_err()
        );
        assert!(
            ensure_transition(CustomerAcceptanceState::Reversed, CustomerAcceptanceState::Posted).is_err()
        );
        assert!(ensure_transition(CustomerAcceptanceState::Draft, CustomerAcceptanceState::Draft).is_ok());
    }

    // 验证验收行创建成功，说明规范化。
    #[test]
    fn line_new_succeeds() {
        let line = CustomerAcceptanceLine::new(CustomerAcceptanceLineId::new("cl-1"), line_data()).unwrap();
        assert_eq!(line.reason.as_deref(), Some("部分短少"));
        assert_eq!(line.accepted_quantity, Quantity::from_str("9").unwrap());
    }

    // 验证过账规则校验业务身份、版本、表头行归属、分配守恒与冲正资格。
    #[test]
    fn posting_rules_validate_status_version_association_and_allocation_total() {
        let mut acceptance =
            CustomerAcceptance::new(CustomerAcceptanceId::new("acceptance-1"), data()).unwrap();
        let line =
            CustomerAcceptanceLine::new(CustomerAcceptanceLineId::new("line-posting"), line_data()).unwrap();

        assert!(acceptance.matches_business_identity(&SalesOrderId::new("so-1"), Some("CA-2026-001"),));
        assert!(!acceptance.matches_business_identity(&SalesOrderId::new("other-order"), None));
        assert!(!acceptance.matches_business_identity(&SalesOrderId::new("so-1"), Some("other-no")));

        assert!(acceptance.ensure_draft_version(acceptance.base.version).is_ok());
        assert!(acceptance.ensure_draft_version(acceptance.base.version + 1).is_err());
        assert!(acceptance.ensure_draft().is_ok());

        assert!(acceptance.ensure_posting_lines(&[]).is_err());
        assert!(acceptance.ensure_posting_lines(std::slice::from_ref(&line)).is_ok());
        let foreign_line = CustomerAcceptanceLine::new(
            CustomerAcceptanceLineId::new("foreign-line"),
            CustomerAcceptanceLineData {
                customer_acceptance_id: CustomerAcceptanceId::new("other-acceptance"),
                ..line_data()
            },
        )
        .unwrap();
        assert!(acceptance.ensure_posting_lines(std::slice::from_ref(&foreign_line)).is_err());

        assert!(line.ensure_allocation_conserved([Quantity::from_str("9").unwrap()]).is_ok());
        assert!(line.ensure_allocation_conserved([Quantity::from_str("8").unwrap()]).is_err());

        acceptance.mark_posted().unwrap();
        assert!(acceptance.ensure_draft().is_err());
        assert!(acceptance.ensure_draft_version(acceptance.base.version).is_err());
        assert!(acceptance.ensure_reversible(acceptance.base.version + 1).is_err());
        assert!(acceptance.ensure_reversible(acceptance.base.version).is_ok());
    }

    #[test]
    fn line_rejects_quantity_violations() {
        let negative =
            CustomerAcceptanceLineData { short_quantity: Quantity::from_str("-1").unwrap(), ..line_data() };
        assert!(CustomerAcceptanceLine::new(CustomerAcceptanceLineId::new("cl-2"), negative).is_err());

        let zero_line = CustomerAcceptanceLineData {
            accepted_quantity: Quantity::from_str("0").unwrap(),
            short_quantity: Quantity::from_str("0").unwrap(),
            rejected_quantity: Quantity::from_str("0").unwrap(),
            ..line_data()
        };
        assert!(CustomerAcceptanceLine::new(CustomerAcceptanceLineId::new("cl-zero"), zero_line).is_err());

        let zero_line_no = CustomerAcceptanceLineData { line_no: 0, ..line_data() };
        assert!(CustomerAcceptanceLine::new(CustomerAcceptanceLineId::new("cl-3"), zero_line_no).is_err());

        let overlong_reason = CustomerAcceptanceLineData { reason: Some("x".repeat(513)), ..line_data() };
        assert!(CustomerAcceptanceLine::new(CustomerAcceptanceLineId::new("cl-4"), overlong_reason).is_err());
    }

    // 验证过账行匹配纯规则：有通过数量须有分配；0 通过的纯短少/拒收行允许空分配且禁止非空分配。
    #[test]
    fn post_inputs_match_covers_count_missing_and_empty() {
        use std::str::FromStr;

        use erp_core::ids::{CustomerAcceptanceLineId, SalesOrderLineId};
        use erp_core::money::Quantity;

        use crate::entity::fulfillment::{CustomerAcceptanceLine, CustomerAcceptanceLineData};

        fn line(id: &str, sales_line: &str, accepted: &str, short: &str) -> CustomerAcceptanceLine {
            CustomerAcceptanceLine::new(
                CustomerAcceptanceLineId::new(id),
                CustomerAcceptanceLineData {
                    customer_acceptance_id: crate::entity::fulfillment::CustomerAcceptanceId::new("a-1"),
                    line_no: 1,
                    sales_order_line_id: SalesOrderLineId::new(sales_line),
                    accepted_quantity: Quantity::from_str(accepted).unwrap(),
                    short_quantity: Quantity::from_str(short).unwrap(),
                    rejected_quantity: Quantity::from_str("0").unwrap(),
                    reason: None,
                    evidence_attachment_id: None,
                },
            )
            .unwrap()
        }

        let lines = vec![line("l-1", "so-1", "2", "0")];
        assert!(
            CustomerAcceptanceLine::ensure_post_inputs_match(&lines, &[(SalesOrderLineId::new("so-1"), 1)])
                .is_ok()
        );
        assert!(CustomerAcceptanceLine::ensure_post_inputs_match(&lines, &[]).is_err());
        assert!(
            CustomerAcceptanceLine::ensure_post_inputs_match(&lines, &[(SalesOrderLineId::new("other"), 1)])
                .is_err()
        );
        assert!(
            CustomerAcceptanceLine::ensure_post_inputs_match(&lines, &[(SalesOrderLineId::new("so-1"), 0)])
                .is_err()
        );

        let full_short = vec![line("l-2", "so-2", "0", "1")];
        assert!(
            CustomerAcceptanceLine::ensure_post_inputs_match(
                &full_short,
                &[(SalesOrderLineId::new("so-2"), 0)],
            )
            .is_ok()
        );
        assert!(
            CustomerAcceptanceLine::ensure_post_inputs_match(
                &full_short,
                &[(SalesOrderLineId::new("so-2"), 1)],
            )
            .is_err()
        );
        assert!(full_short[0].ensure_allocation_conserved(std::iter::empty()).is_ok());
    }
}
