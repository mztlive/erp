//! 结算复核决定：复核结果、决定与确认校验。

use super::*;

/// 结算复核的正式决定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SettlementReviewResult {
    /// 复核确认并形成应付。
    Confirmed,
    /// 驳回给经办人继续处理。
    Rejected,
}
/// 结算复核正式决定数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementReviewDecision {
    /// 确认结算。
    Confirm {
        /// 同事务形成的应付账户。
        payable_account_id: PayableAccountId,
        /// 复核说明。
        comment: Option<String>,
    },
    /// 驳回复核。
    Reject {
        /// 驳回后的可编辑状态，只允许草稿或有差异。
        return_status: SettlementStatus,
        /// 结构化驳回原因（固定三元值对象，绕过 Service 也不能写入未知原因）。
        reason_code: SettlementReviewRejectReason,
        /// 补充说明。
        comment: Option<String>,
    },
}

impl SupplierSettlementStatement {
    /// 校验客户端提交的复核主题与刷新截止策略快照。
    /// 三项均与当前冻结值一致时返回 `Ok(())`。
    /// 任一值不一致时返回领域错误。
    pub fn ensure_review_snapshot(
        &self,
        subject_hash: &str,
        cutoff_policy_id: &str,
        cutoff_policy_version: &str,
    ) -> Result<()> {
        if subject_hash != self.subject_hash
            || cutoff_policy_id != self.refresh_cutoff_policy_id
            || cutoff_policy_version != self.refresh_cutoff_policy_version
        {
            return Err(Error::from(crate::error::messages::supplier_settlement::SETTLEMENT_MISMATCH));
        }
        Ok(())
    }
    /// 校验当前主题摘要与全部差异正式结论一致且没有待处理差异。
    /// 差异均已处理且主题摘要一致时返回 `Ok(())`。
    /// 存在待处理差异或主题摘要过期时返回领域错误。
    pub fn ensure_resolved_subject(&self, differences: &[SupplierSettlementDifference]) -> Result<()> {
        if differences.iter().any(|difference| difference.status == SettlementDifferenceStatus::Pending) {
            return Err(Error::from(
                crate::error::messages::supplier_settlement::SUBMISSION_SETTLEMENT_INVALID,
            ));
        }
        if self.subject_hash != self.review_subject_hash(differences) {
            return Err(Error::from(
                crate::error::messages::supplier_settlement::ENSURE_RESOLVED_SUBJECT_SETTLEMENT_MISMATCH,
            ));
        }
        Ok(())
    }
    /// 计算 ERP 接受差异对应的冻结成本差额。
    /// 每个结算明细的 ERP 接受含税差异合计必须精确等于供应商账单与 ERP 冻结含税差额；不含税与税额只从冻
    /// 结三元组派生，禁止按含税金额猜测。
    /// 返回汇总后的含税、不含税和税额差额。
    /// 明细重复、差异指向其他明细或金额恒等不成立时返回领域错误。
    pub fn accepted_cost_delta(
        &self,
        items: &[SupplierSettlementItem],
        differences: &[SupplierSettlementDifference],
    ) -> Result<SettlementCostDelta> {
        let statement_id = erp_core::ids::SupplierSettlementStatementId::new(self.base.id.as_str());
        let mut item_by_id = HashMap::with_capacity(items.len());
        for item in items {
            if !item.belongs_to_statement(&statement_id) {
                return Err(Error::from(
                    crate::error::messages::supplier_settlement::LINE_SETTLEMENT_ORDER_INVALID,
                ));
            }
            if item_by_id.insert(item.base.id.as_str(), item).is_some() {
                return Err(Error::from(
                    crate::error::messages::supplier_settlement::SETTLEMENT_LINE_DUPLICATE,
                ));
            }
        }

        let mut accepted_gross_by_item: HashMap<&str, Amount> = HashMap::new();
        for difference in differences
            .iter()
            .filter(|difference| difference.status == SettlementDifferenceStatus::ErpAcknowledged)
        {
            let item_id = difference.statement_item_id.as_ref();
            if !item_by_id.contains_key(item_id) {
                return Err(Error::from(
                    crate::error::messages::supplier_settlement::SELECTION_SETTLEMENT_INVALID,
                ));
            }
            accepted_gross_by_item
                .entry(item_id)
                .and_modify(|amount| *amount = amount.checked_add(difference.difference_amount))
                .or_insert(difference.difference_amount);
        }

        let mut total = SettlementCostDelta::zero();
        for (item_id, accepted_gross) in accepted_gross_by_item {
            let delta = item_by_id[item_id].supplier_minus_erp_delta()?;
            if accepted_gross != delta.gross {
                return Err(Error::from(
                    crate::error::messages::supplier_settlement::AMOUNT_SETTLEMENT_MISMATCH,
                ));
            }
            total.add_assign(delta);
        }
        total.validate()?;
        Ok(total)
    }
    /// 校验结算单具备正式确认条件并返回成本差额。
    /// 账单身份完整、差异已解决且主题一致时返回冻结成本差额。
    /// 外部账单身份不完整、差异未解决、主题过期或成本差额不一致时返回错误。
    pub fn ensure_confirmable(
        &self,
        items: &[SupplierSettlementItem],
        differences: &[SupplierSettlementDifference],
    ) -> Result<SettlementCostDelta> {
        if items.is_empty() {
            return Err(Error::from(
                crate::error::messages::supplier_settlement::SETTLEMENT_ORDER_LINE_INVALID,
            ));
        }
        if self.external_bill_no.is_none() || self.external_bill_version.is_none() {
            return Err(Error::from(crate::error::messages::supplier_settlement::SUPPLIER_INVALID));
        }
        self.ensure_resolved_subject(differences)?;
        self.accepted_cost_delta(items, differences)
    }
    /// 标记当前可编辑结算草稿仍存在正式差异。
    /// 状态推进到 `HAS_DIFFERENCE` 时返回 `Ok(())`。
    /// 当前结算单已提交复核或进入终态时返回领域错误。
    pub fn mark_has_difference(&mut self) -> Result<()> {
        if !self.is_editable() {
            return Err(Error::from(
                crate::error::messages::supplier_settlement::MARK_HAS_DIFFERENCE_SETTLEMENT_STATUS_INVALID,
            ));
        }
        self.status = SettlementStatus::HasDifference;
        Ok(())
    }
    /// 记录强类型结算复核决定。
    /// 确认形成应付并进入终态；驳回必须携带结构化原因，且只能回到草稿或有差异。经办人与复核人岗位分离由
    /// 本实体再次固化。
    /// 复核结果、原因和状态写回后返回 `Ok(())`。
    /// 非待复核、复核人为空或超长、与经办人相同、驳回目标不是草稿或有差异，或复核说明超长时返回错误。
    pub fn record_review(
        &mut self,
        decision: SettlementReviewDecision,
        reviewed_by: impl Into<String>,
        reviewed_at: Instant,
    ) -> Result<()> {
        if self.status != SettlementStatus::PendingReview {
            return Err(Error::from(
                crate::error::messages::supplier_settlement::SETTLEMENT_ORDER_RECORD_INVALID,
            ));
        }

        let reviewed_by = normalize_required_text(
            reviewed_by.into(),
            crate::error::messages::supplier_settlement::RECORD_REVIEW_NORMALIZE_REQUIRED_TEXT,
            ACTOR_MAX_LEN,
            crate::error::messages::supplier_settlement::REVIEW_NORMALIZE_REQUIRED_TEXT,
        )?;
        if reviewed_by == self.prepared_by {
            return Err(Error::from(crate::error::messages::supplier_settlement::HANDLER_DISALLOWED));
        }

        let (result, target_status, reason_code, comment, payable_account_id) = match decision {
            SettlementReviewDecision::Confirm { payable_account_id, comment } => (
                SettlementReviewResult::Confirmed,
                SettlementStatus::Confirmed,
                None,
                normalize_optional_text(comment, "复核说明", REVIEW_COMMENT_MAX_LEN)?,
                Some(payable_account_id),
            ),
            SettlementReviewDecision::Reject { return_status, reason_code, comment } => {
                if !matches!(return_status, SettlementStatus::Draft | SettlementStatus::HasDifference) {
                    return Err(Error::from(
                        crate::error::messages::supplier_settlement::DRAFT_STATUS_RESTRICTED,
                    ));
                }
                (
                    SettlementReviewResult::Rejected,
                    return_status,
                    Some(reason_code.as_str().to_string()),
                    normalize_optional_text(comment, "复核说明", REVIEW_COMMENT_MAX_LEN)?,
                    None,
                )
            },
        };

        self.status = target_status;
        self.reviewed_by = Some(reviewed_by);
        self.review_result = Some(result);
        self.review_reason_code = reason_code;
        self.review_comment = comment;
        self.reviewed_at = Some(reviewed_at);
        self.payable_account_id = payable_account_id;
        self.confirmed_at = (result == SettlementReviewResult::Confirmed).then_some(reviewed_at);
        Ok(())
    }
    // 应用复核人更新。
    // 复核人写入成功时返回 `Ok(())`。
    // 复核人为空/超长或与经办人相同时返回错误。
    pub(super) fn apply_reviewed_by(&mut self, reviewed_by: String) -> Result<()> {
        let reviewed_by = normalize_required_text(
            reviewed_by,
            crate::error::messages::supplier_settlement::RECORD_REVIEW_NORMALIZE_REQUIRED_TEXT,
            ACTOR_MAX_LEN,
            crate::error::messages::supplier_settlement::REVIEW_NORMALIZE_REQUIRED_TEXT,
        )?;
        if reviewed_by == self.prepared_by {
            return Err(Error::from(crate::error::messages::supplier_settlement::HANDLER_DISALLOWED));
        }
        self.reviewed_by = Some(reviewed_by);
        Ok(())
    }
}
