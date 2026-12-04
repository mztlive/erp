//! `purchase_order` 采购主表（数据模型 §6.6）与 §7.4 固定状态机。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::stable::StableBase;
use erp_core::common::state::ensure_transition;
use erp_core::ids::{
    PurchaseOrderId, PurchaseOrderRevisionId, PurchaseOrderSubmissionId, SalesOrderId, SalesOrderRevisionId,
    SupplierAccountId, WarehouseId,
};
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::entity::facts::PaymentTermFact;
use crate::entity::purchase_order::delivery_judgement::PurchaseSourcingDelivery;
use crate::entity::purchase_order::types::{FulfillmentResponsibility, PurchaseType};

mod delivery;
mod status;
pub use status::{ProgressStatus, PurchaseOrderStatus, PurchaseReviewStatus};

/// 采购单号最大长度。
const PURCHASE_NO_MAX_LEN: usize = 64;
/// 付款条件代码最大长度。
const PAYMENT_TERM_MAX_LEN: usize = 64;
/// 精确采购创建依据最大长度。
const CREATION_BASIS_ID_MAX_LEN: usize = 192;
/// 采购单当前责任人账号 ID 最大长度。
const OWNER_USER_ID_MAX_LEN: usize = 128;

/// 采购单创建数据（不含系统字段）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseOrderData {
    /// 由采购责任人有效主属组织采集。
    pub business_org_unit_id: String,
    /// 采购单号。
    pub purchase_no: String,
    /// 来源实物及服务销售单。
    pub sales_order_id: SalesOrderId,
    /// 建单时的销售当前版本。
    pub sales_order_revision_id: SalesOrderRevisionId,
    /// 精确创建依据；一条依据只允许创建一张采购单。
    pub creation_basis_id: String,
    /// 唯一供应商。
    pub supplier_id: SupplierAccountId,
    /// 采购类型。
    pub purchase_type: PurchaseType,
    /// 付款条件。
    pub payment_term_code: String,
    /// 履约责任。
    pub fulfillment_responsibility: FulfillmentResponsibility,
    /// 采购单当前责任人；创建时通常继承供给分配任务责任人。
    pub owner_user_id: String,
    /// 入仓采购的目标仓库；其它履约责任必须为空。
    pub target_warehouse_id: Option<WarehouseId>,
}

/// 采购单更新数据。
///
/// 只允许在草稿状态编辑内容（§7.4：生效后变化走采购变更单）；
/// 关键字段 `purchase_no`、`sales_order_id`、`supplier_id` 创建后不可修改。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PurchaseOrderUpdate {
    /// 付款条件；`None` 表示不修改。
    pub payment_term_code: Option<String>,
    /// 采购类型；`None` 表示不修改。
    pub purchase_type: Option<PurchaseType>,
    /// 履约责任；`None` 表示不修改。
    pub fulfillment_responsibility: Option<FulfillmentResponsibility>,
}

/// 采购单实体（稳定主表/可编辑草稿，数据模型 §6.6）。
///
/// `StableBase` 未派生 `PartialEq`，因此本实体手工实现全字段语义相等。
#[derive(Debug, Serialize, Deserialize, Clone, Entity)]
pub struct PurchaseOrder {
    /// 单据业务组织不随任务改派自动变化。
    pub business_org_unit_id: String,
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub stable: StableBase<PurchaseOrderStatus>,
    /// 采购单号（唯一，创建后不可修改）。
    pub purchase_no: String,
    /// 来源实物及服务销售单。
    pub sales_order_id: SalesOrderId,
    /// 建单时的销售当前版本。
    pub sales_order_revision_id: SalesOrderRevisionId,
    /// 精确创建依据；一条依据只允许创建一张采购单。
    pub creation_basis_id: String,
    /// 唯一供应商。
    pub supplier_id: SupplierAccountId,
    /// 采购类型。
    pub purchase_type: PurchaseType,
    /// 付款条件。
    pub payment_term_code: String,
    /// 履约责任。
    pub fulfillment_responsibility: FulfillmentResponsibility,
    /// 采购单当前责任人；旧数据为空时执行失败关闭，不得回退创建人。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_user_id: Option<String>,
    /// 入仓采购目标仓库；兼容旧数据缺少该字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_warehouse_id: Option<WarehouseId>,
    /// 采购内部审核状态。
    pub review_status: PurchaseReviewStatus,
    /// 付款进度。
    pub payment_progress: ProgressStatus,
    /// 收票进度。
    pub invoice_progress: ProgressStatus,
    /// 履约进度。
    pub fulfillment_progress: ProgressStatus,
    /// 当前待采购内部审核的不可变提交。
    pub current_submission_id: Option<String>,
    /// 审批提交版本，初值 0。
    #[serde(default)]
    pub approval_subject_version: u32,
    /// 选源时冻结的价格依据、配送判定与"供应商不收运费"标记。
    #[serde(flatten)]
    pub sourcing_delivery: PurchaseSourcingDelivery,
}

impl PartialEq for PurchaseOrder {
    // 逐字段比较采购单，仅持有相同标识不视为内容相等。
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.business_org_unit_id == other.business_org_unit_id
            && self.stable.status == other.stable.status
            && self.stable.current_revision_id == other.stable.current_revision_id
            && self.stable.created_by == other.stable.created_by
            && self.stable.updated_by == other.stable.updated_by
            && self.purchase_no == other.purchase_no
            && self.sales_order_id == other.sales_order_id
            && self.sales_order_revision_id == other.sales_order_revision_id
            && self.creation_basis_id == other.creation_basis_id
            && self.supplier_id == other.supplier_id
            && self.purchase_type == other.purchase_type
            && self.payment_term_code == other.payment_term_code
            && self.fulfillment_responsibility == other.fulfillment_responsibility
            && self.owner_user_id == other.owner_user_id
            && self.target_warehouse_id == other.target_warehouse_id
            && self.review_status == other.review_status
            && self.payment_progress == other.payment_progress
            && self.invoice_progress == other.invoice_progress
            && self.fulfillment_progress == other.fulfillment_progress
            && self.current_submission_id == other.current_submission_id
            && self.approval_subject_version == other.approval_subject_version
            && self.sourcing_delivery == other.sourcing_delivery
    }
}

impl Eq for PurchaseOrder {}

impl PurchaseOrder {
    /// 单据自身的版本和状态是否仍允许首次审批。
    pub fn is_initial_approval_draft(&self) -> bool {
        self.stable.status == PurchaseOrderStatus::Draft
            && self.approval_subject_version == 0
            && self.current_submission_id.is_none()
            && self.stable.current_revision_id.is_none()
    }

    /// 创建采购单。
    ///
    /// 草稿允许空 `purchase_no`；付款条件必须非空。初始主状态为 `Draft`，`approval_subject_version` 为 0。
    /// 不得预分配正式号。
    ///
    /// 采购单号超长或付款条件为空/超长时返回错误。
    ///
    /// - `id`：实体主键（`erp_core::ids::PurchaseOrderId`）。
    /// - `created_by`：创建人（账号或系统身份）。
    /// - `resolve_term`：供应商提供方的纯解析回调，在代码规范化后、依据校验前调用一次。
    pub fn new(
        id: PurchaseOrderId,
        data: PurchaseOrderData,
        created_by: impl Into<String>,
        resolve_term: impl FnOnce(&str) -> Result<PaymentTermFact>,
    ) -> Result<Self> {
        let purchase_no = normalize_optional_text(Some(data.purchase_no), "采购单号", PURCHASE_NO_MAX_LEN)?
            .unwrap_or_default();

        let payment_term_code = normalize_required_text(
            data.payment_term_code,
            crate::error::messages::purchase_order::PAYMENT_REQUIRED,
            PAYMENT_TERM_MAX_LEN,
            crate::error::messages::purchase_order::PAYMENT_TOO_LONG,
        )?;
        let payment_term_code = resolve_term(&payment_term_code)?.canonical_code;

        let creation_basis_id = normalize_required_text(
            data.creation_basis_id,
            crate::error::messages::purchase_order::SELECTION_PROCUREMENT_NORMALIZE_REQUIRED_TEXT,
            CREATION_BASIS_ID_MAX_LEN,
            crate::error::messages::purchase_order::PROCUREMENT_SOURCE_TOO_LONG,
        )?;
        let owner_user_id = normalize_required_text(
            data.owner_user_id,
            crate::error::messages::purchase_order::PURCHASE_ORDER_PURCHASE_ORDER_REQUIRED,
            OWNER_USER_ID_MAX_LEN,
            crate::error::messages::purchase_order::PURCHASE_ORDER_PURCHASE_ORDER_TOO_LONG,
        )?;
        ensure_target_warehouse(data.fulfillment_responsibility, data.target_warehouse_id.as_ref())?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(PurchaseOrderStatus::Draft, created_by),
            purchase_no,
            sales_order_id: data.sales_order_id,
            sales_order_revision_id: data.sales_order_revision_id,
            creation_basis_id,
            supplier_id: data.supplier_id,
            purchase_type: data.purchase_type,
            payment_term_code,
            fulfillment_responsibility: data.fulfillment_responsibility,
            owner_user_id: Some(owner_user_id),
            business_org_unit_id: normalize_required_text(
                data.business_org_unit_id,
                crate::error::messages::purchase_order::ORGANIZATION_REQUIRED,
                128,
                crate::error::messages::purchase_order::ORGANIZATION_TOO_LONG,
            )?,
            target_warehouse_id: data.target_warehouse_id,
            review_status: PurchaseReviewStatus::Pending,
            payment_progress: ProgressStatus::None,
            invoice_progress: ProgressStatus::None,
            fulfillment_progress: ProgressStatus::None,
            current_submission_id: None,
            approval_subject_version: 0,
            sourcing_delivery: PurchaseSourcingDelivery::default(),
        })
    }

    /// 校验调用方持有的乐观锁版本。
    ///
    /// 版本一致时返回 `Ok(())`。期望版本与实体当前版本不一致时返回领域错误。
    ///
    /// `expected` 为调用方读取到的期望版本。
    pub fn ensure_expected_version(&self, expected: u64) -> Result<()> {
        if self.base.version != expected {
            return Err(Error::from(crate::error::messages::purchase_order::ENSURE_EXPECTED_VERSION_PURCHASE_ORDER_REVISION_CHANGED));
        }
        Ok(())
    }

    /// 校验采购单仍可冻结新的审批提交。
    ///
    /// 草稿状态返回 `Ok(())`。非草稿状态返回领域错误。
    pub fn ensure_draft_for_submission(&self) -> Result<()> {
        self.ensure_draft()
    }

    /// 取得可提交审批的当前草稿提交。
    ///
    /// 采购单处于草稿且已挂接草稿提交时，返回类型化提交 ID。采购单不是草稿，或缺少当前草稿提交时返回领域错误。
    pub fn draft_submission_id(&self) -> Result<PurchaseOrderSubmissionId> {
        self.ensure_draft()?;
        self.current_submission_id.as_ref().map(|id| PurchaseOrderSubmissionId::new(id.clone())).ok_or_else(
            || {
                Error::from(
                    crate::error::messages::purchase_order::DRAFT_SUBMISSION_ID_PURCHASE_ORDER_DRAFT_MISSING,
                )
            },
        )
    }

    /// 校验采购单主状态是否允许最终通过动作生效。
    ///
    /// 本守卫只检查生命周期状态，不检查冻结提交指针，也不修改聚合。
    ///
    /// 主状态为 `IN_APPROVAL` 时返回 `Ok(())`。主状态不是审批中时返回领域错误。
    pub fn ensure_can_formalize(&self) -> Result<()> {
        if self.stable.status != PurchaseOrderStatus::InApproval {
            return Err(Error::from(
                crate::error::messages::purchase_order::ENSURE_CAN_FORMALIZE_REQUIRES_PENDING_APPROVAL,
            ));
        }
        Ok(())
    }

    /// 取得可正式化的冻结提交。
    ///
    /// 采购单处于审批中且已冻结提交时，返回类型化提交 ID。采购单不是审批中，或缺少冻结提交时返回领域错误。
    pub fn submission_id_for_formalization(&self) -> Result<PurchaseOrderSubmissionId> {
        if self.stable.status != PurchaseOrderStatus::InApproval {
            return Err(Error::from(crate::error::messages::purchase_order::SUBMISSION_ID_FOR_FORMALIZATION_REQUIRES_PENDING_APPROVAL));
        }
        self.current_submission_id.as_ref().map(|id| PurchaseOrderSubmissionId::new(id.clone())).ok_or_else(
            || Error::from(crate::error::messages::purchase_order::PURCHASE_ORDER_SUBMISSION_MISSING),
        )
    }

    /// 取得发起采购变更所需的当前生效版本。
    ///
    /// 采购单已生效或部分执行且存在当前版本时，返回类型化版本 ID。主状态不允许变更，或缺少当前生效版本时返回领域错误。
    pub fn revision_id_for_change(&self) -> Result<PurchaseOrderRevisionId> {
        if !self.stable.status.allows_change() {
            return Err(Error::from(
                crate::error::messages::purchase_order::REVISION_ID_FOR_CHANGE_REQUIRES_EFFECTIVE_ORDER,
            ));
        }
        self.stable
            .current_revision_id
            .as_ref()
            .map(|id| PurchaseOrderRevisionId::new(id.clone()))
            .ok_or_else(|| {
                Error::from(
                    crate::error::messages::purchase_order::PURCHASE_ORDER_EFFECTIVE_REVISION_DISALLOWED,
                )
            })
    }

    /// 挂接创建采购单时形成的首个草稿提交。采购单不是草稿，或已经挂接提交时返回领域错误。
    ///
    /// `submission_id` 为新建草稿提交稳定身份。
    pub fn attach_draft_submission(&mut self, submission_id: PurchaseOrderSubmissionId) -> Result<()> {
        self.ensure_draft()?;
        if self.current_submission_id.is_some() {
            return Err(Error::from(
                crate::error::messages::purchase_order::PURCHASE_ORDER_SUBMISSION_INVALID,
            ));
        }
        self.current_submission_id = Some(submission_id.to_string());
        Ok(())
    }

    /// 最终通过并切换当前生效版本。采购单不是审批中时返回领域错误。
    pub fn formalize_with_revision(
        &mut self,
        revision_id: PurchaseOrderRevisionId,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        self.formalize_approved(updated_by)?;
        self.stable.current_revision_id = Some(revision_id.to_string());
        Ok(())
    }

    /// 在采购变更生效后切换当前版本。采购单主状态不允许发起变更时返回领域错误。
    pub fn apply_change_revision(
        &mut self,
        revision_id: PurchaseOrderRevisionId,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        if !self.stable.status.allows_change() {
            return Err(Error::from(
                crate::error::messages::purchase_order::APPLY_CHANGE_REVISION_REQUIRES_EFFECTIVE_ORDER,
            ));
        }
        self.stable.current_revision_id = Some(revision_id.to_string());
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 一次性分配不可复用正式采购单号。
    ///
    /// 仅允许空号草稿调用；成功后不得再改写。
    ///
    /// 已有正式号、编号为空或超长时返回错误。
    pub fn assign_purchase_no(&mut self, purchase_no: impl Into<String>) -> Result<()> {
        if !self.purchase_no.is_empty() {
            return Err(Error::from(crate::error::messages::purchase_order::PURCHASE_ORDER_RESTRICTED));
        }
        self.purchase_no = normalize_required_text(
            purchase_no.into(),
            crate::error::messages::purchase_order::PURCHASE_ORDER_REQUIRED,
            PURCHASE_NO_MAX_LEN,
            crate::error::messages::purchase_order::PURCHASE_ORDER_TOO_LONG,
        )?;
        Ok(())
    }

    /// 更新采购单内容。
    ///
    /// 只允许在 `Draft` 状态执行（§7.4：生效后变化走采购变更单）；`purchase_no`/`sales_order_id`/`supplier_id`
    /// 是拆单关键字段，不允许修改。
    ///
    /// 状态不是草稿，或更新字段校验失败时返回错误。
    ///
    /// `resolve_term` 为供应商提供方的纯解析回调，仅更新付款条件时在代码规范化后调用。
    pub fn update(
        &mut self,
        update: PurchaseOrderUpdate,
        updated_by: impl Into<String>,
        resolve_term: impl FnOnce(&str) -> Result<PaymentTermFact>,
    ) -> Result<()> {
        self.ensure_draft()?;

        self.apply_payment_term(update.payment_term_code, resolve_term)?;
        if let Some(purchase_type) = update.purchase_type {
            self.purchase_type = purchase_type;
        }
        if let Some(responsibility) = update.fulfillment_responsibility {
            self.fulfillment_responsibility = responsibility;
        }
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 禁止草稿编辑修改创建依据冻结的付款条件。
    ///
    /// 未提供或与当前值一致时返回 `Ok(())`。请求试图修改付款条件时返回[`DraftLineEditViolation::PaymentTermChanged`]。
    ///
    /// `requested` 为客户端可选付款条件。
    pub fn ensure_payment_term_unchanged(
        &self,
        requested: Option<&str>,
    ) -> std::result::Result<(), super::draft_edit::DraftLineEditViolation> {
        if requested.is_some_and(|value| value.trim() != self.payment_term_code) {
            return Err(super::draft_edit::DraftLineEditViolation::PaymentTermChanged);
        }
        Ok(())
    }

    /// 旧财务审核提交入口。审批改造后不可达。
    ///
    /// 无成功返回值；调用必然失败。恒返回冲突，不得进入 `PENDING_FINANCE_REVIEW`。
    ///
    /// - `_current_submission_id`：旧入口传入的提交身份，不读取。
    /// - `_updated_by`：旧入口传入的操作人，不读取。
    pub fn submit_for_review(
        &mut self,
        _current_submission_id: impl Into<String>,
        _updated_by: impl Into<String>,
    ) -> Result<()> {
        Err(Error::from(crate::error::messages::purchase_order::PURCHASE_ORDER_APPROVAL_SUBMISSION_REQUIRED))
    }

    /// 采购草稿提交时关联本次冻结提交，递增审批主题版本并进入审批中。
    /// 返回供审批实例绑定的版本；非草稿或版本溢出时拒绝，不在实体内启动审批运行时。
    pub fn start_approval(
        &mut self,
        current_submission_id: impl Into<String>,
        updated_by: impl Into<String>,
    ) -> Result<u32> {
        self.ensure_draft()?;
        let next = self.approval_subject_version.checked_add(1).ok_or_else(|| {
            Error::from(crate::error::messages::purchase_order::APPROVAL_SUBMISSION_REVISION_OVERFLOW)
        })?;

        self.approval_subject_version = next;
        self.current_submission_id = Some(current_submission_id.into());
        self.stable.status = PurchaseOrderStatus::InApproval;
        self.stable.touch(updated_by);
        Ok(next)
    }

    /// 撤回当前采购审批时，将审批中采购单退回草稿，保留审批主题版本。
    /// 非审批中不能撤回；调用方负责恢复独立编辑副本及保存运行事实。
    pub fn cancel_approval(&mut self, updated_by: impl Into<String>) -> Result<()> {
        if self.stable.status != PurchaseOrderStatus::InApproval {
            return Err(Error::from(
                crate::error::messages::purchase_order::CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL,
            ));
        }
        self.stable.status = PurchaseOrderStatus::Draft;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 审批运行时驳回采购单时，仅接受当前审批实例冻结的主题版本，并将审批中采购单置为已驳回。
    /// 不改写冻结提交或递减版本；历史实例或非审批中状态不能作此决定。
    pub fn reject_approval(
        &mut self,
        expected_subject_version: u32,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        if self.approval_subject_version != expected_subject_version {
            return Err(Error::from(
                crate::error::messages::purchase_order::APPROVAL_SUBMISSION_REVISION_CHANGED,
            ));
        }
        if self.stable.status != PurchaseOrderStatus::InApproval {
            return Err(Error::from(
                crate::error::messages::purchase_order::REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL,
            ));
        }

        self.stable.status = PurchaseOrderStatus::Rejected;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 最终通过：仅 `IN_APPROVAL` 可进入生效。
    ///
    /// 不改写 `PurchaseReviewStatus`，审批结果取实例投影。
    ///
    /// 复用非变更状态守卫；不检查提交指针，也不改写财务审核状态。
    ///
    /// 主状态迁移到 `EFFECTIVE` 并更新审计人后返回 `Ok(())`。状态不是审批中时返回领域错误。
    pub fn formalize_approved(&mut self, updated_by: impl Into<String>) -> Result<()> {
        self.ensure_can_formalize()?;
        self.stable.status = PurchaseOrderStatus::Effective;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 旧财务审核结论入口。审批改造后不可达。
    ///
    /// 无成功返回值；调用必然失败。恒返回冲突，不得经 `PurchaseReviewStatus` 分支。
    ///
    /// - `_approved`：旧财务审核结论，不读取。
    /// - `_updated_by`：旧入口传入的操作人，不读取。
    pub fn apply_finance_review(&mut self, _approved: bool, _updated_by: impl Into<String>) -> Result<()> {
        Err(Error::from(crate::error::messages::purchase_order::PROCUREMENT_APPROVAL_DISALLOWED))
    }

    /// 推进主状态（§7.4 固定状态机）。
    ///
    /// 目标不是当前状态，且不在邻接矩阵中（含终态）时返回 [`Error::InvalidStateTransition`]。
    pub fn transition(&mut self, to: PurchaseOrderStatus, updated_by: impl Into<String>) -> Result<()> {
        ensure_transition(self.stable.status, to)?;
        self.stable.status = to;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 更新付款进度。无返回值；进度是下游付款事实的投影，由 P3 维护。
    pub fn set_payment_progress(&mut self, progress: ProgressStatus, updated_by: impl Into<String>) {
        self.payment_progress = progress;
        self.stable.touch(updated_by);
    }

    /// 更新收票进度。无返回值；进度是下游发票事实的投影，由 P3 维护。
    pub fn set_invoice_progress(&mut self, progress: ProgressStatus, updated_by: impl Into<String>) {
        self.invoice_progress = progress;
        self.stable.touch(updated_by);
    }

    /// 更新履约进度。无返回值；进度是入库/直发/电子交付/服务履约的投影，由 P3 维护。
    pub fn set_fulfillment_progress(&mut self, progress: ProgressStatus, updated_by: impl Into<String>) {
        self.fulfillment_progress = progress;
        self.stable.touch(updated_by);
    }

    /// 返回采购单当前责任人。
    ///
    /// 显式责任人存在时返回账号 ID。存量数据缺少责任人时返回错误；调用方必须先补齐责任，不得回退创建人。
    pub fn current_owner_user_id(&self) -> Result<&str> {
        self.owner_user_id
            .as_deref()
            .filter(|owner| !owner.trim().is_empty())
            .ok_or_else(|| Error::from(crate::error::messages::purchase_order::PURCHASE_ORDER_INVALID))
    }

    /// 取得入库任务必须使用的目标仓库。
    ///
    /// 入仓采购且已指定目标仓库时返回仓库 ID。非入仓采购或旧数据缺少目标仓库时返回错误，调用方不得选择任意默认仓库。
    pub fn target_warehouse_for_receipt(&self) -> Result<&WarehouseId> {
        if self.fulfillment_responsibility != FulfillmentResponsibility::Warehouse {
            return Err(Error::from(
                crate::error::messages::purchase_order::PURCHASE_ORDER_FULFILLMENT_INVALID,
            ));
        }
        self.target_warehouse_id.as_ref().ok_or_else(|| {
            Error::from(crate::error::messages::purchase_order::PURCHASE_ORDER_WAREHOUSE_INVALID)
        })
    }

    /// 采购单完成或作废后冻结责任人。
    pub fn can_reassign_owner(&self) -> bool {
        !matches!(self.stable.status, PurchaseOrderStatus::Completed | PurchaseOrderStatus::Voided)
    }

    /// 变更采购单当前责任人。目标账号为空或过长时返回错误；已完成、已作废采购单禁止变更责任。
    pub fn reassign_owner(
        &mut self,
        owner_user_id: impl Into<String>,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        if !self.can_reassign_owner() {
            return Err(Error::from(
                crate::error::messages::purchase_order::VOID_PURCHASE_ORDER_ALREADY_VOIDED,
            ));
        }
        let owner_user_id = normalize_required_text(
            owner_user_id.into(),
            crate::error::messages::purchase_order::PURCHASE_ORDER_PURCHASE_ORDER_REQUIRED,
            OWNER_USER_ID_MAX_LEN,
            crate::error::messages::purchase_order::PURCHASE_ORDER_PURCHASE_ORDER_TOO_LONG,
        )?;

        self.owner_user_id = Some(owner_user_id);
        self.stable.touch(updated_by);
        Ok(())
    }

    // 校验当前状态为草稿。
    //
    // 草稿状态返回 `Ok(())`。非草稿状态时返回错误。
    fn ensure_draft(&self) -> Result<()> {
        if !matches!(self.stable.status, PurchaseOrderStatus::Draft | PurchaseOrderStatus::Rejected) {
            return Err(Error::from(
                crate::error::messages::purchase_order::PURCHASE_ORDER_ENSURE_DRAFT_REQUIRES_DRAFT,
            ));
        }
        Ok(())
    }

    // 应用付款条件更新。付款条件为空、超长，或 `resolve_term` 返回错误时失败。
    //
    // - `payment_term_code`：可选付款条件；`None` 表示不修改。
    // - `resolve_term`：代码规范化后解析付款条件；其失败会原样返回。
    fn apply_payment_term(
        &mut self,
        payment_term_code: Option<String>,
        resolve_term: impl FnOnce(&str) -> Result<PaymentTermFact>,
    ) -> Result<()> {
        if let Some(payment_term_code) = payment_term_code {
            let payment_term_code = normalize_required_text(
                payment_term_code,
                crate::error::messages::purchase_order::PAYMENT_REQUIRED,
                PAYMENT_TERM_MAX_LEN,
                crate::error::messages::purchase_order::PAYMENT_TOO_LONG,
            )?;
            self.payment_term_code = resolve_term(&payment_term_code)?.canonical_code;
        }
        Ok(())
    }
}

// 入仓履约必须带目标仓，其他履约责任不得带目标仓。
fn ensure_target_warehouse(
    responsibility: FulfillmentResponsibility,
    target_warehouse_id: Option<&WarehouseId>,
) -> Result<()> {
    match (responsibility, target_warehouse_id) {
        (FulfillmentResponsibility::Warehouse, Some(_)) => Ok(()),
        (FulfillmentResponsibility::Warehouse, None) => {
            Err(Error::from(crate::error::messages::purchase_order::PROCUREMENT_WAREHOUSE_REQUIRED))
        },
        (_, None) => Ok(()),
        (_, Some(_)) => {
            Err(Error::from(crate::error::messages::purchase_order::PROCUREMENT_WAREHOUSE_DISALLOWED))
        },
    }
}

#[cfg(test)]
mod tests {

    use erp_core::common::state::ensure_transition;
    use erp_core::ids::{
        PurchaseOrderId, PurchaseOrderRevisionId, PurchaseOrderSubmissionId, SalesOrderId,
        SalesOrderRevisionId, SupplierAccountId,
    };

    use super::{
        ProgressStatus, PurchaseOrder, PurchaseOrderData, PurchaseOrderStatus, PurchaseOrderUpdate,
        PurchaseReviewStatus,
    };
    use crate::entity::purchase_order::types::{FulfillmentResponsibility, PurchaseType};

    fn order_data() -> PurchaseOrderData {
        PurchaseOrderData {
            business_org_unit_id: "org-procurement".to_string(),
            purchase_no: " PO-2026-0001 ".to_string(),
            sales_order_id: SalesOrderId::new("so-1"),
            sales_order_revision_id: SalesOrderRevisionId::new("sor-1"),
            creation_basis_id: "basis-1".to_string(),
            supplier_id: SupplierAccountId::new("sup-1"),
            purchase_type: PurchaseType::Physical,
            payment_term_code: " NET-30 ".to_string(),
            fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
            owner_user_id: " buyer-1 ".to_string(),
            target_warehouse_id: Some(erp_core::ids::WarehouseId::new("wh-1")),
        }
    }

    pub(super) fn new_order() -> PurchaseOrder {
        PurchaseOrder::new(
            PurchaseOrderId::new("po-1"),
            order_data(),
            "admin-1",
            crate::entity::test_support::payment_term,
        )
        .unwrap()
    }

    // 驳回保留版本与来源，编辑后仍已驳回，重提创建更高版本。
    #[test]
    fn rejected_order_remains_editable_until_resubmission() {
        let mut order = new_order();
        assert!(order.reject_approval(1, "approver").is_err());

        order.start_approval("submission-1", "buyer").unwrap();
        let version = order.approval_subject_version;
        order.reject_approval(1, "approver").unwrap();
        assert_eq!(order.stable.status, PurchaseOrderStatus::Rejected);
        assert_eq!(order.current_submission_id.as_deref(), Some("submission-1"));
        assert_eq!(order.approval_subject_version, version);
        assert!(order.reject_approval(1, "approver").is_err());

        order
            .update(PurchaseOrderUpdate::default(), "buyer", crate::entity::test_support::payment_term)
            .unwrap();
        assert_eq!(order.stable.status, PurchaseOrderStatus::Rejected);

        order.start_approval("submission-2", "buyer").unwrap();
        assert_eq!(order.approval_subject_version, version + 1);
        assert_eq!(order.stable.status, PurchaseOrderStatus::InApproval);
    }

    // 旧审批实例不得驳回新提交，失败不改变单据及当前提交。
    #[test]
    fn rejection_refuses_previous_approval_version() {
        let mut order = new_order();
        order.start_approval("submission-1", "buyer").unwrap();
        order.reject_approval(1, "approver").unwrap();
        order.start_approval("submission-2", "buyer").unwrap();
        let before = order.clone();

        assert_eq!(
            order.reject_approval(1, "approver").unwrap_err().to_string(),
            "审批提交版本已变化，不得驳回历史提交"
        );
        assert_eq!(order, before);

        order.reject_approval(2, "approver").unwrap();
        assert_eq!(order.stable.status, PurchaseOrderStatus::Rejected);
    }

    #[test]
    fn new_trims_and_initializes_defaults() {
        let order = new_order();
        assert_eq!(order.purchase_no, "PO-2026-0001");
        assert_eq!(order.payment_term_code, "POSTPAY_NET30");
        assert_eq!(order.stable.status(), PurchaseOrderStatus::Draft);
        assert_eq!(order.review_status, PurchaseReviewStatus::Pending);
        assert_eq!(order.payment_progress, ProgressStatus::None);
        assert_eq!(order.approval_subject_version, 0);
        assert!(order.current_submission_id.is_none());
        assert_eq!(order.current_owner_user_id().unwrap(), "buyer-1");
        assert_eq!(order.target_warehouse_for_receipt().unwrap().as_ref(), "wh-1");

        let mut legacy = order.clone();
        legacy.owner_user_id = None;
        assert!(legacy.current_owner_user_id().is_err());
    }

    #[test]
    fn new_allows_empty_purchase_no_and_rejects_overlong() {
        let empty = PurchaseOrderData {
            business_org_unit_id: "org-procurement".to_string(),
            purchase_no: "   ".to_string(),
            ..order_data()
        };
        let draft = PurchaseOrder::new(
            PurchaseOrderId::new("po-2"),
            empty,
            "admin-1",
            crate::entity::test_support::payment_term,
        )
        .unwrap();
        assert!(draft.purchase_no.is_empty());

        let overlong = PurchaseOrderData {
            business_org_unit_id: "org-procurement".to_string(),
            purchase_no: "p".repeat(65),
            ..order_data()
        };
        assert!(
            PurchaseOrder::new(
                PurchaseOrderId::new("po-3"),
                overlong,
                "admin-1",
                crate::entity::test_support::payment_term
            )
            .is_err()
        );

        let ambiguous_payment_term =
            PurchaseOrderData { payment_term_code: "先用后付".to_string(), ..order_data() };
        assert!(
            PurchaseOrder::new(
                PurchaseOrderId::new("po-4"),
                ambiguous_payment_term,
                "admin-1",
                crate::entity::test_support::payment_term
            )
            .is_err()
        );
    }

    #[test]
    fn assign_purchase_no_is_one_shot() {
        let mut order = PurchaseOrder::new(
            PurchaseOrderId::new("po-empty"),
            PurchaseOrderData {
                business_org_unit_id: "org-procurement".to_string(),
                purchase_no: String::new(),
                ..order_data()
            },
            "admin-1",
            crate::entity::test_support::payment_term,
        )
        .unwrap();
        order.assign_purchase_no(" PO-1 ").unwrap();
        assert_eq!(order.purchase_no, "PO-1");
        assert!(order.assign_purchase_no("PO-2").is_err());
    }

    #[test]
    fn draft_submission_and_change_revision_guards_are_derived_by_entity() {
        let mut order = new_order();
        assert!(order.draft_submission_id().is_err());
        order.attach_draft_submission(PurchaseOrderSubmissionId::new("sub-1")).unwrap();
        assert_eq!(order.draft_submission_id().unwrap().as_ref(), "sub-1");
        assert!(order.attach_draft_submission(PurchaseOrderSubmissionId::new("sub-2")).is_err());
        assert!(order.revision_id_for_change().is_err());

        order.start_approval("sub-1", "admin-1").unwrap();
        assert_eq!(order.submission_id_for_formalization().unwrap().as_ref(), "sub-1");

        order.formalize_with_revision(PurchaseOrderRevisionId::new("por-1"), "fin-1").unwrap();
        assert_eq!(order.revision_id_for_change().unwrap().as_ref(), "por-1");

        order.apply_change_revision(PurchaseOrderRevisionId::new("por-2"), "approver-1").unwrap();
        assert_eq!(order.revision_id_for_change().unwrap().as_ref(), "por-2");
        assert_eq!(order.stable.updated_by, "approver-1");
    }

    #[test]
    fn expected_version_guard_accepts_current_and_rejects_stale() {
        let order = new_order();
        order.ensure_expected_version(order.base.version).unwrap();
        assert!(order.ensure_expected_version(order.base.version.saturating_add(1)).is_err());
    }

    #[test]
    fn update_works_in_draft_and_is_rejected_after_submit() {
        let mut order = new_order();
        order
            .update(
                PurchaseOrderUpdate {
                    payment_term_code: Some(" PREPAY-30 ".to_string()),
                    purchase_type: Some(PurchaseType::Service),
                    fulfillment_responsibility: Some(FulfillmentResponsibility::Service),
                },
                "admin-2",
                crate::entity::test_support::payment_term,
            )
            .unwrap();
        assert_eq!(order.payment_term_code, "PREPAY_30");
        assert_eq!(order.purchase_type, PurchaseType::Service);
        assert_eq!(order.stable.updated_by, "admin-2");

        order.start_approval("sub-1", "admin-2").unwrap();
        assert_eq!(order.stable.status(), PurchaseOrderStatus::InApproval);
        assert_eq!(order.approval_subject_version, 1);
        assert!(
            order
                .update(
                    PurchaseOrderUpdate { payment_term_code: Some("X".to_string()), ..Default::default() },
                    "admin-3",
                    crate::entity::test_support::payment_term
                )
                .is_err()
        );
    }

    // 验证最终生效守卫只读取审批状态且不会修改聚合。
    //
    // `IN_APPROVAL` 且缺少提交指针仍通过这个状态专用守卫。
    //
    // 守卫意外检查提交指针或修改聚合时测试失败。
    #[test]
    fn ensure_can_formalize_is_state_only_and_non_mutating() {
        let mut order = new_order();
        order.start_approval("sub-1", "admin-1").unwrap();
        order.current_submission_id = None;
        let before = order.clone();

        order.ensure_can_formalize().unwrap();
        assert_eq!(order, before);
        assert!(order.submission_id_for_formalization().is_err());
    }

    // 验证最终生效守卫拒绝审批中之外的生命周期状态。
    //
    // 守卫必须保持最终通过动作既有的领域错误文本。
    #[test]
    fn ensure_can_formalize_rejects_non_approval_states() {
        let draft_error = new_order().ensure_can_formalize().unwrap_err();
        assert_eq!(draft_error.to_string(), "只有审批中的采购单可以在审批通过后生效，请核对采购单状态");

        let mut effective = new_order();
        effective.start_approval("sub-1", "admin-1").unwrap();
        effective.formalize_approved("fin-1").unwrap();
        assert!(effective.ensure_can_formalize().is_err());
    }

    #[test]
    fn start_cancel_and_formalize_follow_machine() {
        let mut order = new_order();
        order.start_approval("sub-1", "admin-1").unwrap();
        order.formalize_approved("fin-1").unwrap();
        assert_eq!(order.stable.status(), PurchaseOrderStatus::Effective);
        assert_eq!(order.approval_subject_version, 1);
        assert_eq!(order.review_status, PurchaseReviewStatus::Pending);

        let mut cancelled = new_order();
        cancelled.start_approval("sub-2", "admin-1").unwrap();
        cancelled.cancel_approval("fin-1").unwrap();
        assert_eq!(cancelled.stable.status(), PurchaseOrderStatus::Draft);
        assert_eq!(cancelled.approval_subject_version, 1);
        assert_eq!(cancelled.current_submission_id.as_deref(), Some("sub-2"));
    }

    #[test]
    fn legacy_finance_review_paths_fail_closed() {
        let mut order = new_order();
        assert!(order.submit_for_review("sub-1", "admin-1").is_err());
        assert!(order.apply_finance_review(true, "fin-1").is_err());
        assert!(order.formalize_approved("fin-1").is_err());
        assert!(order.cancel_approval("fin-1").is_err());
    }

    #[test]
    fn status_machine_directional_edges() {
        assert!(ensure_transition(PurchaseOrderStatus::Draft, PurchaseOrderStatus::Draft).is_ok());
        assert!(ensure_transition(PurchaseOrderStatus::Draft, PurchaseOrderStatus::InApproval).is_ok());
        assert!(ensure_transition(PurchaseOrderStatus::Draft, PurchaseOrderStatus::Voided).is_ok());
        assert!(ensure_transition(PurchaseOrderStatus::InApproval, PurchaseOrderStatus::Effective).is_ok());
        assert!(ensure_transition(PurchaseOrderStatus::InApproval, PurchaseOrderStatus::Draft).is_ok());
        assert!(
            ensure_transition(PurchaseOrderStatus::Draft, PurchaseOrderStatus::PendingFinanceReview).is_err()
        );
        assert!(
            ensure_transition(PurchaseOrderStatus::PendingFinanceReview, PurchaseOrderStatus::Effective)
                .is_err()
        );
        assert!(
            ensure_transition(PurchaseOrderStatus::Effective, PurchaseOrderStatus::PartiallyExecuted).is_ok()
        );
        assert!(
            ensure_transition(PurchaseOrderStatus::PartiallyExecuted, PurchaseOrderStatus::Completed).is_ok()
        );

        assert!(ensure_transition(PurchaseOrderStatus::Draft, PurchaseOrderStatus::Effective).is_err());
        assert!(ensure_transition(PurchaseOrderStatus::Effective, PurchaseOrderStatus::Draft).is_err());
        assert!(ensure_transition(PurchaseOrderStatus::Completed, PurchaseOrderStatus::Draft).is_err());
        assert!(ensure_transition(PurchaseOrderStatus::Voided, PurchaseOrderStatus::Draft).is_err());
        assert!(
            ensure_transition(PurchaseOrderStatus::Completed, PurchaseOrderStatus::PartiallyExecuted)
                .is_err()
        );
        assert!(ensure_transition(PurchaseOrderStatus::Effective, PurchaseOrderStatus::Completed).is_err());
    }

    #[test]
    fn progress_setters_touch_auditor() {
        let mut order = new_order();
        order.set_payment_progress(ProgressStatus::Partial, "fin-1");
        order.set_invoice_progress(ProgressStatus::Partial, "fin-1");
        order.set_fulfillment_progress(ProgressStatus::Completed, "wh-1");
        assert_eq!(order.payment_progress, ProgressStatus::Partial);
        assert_eq!(order.invoice_progress, ProgressStatus::Partial);
        assert_eq!(order.fulfillment_progress, ProgressStatus::Completed);
        assert_eq!(order.stable.updated_by, "wh-1");
    }

    #[test]
    fn enums_serialize_uppercase_and_expose_labels() {
        assert_eq!(
            serde_json::to_string(&PurchaseOrderStatus::PendingFinanceReview).unwrap(),
            "\"PENDING_FINANCE_REVIEW\""
        );
        assert_eq!(
            serde_json::to_string(&PurchaseOrderStatus::PartiallyExecuted).unwrap(),
            "\"PARTIALLY_EXECUTED\""
        );
        assert_eq!(serde_json::to_string(&PurchaseReviewStatus::Rejected).unwrap(), "\"REJECTED\"");
        assert_eq!(PurchaseOrderStatus::PartiallyExecuted.label(), "部分执行");
        assert_eq!(PurchaseOrderStatus::Voided.label(), "已作废");
        assert_eq!(PurchaseReviewStatus::Pending.label(), "待审核");
        assert_eq!(ProgressStatus::None.label(), "未开始");
    }

    // 付款条件在依据创建后保持不可变：缺省或同值放行，改写拒绝。
    #[test]
    fn payment_term_stays_immutable_after_basis_creation() {
        let order = new_order();
        assert_eq!(order.payment_term_code, "POSTPAY_NET30");
        assert!(order.ensure_payment_term_unchanged(None).is_ok());
        assert!(order.ensure_payment_term_unchanged(Some(" POSTPAY_NET30 ")).is_ok());
        assert_eq!(
            order.ensure_payment_term_unchanged(Some("PREPAY")),
            Err(crate::entity::purchase_order::draft_edit::DraftLineEditViolation::PaymentTermChanged)
        );
    }

    // 解析提供方只在原付款条件校验位置运行，不能提前到采购字段校验前。
    #[test]
    fn payment_resolver_preserves_creation_validation_order() {
        use std::cell::Cell;
        let called = Cell::new(false);
        let mut data = order_data();
        data.purchase_no = "p".repeat(65);
        let result = PurchaseOrder::new(PurchaseOrderId::new("po-parse"), data, "admin-1", |_| {
            called.set(true);
            Err(erp_core::Error::from("provider failure"))
        });
        assert!(result.is_err());
        assert!(!called.get());

        let mut data = order_data();
        data.creation_basis_id.clear();
        let result = PurchaseOrder::new(PurchaseOrderId::new("po-parse"), data, "admin-1", |code| {
            called.set(true);
            assert_eq!(code, "NET-30");
            Err(erp_core::Error::from("provider failure"))
        });
        assert_eq!(result.unwrap_err().to_string(), "provider failure");
        assert!(called.get());
    }

    // 未修改付款条件时不访问解析提供方；非草稿状态仍先拒绝更新。
    #[test]
    fn payment_resolver_skips_unchanged_term_and_non_draft_update() {
        let mut order = new_order();
        order
            .update(PurchaseOrderUpdate::default(), "admin-1", |_| {
                panic!("unchanged payment term must not invoke resolver")
            })
            .unwrap();

        order.stable.status = PurchaseOrderStatus::InApproval;
        let result = order.update(
            PurchaseOrderUpdate { payment_term_code: Some("NET-15".to_string()), ..Default::default() },
            "admin-1",
            |_| panic!("non-draft must fail before resolver"),
        );
        assert!(result.is_err());
    }
}
