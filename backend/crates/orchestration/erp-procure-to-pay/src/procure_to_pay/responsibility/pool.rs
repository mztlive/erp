//! 全池成员资格使用调用方原事务核验，询价池使用询价处理权限。
use std::collections::HashSet;

use application_core::AuditActor;
use erp_core::AccountKind;
use erp_permissions::purchase_order;
use erp_procurement::dto::procurement_responsibility::ProcurementResponsibilityResolutionView;
use erp_procurement::entity::procurement_responsibility::{
    ProcurementResponsibilityRuleData, ProcurementResponsibilityRuleType, ResolutionPurpose,
};
use persistence_core::Executor;

use super::ProcurementResponsibilityProcess;
use super::resolver::ResolutionInput;
use crate::procure_to_pay::responsibility::eligibility::ProcurementInquiryEligibility;
use crate::{Error, Result};

impl ProcurementResponsibilityProcess {
    // 在调用方执行器中重验全部成员的账号；询价池同时重验询价权限和组织。
    //
    // `data` 为待维护的规则，`executor` 为当前执行器。全部成员满足对应业务资格时返回空值。任一成员失效、缺少权限或组织时拒绝整个规则维护。
    pub(super) async fn validate_pool(
        &self,
        data: &ProcurementResponsibilityRuleData,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        for owner in &data.owner_user_ids {
            if data.rule_type == ProcurementResponsibilityRuleType::Inquiry {
                ProcurementInquiryEligibility::new(self.db.clone(), self.rbac.clone())
                    .assignment_owner(owner, executor)
                    .await?;
            } else {
                let actor = AuditActor::new(owner.clone(), owner.clone(), AccountKind::Admin);
                let permission = purchase_order::CREATE;
                let qualified = self
                    .rbac
                    .permissions(&actor, std::slice::from_ref(&permission), executor)
                    .await?
                    .ok_or_else(|| {
                        Error::ValidationError(crate::errors::formatting::procure_to_pay!(
                            procurement_owner_login_required,
                            owner = owner
                        ))
                    })?;
                if !qualified.same_role(std::slice::from_ref(&permission)) {
                    return Err(Error::BusinessLogicError(crate::errors::formatting::procure_to_pay!(
                        procurement_owner_forbidden,
                        owner = owner
                    )));
                }
            }
        }
        Ok(())
    }
}

impl ProcurementResponsibilityProcess {
    // 按指定场景只读预览，询价候选使用询价执行资格。
    //
    // `inputs` 为整单商品；`purpose` 区分普通采购与询价，`executor` 为原预览事务。返回已检查人员资格的逐行预览，不推进任何池。
    //
    // 配置、目录、账号或业务权限不足时返回对应错误。
    pub(super) async fn preview_batch(
        &self,
        inputs: &[ResolutionInput],
        purpose: ResolutionPurpose,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ProcurementResponsibilityResolutionView>> {
        if purpose == ResolutionPurpose::Procurement {
            let candidates = self.resolve_candidates(inputs, executor).await?;
            return Ok(self.authorize_candidates(candidates, executor).await?.views());
        }

        let candidates = self.resolve_inquiry_candidates(inputs, executor).await?;
        let access = ProcurementInquiryEligibility::new(self.db.clone(), self.rbac.clone());
        let mut checked = HashSet::new();
        for candidate in &candidates {
            if checked.insert(candidate.owner_user_id.as_str()) {
                access.assignment_owner(&candidate.owner_user_id, executor).await?;
            }
        }

        Ok(candidates
            .into_iter()
            .map(|candidate| ProcurementResponsibilityResolutionView {
                line_key: candidate.line_key,
                owner_user_id: candidate.owner_user_id,
                owner_name: candidate.owner_name,
                rule_id: candidate.rule_id,
                rule_type: candidate.rule_type,
            })
            .collect())
    }
}
