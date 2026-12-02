//! 一期实际经营盈亏的纯金额规则；冲减为正数事实，在公式中只加回一次。
use erp_core::{Error, Result};
use rust_decimal::Decimal;

use super::{CostStage, CostType};

/// 一组成本事实的阶段汇总。预计、确认不进入实际金额。
#[derive(Debug, Clone, Default)]
pub struct ProfitLossAmounts {
    pub procurement: Decimal,
    pub fulfillment: Decimal,
    pub reductions: Decimal,
    pub expected_procurement: Decimal,
    pub expected_fulfillment: Decimal,
    pub confirmed_procurement: Decimal,
    pub confirmed_fulfillment: Decimal,
}
impl ProfitLossAmounts {
    /// 采用已分配的不含税金额；不接受负数，防止把冲减再反向一次。
    /// 结果：无返回值。成功时把金额累加到对应阶段字段。
    /// `net` 为负或累加超出范围时返回错误。
    ///
    /// 输入约定：
    /// - `stage`：成本阶段；`Reduction` 记入冲减，其余阶段再按类型分列
    /// - `cost_type`：成本类型；`Product` 记入采购口径，其余记入履约口径
    /// - `net`：已分配不含税金额
    pub fn add(&mut self, stage: CostStage, cost_type: CostType, net: Decimal) -> Result<()> {
        if net.is_sign_negative() {
            return Err(Error::from(crate::error::messages::cost::ADD_AMOUNT_DISALLOWED));
        }
        let procurement = cost_type == CostType::Product;
        let target = match (stage, procurement) {
            (CostStage::Reduction, _) => &mut self.reductions,
            (CostStage::Actual, true) => &mut self.procurement,
            (CostStage::Actual, false) => &mut self.fulfillment,
            (CostStage::Expected, true) => &mut self.expected_procurement,
            (CostStage::Expected, false) => &mut self.expected_fulfillment,
            (CostStage::Confirmed, true) => &mut self.confirmed_procurement,
            (CostStage::Confirmed, false) => &mut self.confirmed_fulfillment,
        };
        *target = target
            .checked_add(net)
            .ok_or_else(|| Error::from(crate::error::messages::cost::AMOUNT_SCOPE_OUT_OF_RANGE))?;
        Ok(())
    }
    /// 收入减实际成本再加冲减；不完整的成本由调用方禁止输出利润。
    /// 返回 `revenue` 减去采购与履约实际成本、再加上冲减后的金额。
    /// 失败条件：运算超出范围时返回错误。本方法不检查成本是否完整。
    ///
    /// 输入约定：
    /// - `revenue`：收入金额
    pub fn profit(&self, revenue: Decimal) -> Result<Decimal> {
        revenue
            .checked_sub(self.procurement)
            .and_then(|n| n.checked_sub(self.fulfillment))
            .and_then(|n| n.checked_add(self.reductions))
            .ok_or_else(|| Error::from(crate::error::messages::cost::AMOUNT_SCOPE_OUT_OF_RANGE))
    }
}
/// 供货成本覆盖证据由销售读取适配，财务领域执行统一可信性规则。
pub struct CoverageEvidence<'a> {
    pub fulfillment_completed: bool,
    pub current_lines: std::collections::BTreeSet<&'a str>,
    pub supplied_lines: &'a std::collections::BTreeSet<String>,
}
/// 可执行的成本完整性缺口。
pub struct CoverageGap {
    pub code: &'static str,
    pub message: String,
}
impl ProfitLossAmounts {
    /// 非卡券完整性不能只凭一笔费用存在判断；多行要求逐行供货成本。
    /// 返回覆盖缺口；冲减超过采购与履约实际成本之和时再追加超额冲减缺口。
    /// 采购与履约实际成本相加超出范围时返回错误。
    ///
    /// 输入约定：
    /// - `evidence`：履约是否完成，以及当前销售行和已分配供货行
    pub fn coverage_gaps(&self, evidence: CoverageEvidence<'_>) -> Result<Vec<CoverageGap>> {
        let mut gaps = evidence.gaps();
        let actual = self
            .procurement
            .checked_add(self.fulfillment)
            .ok_or_else(|| Error::from(crate::error::messages::cost::SCOPE_OUT_OF_RANGE))?;
        let confirmed = self
            .confirmed_procurement
            .checked_add(self.confirmed_fulfillment)
            .ok_or_else(|| Error::from(crate::error::messages::cost::COVERAGE_GAPS_SCOPE_OUT_OF_RANGE))?;
        // 历史未落库实际供货成本的存量订单若存在确认成本，按确认成本作为冲减核查基线，避免误报超额冲减；
        // 缺少实际成本仍由 SUPPLY_COST_MISSING 阻断利润输出。
        let reduction_baseline = if actual.is_zero() && !confirmed.is_zero() { confirmed } else { actual };
        if self.reductions > reduction_baseline {
            gaps.push(CoverageGap {
                code: "EXCESS_REDUCTION",
                message: "成本冲减超过实际发生金额，请财务核查".into(),
            });
        }
        Ok(gaps)
    }
    /// 实际成本扣除冲减，负数留给完整性校验解释，不取绝对值。
    /// 返回采购与履约实际成本之和减去冲减，结果可以为负。
    /// 运算超出范围时返回错误。
    pub fn net_cost(&self) -> Result<Decimal> {
        self.procurement
            .checked_add(self.fulfillment)
            .and_then(|n| n.checked_sub(self.reductions))
            .ok_or_else(|| Error::from(crate::error::messages::cost::SCOPE_OUT_OF_RANGE))
    }
}
impl CoverageEvidence<'_> {
    // 检查经营盈亏的成本覆盖缺口；只有单明细可以用明确的整单覆盖，多明细不能反推各行已覆盖。
    fn gaps(&self) -> Vec<CoverageGap> {
        let mut gaps = Vec::new();
        if !self.fulfillment_completed {
            gaps.push(CoverageGap {
                code: "FULFILLMENT_OPEN",
                message: "履约尚未完成，实际成本可能继续发生".into(),
            });
        }

        let whole_single_line = self.current_lines.len() == 1 && self.supplied_lines.contains("");
        let missing = self
            .current_lines
            .iter()
            .filter(|line| !whole_single_line && !self.supplied_lines.contains(**line))
            .count();
        if self.current_lines.is_empty() || missing > 0 {
            gaps.push(CoverageGap {
                code: "SUPPLY_COST_MISSING",
                message: format!("{} 条销售明细缺少已分配的实际供货成本", missing.max(1)),
            });
        }

        if self
            .supplied_lines
            .iter()
            .any(|line| !line.is_empty() && !self.current_lines.contains(line.as_str()))
        {
            gaps.push(CoverageGap {
                code: "REMOVED_LINE_COST",
                message: "存在已移除销售明细的成本，请核对销售变更与成本冲减".into(),
            });
        }
        gaps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profit_excludes_estimates_and_adds_reductions_once() {
        let mut a = ProfitLossAmounts::default();
        for (stage, kind, value) in [
            (CostStage::Actual, CostType::Product, 60),
            (CostStage::Actual, CostType::Delivery, 10),
            (CostStage::Reduction, CostType::Product, 5),
            (CostStage::Expected, CostType::Product, 90),
            (CostStage::Confirmed, CostType::Product, 80),
        ] {
            a.add(stage, kind, Decimal::from(value)).unwrap();
        }
        assert_eq!(a.profit(Decimal::from(100)).unwrap(), Decimal::from(35));
        assert!(a.add(CostStage::Reduction, CostType::Product, Decimal::NEGATIVE_ONE).is_err());
    }
    #[test]
    fn zero_and_negative_margin_are_valid() {
        let a = ProfitLossAmounts { procurement: Decimal::from(110), ..Default::default() };
        assert_eq!(a.profit(Decimal::from(100)).unwrap(), Decimal::from(-10));
        assert_eq!(a.profit(Decimal::ZERO).unwrap(), Decimal::from(-110));
    }

    #[test]
    fn physical_delivery_actual_cost_balances_full_and_partial_return_reductions() {
        let mut a = ProfitLossAmounts::default();
        a.add(CostStage::Actual, CostType::Product, Decimal::from(100)).unwrap();
        a.add(CostStage::Reduction, CostType::Product, Decimal::from(100)).unwrap();
        let supplied = std::collections::BTreeSet::from(["line-1".to_string()]);
        let gaps = a
            .coverage_gaps(CoverageEvidence {
                fulfillment_completed: true,
                current_lines: std::collections::BTreeSet::from(["line-1"]),
                supplied_lines: &supplied,
            })
            .unwrap();
        assert!(gaps.is_empty(), "100% actual cost + 100% reduction must have no EXCESS_REDUCTION");
        assert_eq!(a.net_cost().unwrap(), Decimal::ZERO);
        assert_eq!(a.profit(Decimal::ZERO).unwrap(), Decimal::ZERO);
    }

    #[test]
    fn legacy_confirmed_cost_avoids_false_excess_reduction_while_true_excess_still_blocks() {
        let supplied = std::collections::BTreeSet::new();
        let evidence = || CoverageEvidence {
            fulfillment_completed: true,
            current_lines: std::collections::BTreeSet::from(["line-1"]),
            supplied_lines: &supplied,
        };

        // 存量未落实际成本但有确认成本 100，冲减 60 不应误报 EXCESS_REDUCTION（仍保留 SUPPLY_COST_MISSING）。
        let mut legacy = ProfitLossAmounts::default();
        legacy.add(CostStage::Confirmed, CostType::Product, Decimal::from(100)).unwrap();
        legacy.add(CostStage::Reduction, CostType::Product, Decimal::from(60)).unwrap();
        let gaps = legacy.coverage_gaps(evidence()).unwrap();
        assert!(!gaps.iter().any(|g| g.code == "EXCESS_REDUCTION"));
        assert!(gaps.iter().any(|g| g.code == "SUPPLY_COST_MISSING"));

        // 冲减超过确认成本基线时仍应报 EXCESS_REDUCTION。
        legacy.add(CostStage::Reduction, CostType::Product, Decimal::from(50)).unwrap();
        let gaps = legacy.coverage_gaps(evidence()).unwrap();
        assert!(gaps.iter().any(|g| g.code == "EXCESS_REDUCTION"));

        // 已有实际成本时严格按实际成本判定，超实际即报 EXCESS_REDUCTION。
        let mut with_actual = ProfitLossAmounts::default();
        with_actual.add(CostStage::Confirmed, CostType::Product, Decimal::from(100)).unwrap();
        with_actual.add(CostStage::Actual, CostType::Product, Decimal::from(60)).unwrap();
        with_actual.add(CostStage::Reduction, CostType::Product, Decimal::from(70)).unwrap();
        let gaps = with_actual.coverage_gaps(evidence()).unwrap();
        assert!(gaps.iter().any(|g| g.code == "EXCESS_REDUCTION"));
    }
}
