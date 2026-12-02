//! 多责任采购工作的完整性与当前归属验证。
use std::collections::HashSet;

use erp_core::common::time::Instant;

use super::{InquiryFeedbackData, InquiryReassignmentData, InquiryStatus, SalesInquiry, validate_text};
use crate::Result;

impl SalesInquiry {
    // 费用范围由当前责任归属确定。
    // 结果：覆盖客户端传入的范围，保留既有费用归属。
    // 费用过多、身份重复或既有费用超出责任范围时拒绝。
    //
    // 输入约定：`actor`、`scope` 为已授权责任人和范围，`data` 为当前反馈草稿。
    pub(super) fn prepare_feedback_fees(
        &self,
        actor: &str,
        scope: &[String],
        data: &mut InquiryFeedbackData,
    ) -> Result<()> {
        let mut ids = HashSet::new();
        if data.fees.len() > 100 {
            return Err(crate::error::messages::sales_inquiry::fee_disallowed_exceeded());
        }
        for fee in &mut data.fees {
            validate_text(&fee.fee_id, "费用身份", 128)?;
            if !ids.insert(&fee.fee_id) {
                return Err(crate::error::messages::sales_inquiry::fee_source_duplicate());
            }

            let previous = self
                .feedback_work
                .iter()
                .rev()
                .filter(|work| work.actor_id == actor)
                .flat_map(|work| &work.data.fees)
                .chain(self.feedbacks.iter().rev().flat_map(|snapshot| &snapshot.data.fees))
                .find(|previous| previous.fee_id == fee.fee_id);
            fee.line_ids = match previous {
                Some(previous) => previous.line_ids.clone(),
                None if self.shared_fee_owner_user_id.as_deref() == Some(actor) => vec![],
                None => scope.to_vec(),
            };
            if fee.line_ids.iter().any(|id| !scope.contains(id))
                || (fee.line_ids.is_empty() && self.shared_fee_owner_user_id.as_deref() != Some(actor))
            {
                return Err(crate::error::messages::sales_inquiry::fee_procurement_out_of_range());
            }
        }
        Ok(())
    }

    /// 按当前任务责任合并本轮工作，不能复用旧任务或旧需求版本。
    /// 返回覆盖当前全部需求的完整反馈候选；发布仍执行最终规则校验。
    /// 责任重复、缺行、草稿与当前任务不一致或费用越出责任范围时拒绝。
    ///
    /// 输入约定：`responsibilities` 为事务内重验的当前责任采购及稳定需求行。
    pub fn merge_feedback_work(
        &self,
        responsibilities: &[(String, Vec<String>)],
    ) -> Result<InquiryFeedbackData> {
        let mut result = InquiryFeedbackData::default();
        let mut covered = HashSet::new();
        let mut fee_ids = HashSet::new();
        for (actor, lines) in responsibilities {
            let expected: HashSet<_> = lines.iter().collect();
            if expected.len() != lines.len() || lines.iter().any(|id| !covered.insert(id.as_str())) {
                return Err(crate::error::messages::sales_inquiry::procurement_duplicate());
            }

            let work = self
                .feedback_work
                .iter()
                .rev()
                .find(|work| {
                    !work.frozen
                        && work.requirement_version == self.requirement_version
                        && &work.actor_id == actor
                        && work.line_ids.iter().collect::<HashSet<_>>() == expected
                })
                .ok_or_else(crate::error::messages::sales_inquiry::procurement_current_revision_required)?;
            if work.data.lines.iter().map(|line| &line.line_id).collect::<HashSet<_>>() != expected
                || work.data.lines.len() != lines.len()
            {
                return Err(crate::error::messages::sales_inquiry::merge_feedback_work_procurement_blocked());
            }

            for fee in &work.data.fees {
                if !fee_ids.insert(fee.fee_id.as_str()) || fee.line_ids.iter().any(|id| !lines.contains(id)) {
                    return Err(crate::error::messages::sales_inquiry::fee_procurement_duplicate());
                }
                if fee.line_ids.is_empty() && self.shared_fee_owner_user_id.as_deref() != Some(actor.as_str())
                {
                    return Err(crate::error::messages::sales_inquiry::fee_procurement_required());
                }
            }

            result.lines.extend_from_slice(&work.data.lines);
            result.fees.extend_from_slice(&work.data.fees);
        }

        if covered
            != self
                .current_requirement()?
                .data
                .lines
                .iter()
                .map(|line| line.line_id.as_str())
                .collect::<HashSet<_>>()
        {
            return Err(crate::error::messages::sales_inquiry::procurement_blocked());
        }
        Ok(result)
    }

    /// 设置整单费用责任人；自动分派优先沿用仍参与本轮的负责人。
    /// 结果：未明确指定且原负责人已不在本轮时，使用首个需求商品的责任采购。
    /// 无有效责任人或明确指定账号不在责任组内时拒绝。
    ///
    /// 输入约定：`requested` 为采购侧明确责任人；`owners` 按首个负责需求行的顺序排列。
    pub fn assign_shared_fee_owner(&mut self, requested: Option<String>, owners: &[String]) -> Result<()> {
        let unique: HashSet<_> =
            owners.iter().map(String::as_str).filter(|owner| !owner.trim().is_empty()).collect();
        let owner = match requested {
            Some(owner) if unique.contains(owner.as_str()) => owner,
            None => self
                .shared_fee_owner_user_id
                .as_ref()
                .filter(|owner| unique.contains(owner.as_str()))
                .or_else(|| owners.iter().find(|owner| unique.contains(owner.as_str())))
                .cloned()
                .ok_or_else(
                    crate::error::messages::sales_inquiry::assign_shared_fee_owner_fee_procurement_invalid,
                )?,
            _ => return Err(crate::error::messages::sales_inquiry::fee_procurement_invalid()),
        };
        self.shared_fee_owner_user_id = Some(owner);
        Ok(())
    }

    /// 改派时冻结原责任工作，防止旧资料在再次改派后复活。
    /// 结果：保留冻结工作及改派事件；不自行修改外域任务。
    /// 版本、状态、责任或原因非法时拒绝。
    ///
    /// 输入约定：`data` 为事务内核验的原责任、新责任、需求范围及原因；`actor` 为改派操作人。
    pub fn reassign_work(
        &mut self,
        expected_version: u64,
        actor: &str,
        data: InquiryReassignmentData,
        now: Instant,
    ) -> Result<()> {
        let InquiryReassignmentData { previous_owner, target_owner, line_ids, reason } = data;
        self.ensure_version(expected_version)?;
        self.ensure_state(&[InquiryStatus::AwaitingProcurement, InquiryStatus::ProcurementProcessing])?;
        validate_text(&previous_owner, "原责任采购", 128)?;
        validate_text(&target_owner, "新责任采购", 128)?;
        validate_text(&reason, "改派原因", 2000)?;
        if previous_owner == target_owner || line_ids.is_empty() {
            return Err(crate::error::messages::sales_inquiry::previous_owner_target_owner_line_ids_invalid());
        }

        for work in &mut self.feedback_work {
            if work.actor_id == previous_owner && work.line_ids.iter().any(|id| line_ids.contains(id)) {
                work.frozen = true;
            }
        }
        if self.shared_fee_owner_user_id.as_deref() == Some(previous_owner.as_str()) {
            self.shared_fee_owner_user_id = Some(target_owner);
        }
        self.event(actor, "reassigned", reason, now);
        Ok(())
    }
}
