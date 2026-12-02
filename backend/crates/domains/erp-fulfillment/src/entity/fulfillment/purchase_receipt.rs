//! `purchase_receipt` / `purchase_receipt_line`：采购入库单及行（数据模型 §6.7）。
//!
//! 合同 §4.3 签署为 `NO_APPROVAL`：实体只保留业务状态，不得新增审批绑定字段
//! 或审批状态机。
//!
//! 状态机按 §7.5（库存入库 DRAFT → POSTED → REVERSED，含终态 REVERSED）；
//! `POSTED` 后不可编辑，纠错只能冲正或采购退货。Service 加载采购版本、付款和
//! 分配数据，本模块校验过账资格、超收上限、预占分摊与履约进度。
//! 公共字段按 §6.7 字典精确建模（`posted_at`/`posted_by`），组合 `BaseModel`。

use std::collections::HashMap;

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::state::{DocumentState, ensure_transition};
use erp_core::common::time::Instant;
use erp_core::ids::{
    PurchaseOrderId, PurchaseOrderRevisionLineId, PurchaseReceiptId, PurchaseReceiptLineId, SalesOrderLineId,
    SalesOrderRevisionLineId, WarehouseId,
};
use erp_core::money::{Amount, Quantity, round_to_cent};
use erp_core::validation::normalize_required_text;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::entity::facts::{
    PrepaymentRequirementFact as PaymentTermSnapshot, PurchaseAllocationFact as PurchaseLineSalesAllocation,
    PurchaseOrderStatusFact as PurchaseOrderStatus, PurchaseRevisionLineFact as PurchaseOrderRevisionLine,
    ReceiptFulfillmentProgress as ProgressStatus,
};

/// 入库单号最大长度。
const RECEIPT_NO_MAX_LEN: usize = 64;
/// 经办人标识最大长度。
const ACTOR_MAX_LEN: usize = 128;

/// 采购来源履约的纯资格规则。
///
/// Service 负责加载采购单、当前修订、付款净额和分配两端记录；本类型只校验
/// 已完整加载数据中的状态、先款门槛与关联一致性，不访问数据库。
pub struct PurchaseFulfillmentEligibility;

impl PurchaseFulfillmentEligibility {
    /// 校验采购单状态允许形成收货、电子交付或服务履约事实。
    /// 生效或部分执行时返回 `Ok(())`。
    /// `status` 为当前采购单状态。
    /// 其它状态返回业务规则错误。
    pub fn ensure_order_fulfillable(status: PurchaseOrderStatus) -> Result<()> {
        if matches!(status, PurchaseOrderStatus::Effective | PurchaseOrderStatus::PartiallyExecuted) {
            return Ok(());
        }
        Err(Error::from(crate::error::messages::fulfillment::PURCHASE_ORDER_FULFILLMENT_UNAVAILABLE))
    }

    /// 校验冻结的先款后货门槛。
    /// 未启用门槛或已达到全部门槛时返回 `Ok(())`。
    /// `snapshot` 为当前生效采购版本的付款条件快照；`gross_amount` 为当前生效采购版本含税总额。
    /// `effective_paid` 为有效已过账付款净核销金额。
    /// 已启用先款门槛但金额与比例门槛都未冻结，或有效付款低于冻结金额或比例门槛时返回业务规则错误。
    pub fn ensure_prepayment_satisfied(
        snapshot: &PaymentTermSnapshot,
        gross_amount: Amount,
        effective_paid: Amount,
    ) -> Result<()> {
        if !snapshot.prepay_gate {
            return Ok(());
        }
        if snapshot.prepay_minimum_amount.is_none() && snapshot.prepay_minimum_ratio.is_none() {
            return Err(Error::from(crate::error::messages::fulfillment::PURCHASE_ORDER_MISSING));
        }

        if snapshot
            .prepay_minimum_amount
            .is_some_and(|minimum| effective_paid.to_decimal() < minimum.to_decimal())
        {
            return Err(Error::from(
                crate::error::messages::fulfillment::PURCHASE_ORDER_PAYMENT_AMOUNT_INVALID,
            ));
        }
        if let Some(minimum_ratio) = snapshot.prepay_minimum_ratio {
            let required = round_to_cent(gross_amount.to_decimal() * minimum_ratio.to_decimal());
            if effective_paid.to_decimal() < required {
                return Err(Error::from(crate::error::messages::fulfillment::PURCHASE_ORDER_PAYMENT_INVALID));
            }
        }
        Ok(())
    }

    /// 校验采购销售分配属于当前采购版本和目标销售稳定明细。
    /// 两端关联一致时返回 `Ok(())`。
    /// `allocation` 已加载的采购销售分配；`current_purchase_line_ids` 为当前生效采购版本行主键集合。
    /// `sales_revision_line` 已加载销售版本行的「版本行主键、稳定行主键」；`expected_sales_order_line_id` 为本次履约声明的销售稳定明细。
    /// 分配不属于当前采购版本，或销售版本行与声明明细不一致时返回错误。
    pub fn ensure_allocation_consistent(
        allocation: &PurchaseLineSalesAllocation,
        current_purchase_line_ids: &[PurchaseOrderRevisionLineId],
        sales_revision_line: Option<(&SalesOrderRevisionLineId, &SalesOrderLineId)>,
        expected_sales_order_line_id: &SalesOrderLineId,
    ) -> Result<()> {
        if !current_purchase_line_ids.contains(&allocation.purchase_order_revision_line_id) {
            return Err(Error::from(
                crate::error::messages::fulfillment::PROCUREMENT_EFFECTIVE_REVISION_INVALID,
            ));
        }

        let Some((revision_line_id, sales_order_line_id)) = sales_revision_line else {
            return Err(Error::from(crate::error::messages::fulfillment::PROCUREMENT_LINE_MISMATCH));
        };
        if revision_line_id != &allocation.sales_order_revision_line_id
            || sales_order_line_id != expected_sales_order_line_id
        {
            return Err(Error::from(crate::error::messages::fulfillment::PROCUREMENT_LINE_MISMATCH));
        }
        Ok(())
    }
}

/// 采购入库单状态（数据模型 §6.7/§7.5：草稿、已过账、已冲正）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PurchaseReceiptState {
    /// 草稿。
    Draft,
    /// 已过账（库存事实已形成，内容不可编辑）。
    Posted,
    /// 已冲正（存在正式反向事实，终态）。
    Reversed,
}

impl PurchaseReceiptState {
    /// 返回采购收货单状态的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Draft => "草稿",
            Self::Posted => "已过账",
            Self::Reversed => "已冲正",
        }
    }

    /// 返回采购收货单状态的稳定代码，供持久化与查询匹配使用。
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

impl DocumentState for PurchaseReceiptState {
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

/// 质量结果（数据模型 §6.7：合格、不合格、部分合格）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum QualityResult {
    /// 全部合格。
    Passed,
    /// 全部不合格。
    Rejected,
    /// 部分合格。
    Partial,
}

impl QualityResult {
    /// 按合格与不合格数量派生质量结果。
    /// 不合格数量非正时返回合格；否则合格数量非正时返回不合格；两者均为正数时返回部分合格。
    /// `qualified_quantity` 为合格数量；`rejected_quantity` 为不合格数量。
    /// 不返回错误。数量非负与到货数量守恒由入库行构造器统一校验。
    pub fn from_quantities(qualified_quantity: Quantity, rejected_quantity: Quantity) -> Self {
        if rejected_quantity.to_decimal() <= rust_decimal::Decimal::ZERO {
            Self::Passed
        } else if qualified_quantity.to_decimal() <= rust_decimal::Decimal::ZERO {
            Self::Rejected
        } else {
            Self::Partial
        }
    }

    /// 返回采购收货质检结果的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Passed => "合格",
            Self::Rejected => "不合格",
            Self::Partial => "部分合格",
        }
    }

    /// 返回采购收货质检结果的稳定代码，供持久化与查询匹配使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Passed => "PASSED",
            Self::Rejected => "REJECTED",
            Self::Partial => "PARTIAL",
        }
    }
}

/// 采购入库单创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseReceiptData {
    /// 采购入库单号（全局唯一）。
    pub receipt_no: String,
    /// 来源采购单。
    pub purchase_order_id: PurchaseOrderId,
    /// 入库仓。
    pub warehouse_id: WarehouseId,
}

/// 采购入库单更新数据（仅草稿可更新）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseReceiptUpdate {
    /// 入库仓；`None` 表示不修改。
    pub warehouse_id: Option<WarehouseId>,
}

/// 采购入库单实体（数据模型 §6.7 表头）。
///
/// `status` 按 §7.5 固定状态机迁移；`posted_at`/`posted_by` 由过账动作写入。
/// 草稿可编辑（可逻辑删除，§4.5.2）；已过账/已冲正不设业务软删除（§4.5.1）。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct PurchaseReceipt {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 采购入库单号。
    pub receipt_no: String,
    /// 来源采购单。
    pub purchase_order_id: PurchaseOrderId,
    /// 入库仓。
    pub warehouse_id: WarehouseId,
    /// 当前状态。
    pub status: PurchaseReceiptState,
    /// 入库过账时间。
    pub posted_at: Option<Instant>,
    /// 仓储经办人。
    pub posted_by: Option<String>,
}

impl PurchaseReceipt {
    /// 创建采购入库单（初始状态为草稿）。
    /// 完成 receipt_no 的规范化（去首尾空白、非空、长度上限）。
    /// 返回新建的入库单实体。
    /// `id` 为实体主键（`erp_core::ids::PurchaseReceiptId`）。
    /// 当 receipt_no 为空或超长时返回错误。
    pub fn new(id: PurchaseReceiptId, data: PurchaseReceiptData) -> Result<Self> {
        let receipt_no = normalize_required_text(
            data.receipt_no,
            crate::error::messages::fulfillment::PROCUREMENT_ORDER_NO_REQUIRED,
            RECEIPT_NO_MAX_LEN,
            crate::error::messages::fulfillment::PROCUREMENT_ORDER_NO_TOO_LONG,
        )?;
        Ok(Self {
            base: BaseModel::new(id.to_string()),
            receipt_no,
            purchase_order_id: data.purchase_order_id,
            warehouse_id: data.warehouse_id,
            status: PurchaseReceiptState::Draft,
            posted_at: None,
            posted_by: None,
        })
    }

    /// 更新采购入库单。
    /// 复用 `new` 的校验规则；已过账/已冲正的入库单不可编辑（§6.7），只能冲正或走采购退货。
    /// 状态不可编辑时返回错误。
    pub fn update(&mut self, update: PurchaseReceiptUpdate) -> Result<()> {
        self.ensure_editable()?;
        if let Some(warehouse_id) = update.warehouse_id {
            self.warehouse_id = warehouse_id;
        }
        Ok(())
    }

    /// 校验入库单仍为调用方看到的草稿版本。
    /// 草稿且版本一致时返回 `Ok(())`。
    /// `expected_version` 为调用方提交的乐观锁版本。
    /// 状态或版本不满足时返回错误。
    pub fn ensure_draft_version(&self, expected_version: u64) -> Result<()> {
        if self.status != PurchaseReceiptState::Draft {
            return Err(Error::from(
                crate::error::messages::fulfillment::FULFILLMENT_ENSURE_DRAFT_VERSION_REQUIRES_DRAFT,
            ));
        }
        if self.base.version != expected_version {
            return Err(Error::from(crate::error::messages::fulfillment::PROCUREMENT_REVISION_CHANGED));
        }
        Ok(())
    }

    /// 校验已加载入库行完整且全部归属本单。
    /// 至少一行且全部行归属本单时返回 `Ok(())`。
    /// `lines` 为已在事务内加载的入库行。
    /// 空行或行表头关联不一致时返回错误。
    pub fn ensure_posting_lines(&self, lines: &[PurchaseReceiptLine]) -> Result<()> {
        if lines.is_empty() {
            return Err(Error::from(crate::error::messages::fulfillment::PROCUREMENT_UNAVAILABLE));
        }
        if lines.iter().any(|line| line.purchase_receipt_id.as_ref() != self.base.id) {
            return Err(Error::from(crate::error::messages::fulfillment::PROCUREMENT_MISMATCH));
        }
        Ok(())
    }

    /// 根据当前生效采购版本与累计有效收货计算采购履约进度。
    /// 有数量的版本行数量相加为应到货合计；`revision_lines` 里能在 `received` 命中的数量相加为累计收货（没有数量的行若在映射中也计入）。
    /// 应到货合计大于零且累计收货不低于应到货合计时返回 `Completed`，否则返回 `Partial`。比较的是合计，不是逐行收满。
    /// `revision_lines` 为当前生效采购版本行；`received` 按采购版本行（强类型主键）汇总的累计合格收货。
    pub fn fulfillment_progress(
        revision_lines: &[PurchaseOrderRevisionLine],
        received: &HashMap<PurchaseOrderRevisionLineId, Quantity>,
    ) -> ProgressStatus {
        let total = revision_lines
            .iter()
            .filter_map(|line| line.quantity)
            .fold(rust_decimal::Decimal::ZERO, |sum, quantity| sum + quantity.to_decimal());
        let received_total = revision_lines
            .iter()
            .filter_map(|line| received.get(&line.id))
            .fold(rust_decimal::Decimal::ZERO, |sum, quantity| sum + quantity.to_decimal());

        if total > rust_decimal::Decimal::ZERO && received_total >= total {
            ProgressStatus::Completed
        } else {
            ProgressStatus::Partial
        }
    }

    /// 过账入库（草稿 → 已过账）。
    /// 过账时记录入库过账时间与仓储经办人（§6.7）。库存入账、余额更新与销售预占等跨聚合动作由 P3 在过账事务中完成（§8.2 第 1 条）。
    /// 迁移成功返回 `Ok(())`。已过账再次过账按幂等成功，并覆盖过账时间与经办人。
    /// `posted_at` 为入库过账时间；`posted_by` 为仓储经办人（账号或系统身份）。
    /// 已冲正不能过账，或经办人为空或超长时返回错误。
    pub fn mark_posted(&mut self, posted_at: Instant, posted_by: impl Into<String>) -> Result<()> {
        ensure_transition(self.status, PurchaseReceiptState::Posted)?;
        let posted_by = normalize_required_text(
            posted_by.into(),
            crate::error::messages::fulfillment::HANDLER_REQUIRED,
            ACTOR_MAX_LEN,
            crate::error::messages::fulfillment::HANDLER_TOO_LONG,
        )?;

        self.posted_at = Some(posted_at);
        self.posted_by = Some(posted_by);
        self.status = PurchaseReceiptState::Posted;
        Ok(())
    }

    /// 冲正入库单（已过账 → 已冲正，终态）。
    /// `REVERSED` 表示存在正式反向事实（冲正流水/采购退货），不删除原事实（§4.5.1、§7.5）；反向事实由 P3 形成。
    /// 迁移成功返回 `Ok(())`。已冲正再次冲正按幂等成功。
    /// 草稿不能冲正时返回错误。
    pub fn reverse(&mut self) -> Result<()> {
        ensure_transition(self.status, PurchaseReceiptState::Reversed)?;
        self.status = PurchaseReceiptState::Reversed;
        Ok(())
    }

    /// 编辑入口据此判断是否能继续修改当前记录；仅草稿状态允许。
    pub fn is_editable(&self) -> bool {
        self.status.is_editable()
    }

    // 校验当前状态可编辑。
    // 已过账或已冲正的入库单不可编辑时返回错误。
    fn ensure_editable(&self) -> Result<()> {
        if !self.is_editable() {
            return Err(Error::from(crate::error::messages::fulfillment::PROCUREMENT_INVALID));
        }
        Ok(())
    }
}

/// 采购入库行创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseReceiptLineData {
    /// 入库单。
    pub purchase_receipt_id: PurchaseReceiptId,
    /// 稳定行号（单内从 1 递增）。
    pub line_no: u32,
    /// 采购明细。
    pub purchase_order_revision_line_id: PurchaseOrderRevisionLineId,
    /// 到货数量。
    pub received_quantity: Quantity,
    /// 合格数量。
    pub qualified_quantity: Quantity,
    /// 不合格数量。
    pub rejected_quantity: Quantity,
    /// 质量结果。
    pub quality_result: QualityResult,
}

/// 采购入库行实体（数据模型 §6.7 行）。
///
/// 行的合格与不合格数量合计不得超过到货数量（§6.7）；仅合格数量形成库存入账
/// 和销售预占。Service 加载当前采购版本与累计收货后，由本实体校验超收上限并
/// 计算采购销售分配对应的预占份额。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct PurchaseReceiptLine {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 入库单。
    pub purchase_receipt_id: PurchaseReceiptId,
    /// 稳定行号。
    pub line_no: u32,
    /// 采购明细。
    pub purchase_order_revision_line_id: PurchaseOrderRevisionLineId,
    /// 到货数量。
    pub received_quantity: Quantity,
    /// 合格数量。
    pub qualified_quantity: Quantity,
    /// 不合格数量。
    pub rejected_quantity: Quantity,
    /// 质量结果。
    pub quality_result: QualityResult,
}

impl PurchaseReceiptLine {
    /// 创建采购入库行。
    /// 完成数量约束校验：三个数量均非负、合格与不合格数量合计不超过到货数量、行号从 1 开始。行级约束 `(purchase_receipt_id, line_no)` 唯一由唯一索引保证；
    /// 入库单已过账后行不可再变更由 P3 按表头状态把关。
    /// 返回新建的入库行实体。
    /// `id` 为实体主键（`erp_core::ids::PurchaseReceiptLineId`）。
    /// 行号小于 1、数量为负、合格/不合格合计超过到货数量，或质量结果与合格/不合格数量不一致时返回错误。
    pub fn new(id: PurchaseReceiptLineId, data: PurchaseReceiptLineData) -> Result<Self> {
        ensure_line_valid(&data)?;
        Ok(Self {
            base: BaseModel::new(id.to_string()),
            purchase_receipt_id: data.purchase_receipt_id,
            line_no: data.line_no,
            purchase_order_revision_line_id: data.purchase_order_revision_line_id,
            received_quantity: data.received_quantity,
            qualified_quantity: data.qualified_quantity,
            rejected_quantity: data.rejected_quantity,
            quality_result: data.quality_result,
        })
    }

    /// 返回本行计入累计有效收货上限的数量。
    /// 返回合格数量与不合格数量之和。
    /// 数量相加超出统一精度范围时返回错误。
    pub fn posting_quantity(&self) -> Result<Quantity> {
        Quantity::try_from(self.qualified_quantity.to_decimal() + self.rejected_quantity.to_decimal())
            .map_err(|error| Error::from(error.to_string()))
    }

    /// 校验本行属于当前采购版本且累计收货不超采购数量。
    /// 关联一致、非物流费用行且累计不超收时返回 `Ok(())`。
    /// `revision_line` 按本行采购版本行主键加载的当前生效版本行；`already_received` 为过账前该采购版本行的累计合格收货。
    /// 采购版本行关联不一致、没有可收货数量、累计超收，或合格与不合格数量之和超出统一精度时返回错误。
    pub fn ensure_within_revision(
        &self,
        revision_line: &PurchaseOrderRevisionLine,
        already_received: Quantity,
    ) -> Result<()> {
        if revision_line.id != self.purchase_order_revision_line_id {
            return Err(Error::from(crate::error::messages::fulfillment::PROCUREMENT_REVISION_MISMATCH));
        }
        let available = revision_line
            .quantity
            .ok_or_else(|| Error::from(crate::error::messages::fulfillment::FEE_DISALLOWED))?;
        if already_received.to_decimal() + self.posting_quantity()?.to_decimal() > available.to_decimal() {
            return Err(Error::from(crate::error::messages::fulfillment::RECEIVING_PROCUREMENT_EXCEEDED));
        }
        Ok(())
    }

    /// 按采购销售分配比例分摊本次合格入库数量。
    /// 最后一个分配吸收六位数量精度的舍入尾差。
    /// 返回与分配集合一一对应的预占份额；非空时最后一笔吸收尾差，合计等于本行合格数量。分配集合为空时返回空向量，不另报错。
    /// `allocation_quantities` 为各采购销售分配数量；`purchase_line_total` 为当前采购版本行总数量。
    /// 采购行数量非正或份额超出统一数量精度时返回错误。
    pub fn reservation_shares(
        &self,
        allocation_quantities: &[Quantity],
        purchase_line_total: Quantity,
    ) -> Result<Vec<Quantity>> {
        let total = purchase_line_total.to_decimal();
        if total <= rust_decimal::Decimal::ZERO {
            return Err(Error::from(
                crate::error::messages::fulfillment::PURCHASE_LINE_QUANTITY_MUST_BE_POSITIVE,
            ));
        }

        let qualified = self.qualified_quantity.to_decimal();
        let mut assigned = rust_decimal::Decimal::ZERO;
        let mut shares = Vec::with_capacity(allocation_quantities.len());
        for (index, allocation_quantity) in allocation_quantities.iter().enumerate() {
            let share = if index + 1 == allocation_quantities.len() {
                qualified - assigned
            } else {
                (qualified * allocation_quantity.to_decimal() / total).round_dp(6)
            };
            assigned += share;
            shares.push(Quantity::try_from(share).map_err(|error| Error::from(error.to_string()))?);
        }
        Ok(shares)
    }
}

// 校验入库行数量约束。
// `data` 为行创建/更新数据。
// 行号小于 1、数量为负、合格/不合格合计超过到货数量，或质量结果与合格/不合格数量不一致时返回错误。
fn ensure_line_valid(data: &PurchaseReceiptLineData) -> Result<()> {
    if data.line_no < 1 {
        return Err(Error::from(crate::error::messages::fulfillment::LINE_NO_START_REQUIRED));
    }
    if data.received_quantity.to_decimal() < rust_decimal::Decimal::ZERO
        || data.qualified_quantity.to_decimal() < rust_decimal::Decimal::ZERO
        || data.rejected_quantity.to_decimal() < rust_decimal::Decimal::ZERO
    {
        return Err(Error::from(crate::error::messages::fulfillment::QUANTITY_DISALLOWED));
    }
    if data.qualified_quantity.to_decimal() + data.rejected_quantity.to_decimal()
        > data.received_quantity.to_decimal()
    {
        return Err(Error::from(crate::error::messages::fulfillment::QUANTITY_DISALLOWED_EXCEEDED));
    }

    let expected = QualityResult::from_quantities(data.qualified_quantity, data.rejected_quantity);
    if data.quality_result != expected {
        return Err(Error::from(crate::error::messages::fulfillment::RESULT_QUANTITY_MISMATCH));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {

    use std::str::FromStr;

    use erp_core::ids::PurchaseReceiptId;

    use super::*;

    fn line_data() -> PurchaseReceiptLineData {
        PurchaseReceiptLineData {
            purchase_receipt_id: PurchaseReceiptId::new("receipt-1"),
            line_no: 1,
            purchase_order_revision_line_id: PurchaseOrderRevisionLineId::new("po-line-1"),
            received_quantity: Quantity::from_str("10").unwrap(),
            qualified_quantity: Quantity::from_str("9").unwrap(),
            rejected_quantity: Quantity::from_str("1").unwrap(),
            quality_result: QualityResult::Partial,
        }
    }

    pub(crate) fn receipt_data() -> PurchaseReceiptData {
        PurchaseReceiptData {
            receipt_no: " PR-2026-001 ".to_string(),
            purchase_order_id: PurchaseOrderId::new("po-1"),
            warehouse_id: WarehouseId::new("wh-1"),
        }
    }

    // 构造具备数量和销售关联的最小采购版本行测试夹具。
    // 返回用于收货上限、进度与关联规则测试的采购版本行。
    // `quantity` 为采购版本行数量。
    fn revision_line(quantity: Quantity) -> PurchaseOrderRevisionLine {
        PurchaseOrderRevisionLine {
            id: PurchaseOrderRevisionLineId::new("po-line-1"),
            quantity: Some(quantity),
        }
    }

    // 验证单号规范化、初始草稿、过账与冲正全链路。
    #[test]
    fn new_normalizes_no_and_drives_state_machine() {
        let mut receipt = PurchaseReceipt::new(PurchaseReceiptId::new("receipt-1"), receipt_data()).unwrap();
        assert_eq!(receipt.receipt_no, "PR-2026-001");
        assert_eq!(receipt.status, PurchaseReceiptState::Draft);
        assert!(receipt.is_editable());

        receipt.mark_posted(Instant::from_unix_secs(1_700_000_000), " operator-1 ").unwrap();
        assert_eq!(receipt.status, PurchaseReceiptState::Posted);
        assert_eq!(receipt.posted_by.as_deref(), Some("operator-1"));
        assert_eq!(receipt.posted_at.unwrap().unix_secs(), 1_700_000_000);

        receipt.reverse().unwrap();
        assert_eq!(receipt.status, PurchaseReceiptState::Reversed);
    }

    // 验证必填空（单号空白）与超长。
    #[test]
    fn new_rejects_blank_or_overlong_no() {
        let blank = PurchaseReceiptData { receipt_no: "   ".to_string(), ..receipt_data() };
        assert!(PurchaseReceipt::new(PurchaseReceiptId::new("r2"), blank).is_err());

        let overlong = PurchaseReceiptData { receipt_no: "x".repeat(65), ..receipt_data() };
        assert!(PurchaseReceipt::new(PurchaseReceiptId::new("r3"), overlong).is_err());
    }

    // 验证合法迁移、非法迁移和终态边界（含不可逆终态 REVERSED，逐边定向）。
    #[test]
    fn state_machine_directed_edges() {
        let mut receipt = PurchaseReceipt::new(PurchaseReceiptId::new("receipt-2"), receipt_data()).unwrap();
        assert!(receipt.reverse().is_err(), "草稿不能直接冲正");
        assert!(
            receipt.update(PurchaseReceiptUpdate { warehouse_id: Some(WarehouseId::new("wh-2")) }).is_ok()
        );

        receipt.mark_posted(Instant::from_unix_secs(1_700_000_000), "operator-1").unwrap();
        assert!(receipt.update(PurchaseReceiptUpdate { warehouse_id: None }).is_err(), "已过账不可编辑");
        // from == to 幂等迁移恒合法（state.rs 契约）；POSTED 不可编辑由 update 把关。
        assert!(receipt.mark_posted(Instant::from_unix_secs(1_700_000_100), "o2").is_ok());

        assert!(receipt.reverse().is_ok());
        assert!(receipt.reverse().is_ok(), "REVERSED 幂等迁移合法，且无法迁移到其他状态");
    }

    // 验证固定邻接矩阵的合法/非法迁移（幂等合法）。
    #[test]
    fn state_machine_transition_matrix() {
        assert!(ensure_transition(PurchaseReceiptState::Draft, PurchaseReceiptState::Draft).is_ok());
        assert!(ensure_transition(PurchaseReceiptState::Draft, PurchaseReceiptState::Posted).is_ok());
        assert!(ensure_transition(PurchaseReceiptState::Posted, PurchaseReceiptState::Reversed).is_ok());
        assert!(ensure_transition(PurchaseReceiptState::Draft, PurchaseReceiptState::Reversed).is_err());
        assert!(ensure_transition(PurchaseReceiptState::Posted, PurchaseReceiptState::Draft).is_err());
        assert!(ensure_transition(PurchaseReceiptState::Reversed, PurchaseReceiptState::Posted).is_err());
        assert!(ensure_transition(PurchaseReceiptState::Reversed, PurchaseReceiptState::Reversed).is_ok());
    }

    // 验证行创建成功，字段完整。
    #[test]
    fn line_new_succeeds() {
        let line = PurchaseReceiptLine::new(PurchaseReceiptLineId::new("line-1"), line_data()).unwrap();
        assert_eq!(line.line_no, 1);
        assert_eq!(line.qualified_quantity, Quantity::from_str("9").unwrap());
        assert_eq!(line.rejected_quantity, Quantity::from_str("1").unwrap());
        assert_eq!(line.quality_result, QualityResult::Partial);
    }

    #[test]
    fn quality_result_is_derived_deterministically_and_mismatch_is_rejected() {
        assert_eq!(
            QualityResult::from_quantities(
                Quantity::from_str("10").unwrap(),
                Quantity::from_str("0").unwrap(),
            ),
            QualityResult::Passed
        );
        assert_eq!(
            QualityResult::from_quantities(
                Quantity::from_str("0").unwrap(),
                Quantity::from_str("10").unwrap(),
            ),
            QualityResult::Rejected
        );
        assert_eq!(
            QualityResult::from_quantities(
                Quantity::from_str("9").unwrap(),
                Quantity::from_str("1").unwrap(),
            ),
            QualityResult::Partial
        );

        let inconsistent = PurchaseReceiptLineData { quality_result: QualityResult::Passed, ..line_data() };
        assert!(PurchaseReceiptLine::new(PurchaseReceiptLineId::new("line-invalid"), inconsistent).is_err());
    }

    // 验证数量越界（合计超过到货）与负数量。
    #[test]
    fn line_rejects_quantity_violations() {
        let over_sum =
            PurchaseReceiptLineData { qualified_quantity: Quantity::from_str("9.5").unwrap(), ..line_data() };
        assert!(PurchaseReceiptLine::new(PurchaseReceiptLineId::new("l2"), over_sum).is_err());

        let negative =
            PurchaseReceiptLineData { rejected_quantity: Quantity::from_str("-0.5").unwrap(), ..line_data() };
        assert!(PurchaseReceiptLine::new(PurchaseReceiptLineId::new("l3"), negative).is_err());

        let zero_line_no = PurchaseReceiptLineData { line_no: 0, ..line_data() };
        assert!(PurchaseReceiptLine::new(PurchaseReceiptLineId::new("l4"), zero_line_no).is_err());
    }

    // 验证过账资格校验状态、版本、表头行归属、超收和预占分摊守恒。
    #[test]
    fn posting_rules_are_entity_owned() {
        let mut receipt = PurchaseReceipt::new(PurchaseReceiptId::new("receipt-1"), receipt_data()).unwrap();
        let line = PurchaseReceiptLine::new(PurchaseReceiptLineId::new("line-rule"), line_data()).unwrap();

        assert!(receipt.ensure_draft_version(receipt.base.version).is_ok());
        assert!(receipt.ensure_draft_version(receipt.base.version + 1).is_err());

        assert!(receipt.ensure_posting_lines(&[]).is_err());
        assert!(receipt.ensure_posting_lines(std::slice::from_ref(&line)).is_ok());
        let foreign_line = PurchaseReceiptLine::new(
            PurchaseReceiptLineId::new("foreign-line"),
            PurchaseReceiptLineData {
                purchase_receipt_id: PurchaseReceiptId::new("other-receipt"),
                ..line_data()
            },
        )
        .unwrap();
        assert!(receipt.ensure_posting_lines(std::slice::from_ref(&foreign_line)).is_err());

        let revision_line = revision_line(Quantity::from_str("10").unwrap());
        assert!(line.ensure_within_revision(&revision_line, Quantity::from_str("0").unwrap(),).is_ok());
        assert!(line.ensure_within_revision(&revision_line, Quantity::from_str("1").unwrap(),).is_err());
        let mut foreign_revision_line = revision_line.clone();
        foreign_revision_line.id = PurchaseOrderRevisionLineId::new("other-po-line");
        assert!(
            line.ensure_within_revision(&foreign_revision_line, Quantity::from_str("0").unwrap()).is_err()
        );

        let shares = line
            .reservation_shares(
                &[
                    Quantity::from_str("3").unwrap(),
                    Quantity::from_str("2").unwrap(),
                    Quantity::from_str("5").unwrap(),
                ],
                Quantity::from_str("10").unwrap(),
            )
            .unwrap();
        assert_eq!(shares[0], Quantity::from_str("2.7").unwrap());
        assert_eq!(shares[1], Quantity::from_str("1.8").unwrap());
        assert_eq!(shares[2], Quantity::from_str("4.5").unwrap());
        assert!(
            line.reservation_shares(&[Quantity::from_str("1").unwrap()], Quantity::from_str("0").unwrap())
                .is_err()
        );

        let mut received = HashMap::new();
        received.insert(PurchaseOrderRevisionLineId::new("po-line-1"), Quantity::from_str("10").unwrap());
        assert_eq!(
            PurchaseReceipt::fulfillment_progress(std::slice::from_ref(&revision_line), &received),
            ProgressStatus::Completed,
        );
        assert_eq!(
            PurchaseReceipt::fulfillment_progress(std::slice::from_ref(&revision_line), &HashMap::new()),
            ProgressStatus::Partial,
        );

        receipt.mark_posted(Instant::from_unix_secs(1_700_000_000), "operator-1").unwrap();
        assert!(receipt.ensure_draft_version(receipt.base.version).is_err());
    }

    // 验证采购来源履约资格校验采购状态、先款门槛与分配两端关联。
    #[test]
    fn purchase_fulfillment_eligibility_checks_loaded_context() {
        assert!(
            PurchaseFulfillmentEligibility::ensure_order_fulfillable(PurchaseOrderStatus::Effective,).is_ok()
        );
        assert!(
            PurchaseFulfillmentEligibility::ensure_order_fulfillable(PurchaseOrderStatus::Other,).is_err()
        );

        let snapshot = PaymentTermSnapshot {
            prepay_gate: true,
            prepay_minimum_amount: Some(Amount::from_str("50.00").unwrap()),
            prepay_minimum_ratio: Some(erp_core::money::Rate::from_str("0.500000").unwrap()),
        };
        assert!(
            PurchaseFulfillmentEligibility::ensure_prepayment_satisfied(
                &snapshot,
                Amount::from_str("100.00").unwrap(),
                Amount::from_str("50.00").unwrap(),
            )
            .is_ok()
        );
        assert!(
            PurchaseFulfillmentEligibility::ensure_prepayment_satisfied(
                &snapshot,
                Amount::from_str("100.00").unwrap(),
                Amount::from_str("49.99").unwrap(),
            )
            .is_err()
        );

        let ratio_only = PaymentTermSnapshot {
            prepay_gate: true,
            prepay_minimum_amount: None,
            prepay_minimum_ratio: Some(erp_core::money::Rate::from_str("0.750000").unwrap()),
        };
        assert!(
            PurchaseFulfillmentEligibility::ensure_prepayment_satisfied(
                &ratio_only,
                Amount::from_str("100.00").unwrap(),
                Amount::from_str("74.99").unwrap(),
            )
            .is_err()
        );

        let missing_threshold = PaymentTermSnapshot {
            prepay_gate: true,
            prepay_minimum_amount: None,
            prepay_minimum_ratio: None,
        };
        assert!(
            PurchaseFulfillmentEligibility::ensure_prepayment_satisfied(
                &missing_threshold,
                Amount::from_str("100.00").unwrap(),
                Amount::from_str("100.00").unwrap(),
            )
            .is_err()
        );

        let gate_disabled = PaymentTermSnapshot {
            prepay_gate: false,
            prepay_minimum_amount: Some(Amount::from_str("100.00").unwrap()),
            prepay_minimum_ratio: None,
        };
        assert!(
            PurchaseFulfillmentEligibility::ensure_prepayment_satisfied(
                &gate_disabled,
                Amount::from_str("100.00").unwrap(),
                Amount::from_str("0.00").unwrap(),
            )
            .is_ok()
        );

        let allocation = PurchaseLineSalesAllocation {
            purchase_order_revision_line_id: PurchaseOrderRevisionLineId::new("po-line-1"),
            sales_order_revision_line_id: SalesOrderRevisionLineId::new("sales-revision-line-1"),
        };
        let purchase_line_ids = [PurchaseOrderRevisionLineId::new("po-line-1")];
        let sales_revision_line_id = SalesOrderRevisionLineId::new("sales-revision-line-1");
        let sales_order_line_id = SalesOrderLineId::new("sales-line-1");

        assert!(
            PurchaseFulfillmentEligibility::ensure_allocation_consistent(
                &allocation,
                &purchase_line_ids,
                Some((&sales_revision_line_id, &sales_order_line_id)),
                &sales_order_line_id,
            )
            .is_ok()
        );
        assert!(
            PurchaseFulfillmentEligibility::ensure_allocation_consistent(
                &allocation,
                &[],
                Some((&sales_revision_line_id, &sales_order_line_id)),
                &sales_order_line_id,
            )
            .is_err()
        );
        let other_sales_order_line_id = SalesOrderLineId::new("other-sales-line");
        assert!(
            PurchaseFulfillmentEligibility::ensure_allocation_consistent(
                &allocation,
                &purchase_line_ids,
                Some((&sales_revision_line_id, &other_sales_order_line_id)),
                &sales_order_line_id,
            )
            .is_err()
        );
        assert!(
            PurchaseFulfillmentEligibility::ensure_allocation_consistent(
                &allocation,
                &purchase_line_ids,
                None,
                &sales_order_line_id,
            )
            .is_err()
        );
    }

    // 验证当前采购多行按总数量派生完成度，不改成逐行收满判断。
    #[test]
    fn fulfillment_progress_preserves_total_quantity_contract() {
        let lines = [
            PurchaseOrderRevisionLine {
                id: PurchaseOrderRevisionLineId::new("line-a"),
                quantity: Some(Quantity::from_str("5").unwrap()),
            },
            PurchaseOrderRevisionLine {
                id: PurchaseOrderRevisionLineId::new("line-b"),
                quantity: Some(Quantity::from_str("5").unwrap()),
            },
        ];
        let mut received = HashMap::new();
        received.insert(PurchaseOrderRevisionLineId::new("line-a"), Quantity::from_str("10").unwrap());
        assert_eq!(PurchaseReceipt::fulfillment_progress(&lines, &received), ProgressStatus::Completed);

        received.insert(PurchaseOrderRevisionLineId::new("line-a"), Quantity::from_str("9.999999").unwrap());
        assert_eq!(PurchaseReceipt::fulfillment_progress(&lines, &received), ProgressStatus::Partial);
        assert_eq!(PurchaseReceipt::fulfillment_progress(&[], &received), ProgressStatus::Partial);

        let zero = [PurchaseOrderRevisionLine {
            id: PurchaseOrderRevisionLineId::new("line-a"),
            quantity: Some(Quantity::from_str("0").unwrap()),
        }];
        assert_eq!(PurchaseReceipt::fulfillment_progress(&zero, &received), ProgressStatus::Partial);
    }
}
