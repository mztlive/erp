//! 不可变提交材料；重新提交不能覆盖旧审批的完整审核依据。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::{PurchasePaymentRequest, PurchasePaymentRequestStatus};

/// 一轮申请提交及其精确审批实例的完整脱敏材料。
#[derive(Debug, Clone, Serialize, Deserialize, Entity, PartialEq, Eq)]
pub struct PurchasePaymentRequestSubmissionSnapshot {
    #[serde(flatten)]
    pub base: BaseModel,
    pub request_id: String,
    pub submission_version: u32,
    pub approval_instance_id: String,
    pub request: PurchasePaymentRequest,
}

impl PurchasePaymentRequestSubmissionSnapshot {
    /// 申请本轮提交并绑定审批实例后，复制完整冻结材料；快照以申请和提交版本定位，供后续审批精确回看该轮内容。
    /// 返回独立的不可变副本，身份由申请与提交版本确定。
    /// 非审批中、缺少来源、提交版本或审批实例时返回错误。
    ///
    /// 输入约定：
    /// - `request`：当前事务已提交并写入审批绑定的申请。
    pub fn freeze(request: &PurchasePaymentRequest) -> Result<Self> {
        let instance = request
            .approval_instance_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .ok_or_else(|| Error::from(crate::error::messages::payable::PAYMENT_SUBMISSION_MISSING))?;
        if request.status != PurchasePaymentRequestStatus::InApproval
            || request.submission_version == 0
            || request.submission_version != request.approval_subject_version
            || request.lines.is_empty()
            || !request.has_funding_snapshot()
        {
            return Err(Error::from(crate::error::messages::payable::FREEZE_REQUIRES_ELIGIBLE_STATE));
        }

        Ok(Self {
            base: BaseModel::new(format!(
                "payment-request-submission-{}-{}",
                request.base.id, request.submission_version
            )),
            request_id: request.base.id.clone(),
            submission_version: request.submission_version,
            approval_instance_id: instance.to_owned(),
            request: request.clone(),
        })
    }
}
