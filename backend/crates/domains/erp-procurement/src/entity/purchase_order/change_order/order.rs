//! `purchase_change_order` 采购变更单（数据模型 §6.6）。
//!
//! 采购变更单只适用于实物与服务销售单（phase-1 §6.3）；已入库、已付款和已形成
//! 发票的事实不回退，生效事务把已通过复核的目标提交原样复制为新采购版本、版本行
//! 和销售分配（§6.6 必需约束，P3 编排）。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::stable::StableBase;
use erp_core::ids::{
    PurchaseChangeOrderId, PurchaseChangeSubmissionId, PurchaseOrderId, PurchaseOrderRevisionId,
};
use erp_core::validation::normalize_required_text;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::PurchaseChangeSubmission;
use crate::entity::purchase_order::types::status_display;

/// 变更原因最大长度。
const REASON_MAX_LEN: usize = 500;
/// 目标内容指纹最大长度。
const CONTENT_HASH_MAX_LEN: usize = 128;

/// 采购变更单状态（合同 §4.4.1 / §4.4.2：草稿、审批中、已生效、作废）。
///
/// 创建与提交均为 `Draft`，启动后 `InApproval`，最终通过 `Effective`。
/// 驳回进入 `Rejected`，保存保持该状态；重新提交推进版本并进入审批中。
/// 节点事实只存在于审批实例。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PurchaseChangeOrderStatus {
    /// 草稿。
    Draft,
    /// 审批中。
    #[serde(rename = "IN_APPROVAL")]
    InApproval,
    /// 本次审批已驳回，允许编辑重提。
    Rejected,
    /// 已生效。
    Effective,
    /// 作废。
    Voided,
}

status_display!(PurchaseChangeOrderStatus, {
    Draft => ("草稿", "DRAFT"),
    InApproval => ("审批中", "IN_APPROVAL"),
    Rejected => ("已驳回", "REJECTED"),
    Effective => ("已生效", "EFFECTIVE"),
    Voided => ("作废", "VOIDED"),
});

impl PurchaseChangeOrderStatus {
    /// 判断状态是否代表尚未结束的采购变更。草稿或审批中返回 `true`，已生效或作废返回 `false`。
    pub fn is_in_progress(self) -> bool {
        matches!(self, Self::Draft | Self::Rejected | Self::InApproval)
    }
}

/// 采购变更单创建数据（不含系统字段）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseChangeOrderData {
    /// 原采购单。
    pub purchase_order_id: PurchaseOrderId,
    /// 基准版本。
    pub base_revision_id: PurchaseOrderRevisionId,
    /// 采购变化原因。
    pub reason: String,
}

/// 采购变更单更新数据。
///
/// 内容编辑只允许在草稿状态（§7.4：生效后变化走变更单，变更单自身草稿可编辑）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PurchaseChangeOrderUpdate {
    /// 采购变化原因；`None` 表示不修改。
    pub reason: Option<String>,
    /// 当前不可变目标提交；`None` 表示不修改。
    pub current_submission_id: Option<PurchaseChangeSubmissionId>,
    /// 目标提交内容指纹；`None` 表示不修改。
    pub target_content_hash: Option<String>,
    /// 生效后形成的新采购版本；`None` 表示不修改。
    pub effective_revision_id: Option<PurchaseOrderRevisionId>,
}

/// 采购变更单实体（可编辑单据草稿，数据模型 §6.6）。
///
/// `StableBase` 未派生 `PartialEq`，因此本实体手工实现全字段语义相等。
#[derive(Debug, Serialize, Deserialize, Clone, Entity)]
pub struct PurchaseChangeOrder {
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub stable: StableBase<PurchaseChangeOrderStatus>,
    /// 原采购单。
    pub purchase_order_id: PurchaseOrderId,
    /// 基准版本。
    pub base_revision_id: PurchaseOrderRevisionId,
    /// 采购变化原因。
    pub reason: String,
    /// 当前不可变目标提交。
    pub current_submission_id: Option<PurchaseChangeSubmissionId>,
    /// 目标提交内容指纹。
    pub target_content_hash: Option<String>,
    /// 生效后形成的新采购版本。
    pub effective_revision_id: Option<PurchaseOrderRevisionId>,
    /// 审批提交版本，初值 0。
    #[serde(default)]
    pub approval_subject_version: u32,
}

impl PartialEq for PurchaseChangeOrder {
    // 逐字段比较采购变更单，仅持有相同标识不视为内容相等。
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.stable.status == other.stable.status
            && self.stable.current_revision_id == other.stable.current_revision_id
            && self.stable.created_by == other.stable.created_by
            && self.stable.updated_by == other.stable.updated_by
            && self.purchase_order_id == other.purchase_order_id
            && self.base_revision_id == other.base_revision_id
            && self.reason == other.reason
            && self.current_submission_id == other.current_submission_id
            && self.target_content_hash == other.target_content_hash
            && self.effective_revision_id == other.effective_revision_id
            && self.approval_subject_version == other.approval_subject_version
    }
}

impl Eq for PurchaseChangeOrder {}

impl PurchaseChangeOrder {
    /// 单据自身的版本和状态是否仍允许首次审批。
    pub fn is_initial_approval_draft(&self) -> bool {
        self.stable.status == PurchaseChangeOrderStatus::Draft
            && self.approval_subject_version == 0
            && self.current_submission_id.is_none()
            && self.target_content_hash.is_none()
            && self.effective_revision_id.is_none()
    }

    /// 创建采购变更单。
    ///
    /// 完成变更原因校验与规范化；初始状态为 `Draft`。
    ///
    /// 变更原因为空或超长时返回错误。
    ///
    /// - `id`：实体主键（`erp_core::ids::PurchaseChangeOrderId`）。
    /// - `created_by`：创建人（账号或系统身份）。
    pub fn new(
        id: PurchaseChangeOrderId,
        data: PurchaseChangeOrderData,
        created_by: impl Into<String>,
    ) -> Result<Self> {
        let reason = normalize_required_text(
            data.reason,
            crate::error::messages::purchase_order::PROCUREMENT_REASON_REQUIRED,
            REASON_MAX_LEN,
            crate::error::messages::purchase_order::PROCUREMENT_REASON_TOO_LONG,
        )?;
        Ok(Self {
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(PurchaseChangeOrderStatus::Draft, created_by),
            purchase_order_id: data.purchase_order_id,
            base_revision_id: data.base_revision_id,
            reason,
            current_submission_id: None,
            target_content_hash: None,
            effective_revision_id: None,
            approval_subject_version: 0,
        })
    }

    /// 校验调用方持有的乐观锁版本。
    ///
    /// 版本一致时返回 `Ok(())`。期望版本与实体当前版本不一致时返回领域错误。
    ///
    /// `expected` 为调用方读取到的期望版本。
    pub fn ensure_expected_version(&self, expected: u64) -> Result<()> {
        if self.base.version != expected {
            return Err(Error::from(
                crate::error::messages::purchase_order::PROCUREMENT_CHANGE_ORDER_REVISION_CHANGED,
            ));
        }
        Ok(())
    }

    /// 冻结新的采购变更审批提交前，允许草稿或已驳回的变更单重新编辑与提交；审批中和其他状态不得重复提交。
    pub fn ensure_draft_for_submission(&self) -> Result<()> {
        if !matches!(
            self.stable.status,
            PurchaseChangeOrderStatus::Draft | PurchaseChangeOrderStatus::Rejected
        ) {
            return Err(Error::from(crate::error::messages::purchase_order::ENSURE_DRAFT_FOR_SUBMISSION_CHANGE_ORDER_SUBMISSION_CHANGED));
        }
        Ok(())
    }

    /// 解析最终生效动作必须使用的当前冻结提交。
    ///
    /// 返回当前冻结提交的类型化稳定身份。变更单尚未提交，或请求提交与当前冻结提交不一致时返回领域错误。
    ///
    /// `requested` 为可选的调用方提交 ID；空值表示直接采用当前冻结提交。
    pub fn submission_id_for_effect(&self, requested: Option<&str>) -> Result<PurchaseChangeSubmissionId> {
        let current = self.current_submission_id.clone().ok_or_else(|| {
            Error::from(crate::error::messages::purchase_order::CHANGE_ORDER_SUBMISSION_CHANGED)
        })?;
        if let Some(requested) = requested.map(str::trim).filter(|value| !value.is_empty())
            && requested != current.as_ref()
        {
            return Err(Error::from(crate::error::messages::purchase_order::SUBMISSION_REQUIRED_DISALLOWED));
        }
        Ok(current)
    }

    /// 校验当前审批仍引用本变更单的待处理冻结提交。
    ///
    /// 提交身份、所属单据、基准版本和待处理状态一致时成功。历史提交、跨单据提交、错误基准或非待处理提交均拒绝。
    ///
    /// `submission` 为同一事务按当前提交指针读取的提交。
    pub fn ensure_current_approval_submission(&self, submission: &PurchaseChangeSubmission) -> Result<()> {
        if self.current_submission_id.as_ref().map(AsRef::as_ref) != Some(submission.base.id.as_str())
            || submission.purchase_change_order_id.as_ref() != self.base.id
            || submission.base_revision_id != self.base_revision_id
            || submission.base.is_deleted()
            || submission.submitted_at.is_none()
            || submission.submitted_by.is_none()
        {
            return Err(Error::from(
                crate::error::messages::purchase_order::PROCUREMENT_APPROVAL_SUBMISSION_CHANGED,
            ));
        }
        submission.ensure_pending()
    }

    /// 校验变更基准版本仍是采购单当前生效版本。
    ///
    /// 基准版本一致时返回 `Ok(())`。原采购单缺少当前版本，或当前版本已偏离变更基准时返回领域错误。
    pub fn ensure_base_revision_current(&self, current_revision_id: Option<&str>) -> Result<()> {
        if current_revision_id != Some(self.base_revision_id.as_ref()) {
            return Err(Error::from(
                crate::error::messages::purchase_order::BASE_REVISION_CURRENT_REVISION_CHANGED,
            ));
        }
        Ok(())
    }

    /// 更新采购变更单。
    ///
    /// 原因/目标提交等内容只允许在草稿状态编辑；状态与生效版本由P3 按 §6.6/§8.1 第 3 条编排（`purchase_order_id`、
    /// `base_revision_id` 不可修改）。
    ///
    /// 更新包含内容字段且状态不是草稿，或原因、内容指纹为空或超长时返回错误。
    pub fn update(&mut self, update: PurchaseChangeOrderUpdate, updated_by: impl Into<String>) -> Result<()> {
        self.apply_content(update, updated_by)
    }

    /// 提交时更新变更原因；缺省、空白或与现值相同时沿用原原因。
    ///
    /// 原因沿用或更新成功时返回 `Ok(())`；沿用时不改写更新人。原因发生变化且变更单不是草稿，或原因超长时返回领域错误。
    ///
    /// `reason` 为提交携带的可选变更原因。
    pub fn update_submission_reason(&mut self, reason: Option<&str>, updated_by: &str) -> Result<()> {
        let Some(reason) = reason.map(str::trim).filter(|value| !value.is_empty()) else {
            return Ok(());
        };
        if reason == self.reason {
            return Ok(());
        }
        self.update(
            PurchaseChangeOrderUpdate { reason: Some(reason.to_string()), ..Default::default() },
            updated_by,
        )
    }

    // 应用内容更新（草稿门禁）。更新包含内容字段且状态不是草稿，或原因、内容指纹为空或超长时返回错误。
    fn apply_content(
        &mut self,
        update: PurchaseChangeOrderUpdate,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        if update_has_content(&update)
            && !matches!(
                self.stable.status,
                PurchaseChangeOrderStatus::Draft | PurchaseChangeOrderStatus::Rejected
            )
        {
            return Err(Error::from(crate::error::messages::purchase_order::APPLY_CONTENT_REQUIRES_DRAFT));
        }

        if let Some(reason) = update.reason {
            self.reason = normalize_required_text(
                reason,
                crate::error::messages::purchase_order::PROCUREMENT_REASON_REQUIRED,
                REASON_MAX_LEN,
                crate::error::messages::purchase_order::PROCUREMENT_REASON_TOO_LONG,
            )?;
        }
        if let Some(submission_id) = update.current_submission_id {
            self.current_submission_id = Some(submission_id);
        }
        if let Some(hash) = update.target_content_hash {
            self.target_content_hash = Some(normalize_required_text(
                hash,
                crate::error::messages::purchase_order::VALIDATION_CHANGED,
                CONTENT_HASH_MAX_LEN,
                crate::error::messages::purchase_order::VALIDATION_CHANGED_TOO_LONG,
            )?);
        }
        if let Some(revision_id) = update.effective_revision_id {
            self.effective_revision_id = Some(revision_id);
        }
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 提交并启动审批：递增 `approval_subject_version` 并进入 `IN_APPROVAL`。
    ///
    /// 版本使用 checked add，成功后不回退。不得改写 `BaseModel.version`。
    ///
    /// 返回冻结后的提交版本。非草稿、指纹非法或版本溢出时返回冲突。
    ///
    /// `submission_id` 为本次冻结的不可变目标提交。
    pub fn start_approval(
        &mut self,
        submission_id: PurchaseChangeSubmissionId,
        target_content_hash: impl Into<String>,
        updated_by: impl Into<String>,
    ) -> Result<u32> {
        if !matches!(
            self.stable.status,
            PurchaseChangeOrderStatus::Draft | PurchaseChangeOrderStatus::Rejected
        ) {
            return Err(Error::from(crate::error::messages::purchase_order::START_APPROVAL_REQUIRES_DRAFT));
        }
        let next = self.approval_subject_version.checked_add(1).ok_or_else(|| {
            Error::from(crate::error::messages::purchase_order::APPROVAL_SUBMISSION_REVISION_OVERFLOW)
        })?;
        let target_content_hash = normalize_required_text(
            target_content_hash.into(),
            crate::error::messages::purchase_order::VALIDATION_CHANGED,
            CONTENT_HASH_MAX_LEN,
            crate::error::messages::purchase_order::VALIDATION_CHANGED_TOO_LONG,
        )?;

        self.approval_subject_version = next;
        self.current_submission_id = Some(submission_id);
        self.target_content_hash = Some(target_content_hash);
        self.stable.status = PurchaseChangeOrderStatus::InApproval;
        self.stable.touch(updated_by);
        Ok(next)
    }

    /// 撤回审批：回到草稿，且 `approval_subject_version` 不回退。
    ///
    /// 审批中变更单回到草稿时返回 `Ok(())`。非审批中时返回冲突。
    pub fn cancel_approval(&mut self, updated_by: impl Into<String>) -> Result<()> {
        if self.stable.status != PurchaseChangeOrderStatus::InApproval {
            return Err(Error::from(crate::error::messages::purchase_order::PURCHASE_ORDER_CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL));
        }
        self.stable.status = PurchaseChangeOrderStatus::Draft;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 终止本次审批并允许保存后重新提交。
    ///
    /// 状态改为已驳回，冻结提交和提交版本保留。非审批中状态返回领域错误。
    ///
    /// - `expected_subject_version`：当前实例冻结的审批提交版本。
    /// - `updated_by`：当前审批决定人。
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
        if self.stable.status != PurchaseChangeOrderStatus::InApproval {
            return Err(Error::from(crate::error::messages::purchase_order::PURCHASE_ORDER_REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL));
        }
        self.stable.status = PurchaseChangeOrderStatus::Rejected;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 作废草稿变更单：仅 `DRAFT` 可进入 `VOIDED`，原采购单当前版本保持不变。
    ///
    /// 草稿进入作废时返回 `Ok(())`。审批中、已生效或已作废时返回冲突；审批中须先撤回。
    pub fn void(&mut self, updated_by: impl Into<String>) -> Result<()> {
        if !matches!(
            self.stable.status,
            PurchaseChangeOrderStatus::Draft | PurchaseChangeOrderStatus::Rejected
        ) {
            return Err(Error::from(crate::error::messages::purchase_order::VOID_REQUIRES_PENDING_APPROVAL));
        }
        self.stable.status = PurchaseChangeOrderStatus::Voided;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 最终通过并生效：仅 `IN_APPROVAL` 可进入 `EFFECTIVE`。
    ///
    /// 写入生效版本并进入 `EFFECTIVE` 时返回 `Ok(())`。状态不是审批中时返回冲突。
    pub fn apply_effective(
        &mut self,
        effective_revision_id: PurchaseOrderRevisionId,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        self.ensure_can_take_effect()?;
        self.effective_revision_id = Some(effective_revision_id);
        self.stable.status = PurchaseChangeOrderStatus::Effective;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 校验采购变更单是否允许最终生效。
    ///
    /// 审批中返回 `Ok(())`；只检查主状态，不附加冻结提交或版本条件。非审批中状态返回最终生效的领域错误。
    pub fn ensure_can_take_effect(&self) -> Result<()> {
        if self.stable.status != PurchaseChangeOrderStatus::InApproval {
            return Err(Error::from(
                crate::error::messages::purchase_order::ENSURE_CAN_TAKE_EFFECT_REQUIRES_PENDING_APPROVAL,
            ));
        }
        Ok(())
    }
}

// 判断更新数据是否包含内容字段。包含原因/目标提交/内容指纹/生效版本任一字段时返回 `true`。
fn update_has_content(update: &PurchaseChangeOrderUpdate) -> bool {
    update.reason.is_some()
        || update.current_submission_id.is_some()
        || update.target_content_hash.is_some()
        || update.effective_revision_id.is_some()
}

#[cfg(test)]
mod tests {
    use erp_core::ids::{
        PurchaseChangeOrderId, PurchaseChangeSubmissionId, PurchaseOrderId, PurchaseOrderRevisionId,
    };

    use super::{
        PurchaseChangeOrder, PurchaseChangeOrderData, PurchaseChangeOrderStatus, PurchaseChangeOrderUpdate,
    };

    fn change_data() -> PurchaseChangeOrderData {
        PurchaseChangeOrderData {
            purchase_order_id: PurchaseOrderId::new("po-1"),
            base_revision_id: PurchaseOrderRevisionId::new("por-1"),
            reason: " 成本上涨调整 ".to_string(),
        }
    }

    // 已驳回目标可修改或原内容重提，旧冻结目标不被删除。
    #[test]
    fn rejected_change_keeps_target_and_allows_resubmission() {
        let mut order =
            PurchaseChangeOrder::new(PurchaseChangeOrderId::new("change"), change_data(), "buyer").unwrap();
        assert!(order.reject_approval(1, "approver").is_err());

        order.start_approval(PurchaseChangeSubmissionId::new("first"), "hash", "buyer").unwrap();
        order.reject_approval(1, "approver").unwrap();
        assert_eq!(order.stable.status, PurchaseChangeOrderStatus::Rejected);
        assert_eq!(order.current_submission_id.as_ref().unwrap().as_ref(), "first");
        assert!(order.reject_approval(1, "approver").is_err());

        order.update_submission_reason(Some("补充变更理由"), "buyer").unwrap();
        assert_eq!(order.stable.status, PurchaseChangeOrderStatus::Rejected);
        order.start_approval(PurchaseChangeSubmissionId::new("second"), "hash", "buyer").unwrap();
        assert_eq!(order.approval_subject_version, 2);
    }

    // 重提后来自旧实例的驳回不得修改新的审批版本。
    #[test]
    fn rejection_refuses_previous_approval_version() {
        let mut order =
            PurchaseChangeOrder::new(PurchaseChangeOrderId::new("change"), change_data(), "buyer").unwrap();
        order.start_approval(PurchaseChangeSubmissionId::new("first"), "hash", "buyer").unwrap();
        order.reject_approval(1, "approver").unwrap();
        order.start_approval(PurchaseChangeSubmissionId::new("second"), "hash", "buyer").unwrap();
        let before = order.clone();

        assert_eq!(
            order.reject_approval(1, "approver").unwrap_err().to_string(),
            "审批提交版本已变化，不得驳回历史提交"
        );
        assert_eq!(order, before);

        order.reject_approval(2, "approver").unwrap();
        assert_eq!(order.stable.status, PurchaseChangeOrderStatus::Rejected);
    }

    #[test]
    fn change_order_new_trims_reason_and_starts_draft() {
        let order =
            PurchaseChangeOrder::new(PurchaseChangeOrderId::new("pco-1"), change_data(), "admin-1").unwrap();
        assert_eq!(order.reason, "成本上涨调整");
        assert_eq!(order.stable.status(), PurchaseChangeOrderStatus::Draft);
        assert_eq!(order.approval_subject_version, 0);
        assert!(order.current_submission_id.is_none());
    }

    // 只有草稿可作废；审批中须先撤回，终态不得再次作废。
    #[test]
    fn void_only_from_draft() {
        let mut order =
            PurchaseChangeOrder::new(PurchaseChangeOrderId::new("pco-1"), change_data(), "admin-1").unwrap();
        order.start_approval(PurchaseChangeSubmissionId::new("pcs-1"), "hash-1", "admin-1").unwrap();
        assert!(order.void("buyer").is_err());
        assert_eq!(order.stable.status(), PurchaseChangeOrderStatus::InApproval);

        order.cancel_approval("buyer").unwrap();
        order.void("buyer").unwrap();
        assert_eq!(order.stable.status(), PurchaseChangeOrderStatus::Voided);
        assert!(!order.stable.status().is_in_progress());
        assert!(order.void("buyer").is_err());
    }

    #[test]
    fn change_order_version_submission_and_base_revision_guards_are_owned_by_entity() {
        let mut order =
            PurchaseChangeOrder::new(PurchaseChangeOrderId::new("pco-1"), change_data(), "admin-1").unwrap();
        order.ensure_expected_version(order.base.version).unwrap();
        assert!(order.ensure_expected_version(order.base.version.saturating_add(1)).is_err());

        order.ensure_draft_for_submission().unwrap();
        assert!(order.submission_id_for_effect(None).is_err());
        order.start_approval(PurchaseChangeSubmissionId::new("pcs-1"), "hash-1", "admin-1").unwrap();
        assert_eq!(order.submission_id_for_effect(Some("pcs-1")).unwrap().as_ref(), "pcs-1");
        assert!(order.submission_id_for_effect(Some("pcs-old")).is_err());

        order.ensure_base_revision_current(Some("por-1")).unwrap();
        assert!(order.ensure_base_revision_current(Some("por-2")).is_err());
    }

    #[test]
    fn change_order_update_gates_content_on_draft() {
        let mut order =
            PurchaseChangeOrder::new(PurchaseChangeOrderId::new("pco-1"), change_data(), "admin-1").unwrap();
        order
            .update(
                PurchaseChangeOrderUpdate {
                    reason: Some("价格下降".to_string()),
                    current_submission_id: Some(PurchaseChangeSubmissionId::new("pcs-1")),
                    target_content_hash: Some("hash-1".to_string()),
                    ..Default::default()
                },
                "admin-2",
            )
            .unwrap();
        assert_eq!(order.reason, "价格下降");
        assert_eq!(order.stable.updated_by, "admin-2");

        order.start_approval(PurchaseChangeSubmissionId::new("pcs-1"), "hash-1", "admin-2").unwrap();
        assert_eq!(order.stable.status(), PurchaseChangeOrderStatus::InApproval);
        assert_eq!(order.approval_subject_version, 1);

        assert!(
            order
                .update(
                    PurchaseChangeOrderUpdate { reason: Some("再改".to_string()), ..Default::default() },
                    "admin-3",
                )
                .is_err(),
            "非草稿不得编辑内容"
        );
    }

    // 提交进入审批中；撤回不回退版本；最终通过进入生效。
    #[test]
    fn start_approval_cancel_and_apply_effective() {
        let mut order =
            PurchaseChangeOrder::new(PurchaseChangeOrderId::new("pco-1"), change_data(), "admin-1").unwrap();
        let version =
            order.start_approval(PurchaseChangeSubmissionId::new("pcs-1"), "hash-1", "submitter-1").unwrap();
        assert_eq!(version, 1);
        assert_eq!(order.stable.status(), PurchaseChangeOrderStatus::InApproval);
        assert_eq!(order.approval_subject_version, 1);
        assert_eq!(order.stable.updated_by, "submitter-1");

        order.cancel_approval("admin-2").unwrap();
        assert_eq!(order.stable.status(), PurchaseChangeOrderStatus::Draft);
        assert_eq!(order.approval_subject_version, 1);
        assert_eq!(order.current_submission_id.as_ref().map(ToString::to_string).as_deref(), Some("pcs-1"));

        let next =
            order.start_approval(PurchaseChangeSubmissionId::new("pcs-2"), "hash-2", "submitter-2").unwrap();
        assert_eq!(next, 2);
        order.apply_effective(PurchaseOrderRevisionId::new("por-2"), "approver-1").unwrap();
        assert_eq!(order.stable.status(), PurchaseChangeOrderStatus::Effective);
        assert_eq!(order.approval_subject_version, 2);
        assert!(order.start_approval(PurchaseChangeSubmissionId::new("pcs-3"), "h", "u").is_err());
        assert!(order.cancel_approval("u").is_err());
        assert!(order.apply_effective(PurchaseOrderRevisionId::new("por-3"), "u").is_err());
    }

    // 内容更新不得改写状态；状态只能经签署邻接方法迁移。
    #[test]
    fn update_cannot_rewrite_status() {
        let mut order =
            PurchaseChangeOrder::new(PurchaseChangeOrderId::new("pco-1"), change_data(), "admin-1").unwrap();
        order
            .update(
                PurchaseChangeOrderUpdate { reason: Some("仅改原因".to_string()), ..Default::default() },
                "admin-2",
            )
            .unwrap();
        assert_eq!(order.stable.status(), PurchaseChangeOrderStatus::Draft);
        assert_eq!(order.reason, "仅改原因");
    }

    #[test]
    fn change_order_new_rejects_empty_reason() {
        let data = PurchaseChangeOrderData { reason: "   ".to_string(), ..change_data() };
        assert!(PurchaseChangeOrder::new(PurchaseChangeOrderId::new("pco-2"), data, "admin-1").is_err());
    }

    #[test]
    fn final_effect_guard_checks_only_state_without_mutating_order() {
        for status in [
            PurchaseChangeOrderStatus::Draft,
            PurchaseChangeOrderStatus::InApproval,
            PurchaseChangeOrderStatus::Effective,
            PurchaseChangeOrderStatus::Voided,
        ] {
            let mut order =
                PurchaseChangeOrder::new(PurchaseChangeOrderId::new("pco-1"), change_data(), "admin-1")
                    .unwrap();
            order.stable.status = status;
            let before = order.clone();
            let result = order.ensure_can_take_effect();
            if status == PurchaseChangeOrderStatus::InApproval {
                result.unwrap();
                assert!(order.current_submission_id.is_none());
            } else {
                assert_eq!(
                    result.unwrap_err().to_string(),
                    "只有审批中的采购变更单可以在审批通过后生效，请核对变更单状态"
                );
            }
            assert_eq!(order, before);
        }
    }

    #[test]
    fn submission_reason_reuses_existing_values_without_reopening_content_editing() {
        for status in [
            PurchaseChangeOrderStatus::Draft,
            PurchaseChangeOrderStatus::InApproval,
            PurchaseChangeOrderStatus::Effective,
            PurchaseChangeOrderStatus::Voided,
        ] {
            let mut order =
                PurchaseChangeOrder::new(PurchaseChangeOrderId::new("pco-1"), change_data(), "admin-1")
                    .unwrap();
            order.stable.status = status;
            let before = order.clone();
            for reason in [None, Some("  "), Some(" 成本上涨调整 ")] {
                order.update_submission_reason(reason, "submitter").unwrap();
                assert_eq!(order, before);
            }

            if status != PurchaseChangeOrderStatus::Draft {
                let error = order.update_submission_reason(Some("新原因"), "submitter").unwrap_err();
                assert_eq!(error.to_string(), "只有草稿状态的采购变更单可以编辑内容");
                assert_eq!(order, before);
            }
        }
    }

    #[test]
    fn submission_reason_normalizes_changes_and_keeps_state_error_before_length_error() {
        let mut order =
            PurchaseChangeOrder::new(PurchaseChangeOrderId::new("pco-1"), change_data(), "admin-1").unwrap();
        order.update_submission_reason(Some(" 新原因 "), "submitter").unwrap();
        assert_eq!(order.reason, "新原因");
        assert_eq!(order.stable.updated_by, "submitter");

        let too_long = "因".repeat(501);
        let before = order.clone();
        assert_eq!(
            order.update_submission_reason(Some(&too_long), "other").unwrap_err().to_string(),
            "采购变化原因过长"
        );
        assert_eq!(order, before);

        order.stable.status = PurchaseChangeOrderStatus::InApproval;
        assert_eq!(
            order.update_submission_reason(Some(&too_long), "other").unwrap_err().to_string(),
            "只有草稿状态的采购变更单可以编辑内容"
        );
    }
}
