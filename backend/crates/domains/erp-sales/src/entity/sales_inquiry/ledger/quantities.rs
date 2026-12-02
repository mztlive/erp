//! 销售草稿占用、正式消耗及安全减少。
use erp_core::common::time::Instant;
use rust_decimal::Decimal;

use super::super::{
    InquiryFeedbackSnapshot, InquiryQuantityReservation, InquiryQuantitySelection, InquiryReservationState,
    InquiryStatus, SalesInquiry, sum_decimal, validate_text,
};
use crate::Result;

impl SalesInquiry {
    /// 办理询价来源时取当前已接受的反馈，而不是刚发布但未接受的轮次；逐行数量和重询限制仍由选行步骤校验。
    /// 返回需求版本及接受事实一致的原反馈。
    /// 已关闭、未接受、被新结果替代或需求版本改变时拒绝。
    ///
    /// 输入约定：`round` 为明确引用轮次；`now` 为操作时刻。
    pub fn accepted_feedback(&self, round: u32, _now: Instant) -> Result<&InquiryFeedbackSnapshot> {
        if self.status == InquiryStatus::Closed
            || self.acceptances.last().is_none_or(|entry| {
                entry.feedback_round != round || entry.requirement_version != self.requirement_version
            })
        {
            return Err(crate::error::messages::sales_inquiry::close_inquiry_restricted());
        }
        self.feedbacks
            .iter()
            .find(|feedback| {
                feedback.round == round && feedback.requirement_version == self.requirement_version
            })
            .ok_or_else(crate::error::messages::sales_inquiry::accepted_feedback_blocked)
    }

    /// 从已接受反馈转销售草稿时，同时校验并占用需求商品和对应地址的配送数量，避免两种余额脱节。
    /// 结果：追加未消耗占用；完全相同重放无新增。
    /// 重询范围、价格条件、不供货、行或地址余额不足时拒绝。
    ///
    /// 输入约定：`reservation_id` 和 `sales_order_id` 为调用方生成的稳定单据身份；`selections` 为本次来源数量。
    pub fn reserve_quantities(
        &mut self,
        reservation_id: &str,
        sales_order_id: &str,
        round: u32,
        selections: Vec<InquiryQuantitySelection>,
        now: Instant,
    ) -> Result<()> {
        validate_text(reservation_id, "来源占用身份", 128)?;
        validate_text(sales_order_id, "销售单身份", 128)?;

        if let Some(existing) =
            self.quantity_ledger.iter().find(|entry| entry.reservation_id == reservation_id)
        {
            if existing.sales_order_id == sales_order_id
                && existing.feedback_round == round
                && existing.selections == selections
                && existing.state != InquiryReservationState::Released
            {
                return Ok(());
            }
            return Err(crate::error::messages::sales_inquiry::source_reservation_conflict());
        }

        self.validate_quantity_selection(round, &selections, None, now)?;
        self.quantity_ledger.push(InquiryQuantityReservation {
            reservation_id: reservation_id.into(),
            sales_order_id: sales_order_id.into(),
            requirement_version: self.requirement_version,
            feedback_round: round,
            selections,
            state: InquiryReservationState::Reserved,
        });
        Ok(())
    }

    /// 原草稿调整询价来源数量时按整组新数量重算占用；只减量时无需重新取得仍有效的报价。
    /// 结果：替换占用；空选择释放全部未消耗占用。
    /// 失败条件：已正式消耗不能直接修改；增加或变更地址时重新校验当前结果。
    ///
    /// 输入约定：`reservation_id` 为原占用；`selections` 为新的完整来源数量。
    pub fn reconcile_quantities(
        &mut self,
        reservation_id: &str,
        selections: Vec<InquiryQuantitySelection>,
        now: Instant,
    ) -> Result<()> {
        let index = self
            .quantity_ledger
            .iter()
            .position(|entry| entry.reservation_id == reservation_id)
            .ok_or_else(crate::error::messages::sales_inquiry::inquiry_source_not_found)?;
        let old = &self.quantity_ledger[index];
        if old.state != InquiryReservationState::Reserved {
            return Err(crate::error::messages::sales_inquiry::draft_source_blocked());
        }

        self.validate_reserved_precision(old.requirement_version, &selections)?;
        if !is_reduction(&old.selections, &selections)? {
            self.validate_quantity_selection(old.feedback_round, &selections, Some(reservation_id), now)?;
        }

        self.quantity_ledger[index].selections = selections;
        if self.quantity_ledger[index].selections.is_empty() {
            self.quantity_ledger[index].state = InquiryReservationState::Released;
        }
        Ok(())
    }

    /// 来源销售单首次生效时将草稿占用转成正式消耗，不在同一份数量上再次扣减余额。
    /// 结果：Reserved 变为 Handled；重复调用保持不变。
    /// 失败条件：未找到或已经释放时拒绝；询价关闭或重询不影响既有销售生效。
    ///
    /// 输入约定：`reservation_id` 为销售单创建时的来源占用。
    pub fn consume_quantities(&mut self, reservation_id: &str) -> Result<()> {
        let entry = self
            .quantity_ledger
            .iter_mut()
            .find(|entry| entry.reservation_id == reservation_id)
            .ok_or_else(crate::error::messages::sales_inquiry::inquiry_source_not_found)?;
        if entry.state == InquiryReservationState::Released {
            return Err(crate::error::messages::sales_inquiry::source_disallowed());
        }
        entry.state = InquiryReservationState::Handled;
        Ok(())
    }

    /// 草稿不再使用询价来源时释放尚未生效的数量占用，不释放已经正式消耗的数量。
    /// 结果：已释放重放无新增；未消耗来源恢复可用余额。
    /// 失败条件：已正式消耗不能凭状态直接释放，必须执行正式销售变更规则。
    ///
    /// 输入约定：`reservation_id` 为原来源占用。
    pub fn release_quantities(&mut self, reservation_id: &str) -> Result<()> {
        let entry = self
            .quantity_ledger
            .iter_mut()
            .find(|entry| entry.reservation_id == reservation_id)
            .ok_or_else(crate::error::messages::sales_inquiry::inquiry_source_not_found)?;
        if entry.state == InquiryReservationState::Handled {
            return Err(crate::error::messages::sales_inquiry::write_off_required());
        }
        entry.state = InquiryReservationState::Released;
        Ok(())
    }

    pub(in super::super) fn used_quantity(
        &self,
        line_id: &str,
        allocation_id: Option<&str>,
        exclude: Option<&str>,
    ) -> Result<Decimal> {
        sum_decimal(
            self.quantity_ledger
                .iter()
                .filter(|entry| {
                    entry.state != InquiryReservationState::Released
                        && Some(entry.reservation_id.as_str()) != exclude
                })
                .flat_map(|entry| &entry.selections)
                .filter(|row| {
                    row.line_id == line_id
                        && allocation_id.is_none_or(|id| row.allocation_id.as_deref() == Some(id))
                })
                .map(|row| row.quantity.to_decimal()),
        )
    }

    fn validate_quantity_selection(
        &self,
        round: u32,
        selections: &[InquiryQuantitySelection],
        exclude: Option<&str>,
        now: Instant,
    ) -> Result<()> {
        if selections.is_empty() || selections.len() > 20_000 {
            return Err(crate::error::messages::sales_inquiry::source_quantity_required());
        }
        let feedback = self.accepted_feedback(round, now)?;
        for selection in selections {
            if selection.quantity.to_decimal() <= Decimal::ZERO {
                return Err(crate::error::messages::sales_inquiry::quantity_must_be_positive());
            }
            self.ensure_line_not_reinquiring(&selection.line_id)?;
            let line = feedback
                .data
                .lines
                .iter()
                .find(|row| row.line_id == selection.line_id)
                .ok_or_else(crate::error::messages::sales_inquiry::validate_quantity_selection_invalid)?;

            let total = selected_quantity(selections, &selection.line_id, None)?;
            if total
                .checked_add(self.used_quantity(&selection.line_id, None, exclude)?)
                .is_none_or(|sum| sum > line.available_quantity.to_decimal())
            {
                return Err(crate::error::messages::sales_inquiry::product_quantity_blocked());
            }

            if selection.price_id.is_none() && line.prices.len() != 1 {
                return Err(crate::error::messages::sales_inquiry::selection_price_id_line_invalid());
            }
            self.validate_selection_precision(selection)?;
            line.prices
                .iter()
                .find(|price| selection.price_id.as_ref().is_none_or(|id| &price.price_id == id))
                .ok_or_else(crate::error::messages::sales_inquiry::quantity_scope_blocked)?;
            self.validate_allocation_selection(selections, selection, exclude)?;
        }
        Ok(())
    }

    fn validate_reserved_precision(
        &self,
        requirement_version: u32,
        selections: &[InquiryQuantitySelection],
    ) -> Result<()> {
        let requirement = self
            .requirements
            .iter()
            .find(|snapshot| snapshot.version == requirement_version)
            .ok_or_else(crate::error::messages::sales_inquiry::source_missing)?;
        for selection in selections {
            let line = requirement
                .data
                .lines
                .iter()
                .find(|line| line.line_id == selection.line_id)
                .ok_or_else(crate::error::messages::sales_inquiry::source_revision_invalid)?;
            line.validate_supply_quantity(selection.quantity)?;
        }
        Ok(())
    }

    fn validate_selection_precision(&self, selection: &InquiryQuantitySelection) -> Result<()> {
        let demand = self
            .current_requirement()?
            .data
            .lines
            .iter()
            .find(|row| row.line_id == selection.line_id)
            .ok_or_else(crate::error::messages::sales_inquiry::validate_selection_precision_invalid)?;
        if selection.quantity.to_decimal().normalize().scale() > demand.quantity_scale {
            return Err(crate::error::messages::sales_inquiry::quantity_product_invalid());
        }
        Ok(())
    }

    fn validate_allocation_selection(
        &self,
        selections: &[InquiryQuantitySelection],
        selection: &InquiryQuantitySelection,
        exclude: Option<&str>,
    ) -> Result<()> {
        let demand = self
            .current_requirement()?
            .data
            .lines
            .iter()
            .find(|row| row.line_id == selection.line_id)
            .ok_or_else(crate::error::messages::sales_inquiry::validate_selection_precision_invalid)?;
        let Some(id) = &selection.allocation_id else {
            return if demand.allocations.is_empty() {
                Ok(())
            } else {
                Err(crate::error::messages::sales_inquiry::demand_allocations_invalid())
            };
        };
        let offered = demand
            .allocations
            .iter()
            .find(|row| &row.allocation_id == id)
            .ok_or_else(crate::error::messages::sales_inquiry::validate_allocation_selection_delivery_address_inquiry_invalid)?
            .quantity
            .to_decimal();

        let selected = selected_quantity(selections, &selection.line_id, Some(id))?;
        if selected
            .checked_add(self.used_quantity(&selection.line_id, Some(id), exclude)?)
            .is_none_or(|sum| sum > offered)
        {
            return Err(crate::error::messages::sales_inquiry::delivery_address_quantity_blocked());
        }
        Ok(())
    }

    // 选择反馈商品前检查该行是否仍处于上次接受之后的重询范围；新反馈发布并不等同销售已接受。
    // 结果：已确认或所有未接受重询均不影响该行时通过。
    // 没有可证明的接受范围、整单重询或该行受影响时拒绝。
    //
    // 输入约定：`line_id` 为稳定需求行，调用前须验证接受轮次与需求版本。
    pub(crate) fn ensure_line_not_reinquiring(&self, line_id: &str) -> Result<()> {
        if self.status == InquiryStatus::Confirmed {
            return Ok(());
        }

        let round = self.acceptances.last().map(|entry| entry.feedback_round);
        let (has_active, affected) = self
            .reinquiries
            .iter()
            .filter(|entry| round.is_some_and(|round| entry.previous_feedback_round >= round))
            .fold((false, false), |(_, affected), entry| {
                (
                    true,
                    affected
                        || (entry.data.line_ids.is_empty() && entry.data.fee_ids.is_empty())
                        || entry.data.line_ids.iter().any(|id| id == line_id),
                )
            });
        if !has_active || affected {
            return Err(crate::error::messages::sales_inquiry::scope_inquiry_blocked());
        }
        Ok(())
    }
}

fn selected_quantity(
    selections: &[InquiryQuantitySelection],
    line_id: &str,
    allocation_id: Option<&str>,
) -> Result<Decimal> {
    sum_decimal(
        selections
            .iter()
            .filter(|row| {
                row.line_id == line_id
                    && allocation_id.is_none_or(|id| row.allocation_id.as_deref() == Some(id))
            })
            .map(|row| row.quantity.to_decimal()),
    )
}

fn is_reduction(old: &[InquiryQuantitySelection], new: &[InquiryQuantitySelection]) -> Result<bool> {
    for row in new {
        if row.quantity.to_decimal() <= Decimal::ZERO {
            return Err(crate::error::messages::sales_inquiry::source_quantity_must_be_positive());
        }
        let matches = |candidate: &&InquiryQuantitySelection| {
            candidate.line_id == row.line_id
                && candidate.allocation_id == row.allocation_id
                && candidate.price_id == row.price_id
        };
        let previous = sum_decimal(old.iter().filter(matches).map(|entry| entry.quantity.to_decimal()))?;
        let current = sum_decimal(new.iter().filter(matches).map(|entry| entry.quantity.to_decimal()))?;
        if current > previous {
            return Ok(false);
        }
    }
    Ok(true)
}
