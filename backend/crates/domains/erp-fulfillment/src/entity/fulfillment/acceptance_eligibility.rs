//! `acceptance_eligibility`：客户验收资格与销售履约进度领域投影（数据模型
//! §6.7 / §4.3.1）。
//!
//! 三类履约事实（发货、电子交付、服务履约）的净验收数量（APPLY − REVERSE）、
//! 剩余可验收数量与销售履约进度派生集中在 `AcceptanceFactEligibility` /
//! `AcceptanceLineEligibility` / `AcceptanceProgress` 三个投影 VO；Service 只负责
//! 跨聚合加载、按销售行组织输入与最终视图映射。数量汇总一律受检：精度或溢出
//! 错误向上传递，禁止静默回退为零（FUL-E07）。

use std::collections::HashMap;

use erp_core::money::Quantity;
use erp_core::{Error, Result};
use rust_decimal::Decimal;

use super::acceptance_fulfillment_allocation::AcceptanceFulfillmentAllocation;
use crate::entity::facts::AcceptanceFulfillmentProgress as FulfillmentProgress;

/// 单条履约事实的验收资格投影。
///
/// 由 Service 按事实行主键传入净成功履约数量与该事实的全部验收分配
/// （APPLY/REVERSE），本投影计算净验收数量与剩余可验收数量（守恒）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptanceFactEligibility {
    /// 履约事实行主键（发货行/电子交付/服务履约，跨域多态引用）。
    pub fulfillment_line_id: String,
    /// 净验收分配数量（APPLY − REVERSE）。
    pub net_accepted_quantity: Quantity,
    /// 剩余可验收数量（净成功履约数量 − 净验收数量）。
    pub eligible_quantity: Quantity,
}

impl AcceptanceFactEligibility {
    /// 计算一条发货、电子交付或服务履约事实的验收资格，从同类分配中按事实行 ID 取 `Apply - Reverse` 净量。
    /// 按净成功履约量扣除净已验收量得剩余额度；负净量、超过成功履约量或不符合数量精度时返回领域错误。
    pub fn from_fact(
        fulfillment_line_id: &str,
        net_successful_quantity: Quantity,
        allocations: &[AcceptanceFulfillmentAllocation],
    ) -> Result<Self> {
        let net_accepted_quantity =
            AcceptanceFulfillmentAllocation::net_quantity_for_fact(allocations, fulfillment_line_id)?;
        Self::from_net_quantity(fulfillment_line_id, net_successful_quantity, net_accepted_quantity)
    }

    /// 计算一条履约事实在扣除异常释放量（补发替换或退货锁定）后的验收资格。
    pub fn from_fact_with_exception(
        fulfillment_line_id: &str,
        net_successful_quantity: Quantity,
        exception_released_quantity: Quantity,
        allocations: &[AcceptanceFulfillmentAllocation],
    ) -> Result<Self> {
        let net_accepted_quantity =
            AcceptanceFulfillmentAllocation::net_quantity_for_fact(allocations, fulfillment_line_id)?;
        Self::from_net_quantity_with_exception(
            fulfillment_line_id,
            net_successful_quantity,
            net_accepted_quantity,
            exception_released_quantity,
        )
    }

    // 逐事实汇总后，以净成功履约量扣除净验收量构造资格投影；保留余量校验及其领域错误。
    fn from_net_quantity(
        fulfillment_line_id: &str,
        net_successful_quantity: Quantity,
        net_accepted_quantity: Quantity,
    ) -> Result<Self> {
        let eligible_quantity = AcceptanceFulfillmentAllocation::eligible_quantity(
            net_successful_quantity,
            net_accepted_quantity,
        )?;
        Ok(Self {
            fulfillment_line_id: fulfillment_line_id.to_string(),
            net_accepted_quantity,
            eligible_quantity,
        })
    }

    // 在满足 `net_accepted <= net_successful` 前提下，进一步扣除本批次已被异常/退货单释放的数量（下限为 0，兼容签收后退货）。
    fn from_net_quantity_with_exception(
        fulfillment_line_id: &str,
        net_successful_quantity: Quantity,
        net_accepted_quantity: Quantity,
        exception_released_quantity: Quantity,
    ) -> Result<Self> {
        let base_eligible = AcceptanceFulfillmentAllocation::eligible_quantity(
            net_successful_quantity,
            net_accepted_quantity,
        )?;
        let remaining =
            (base_eligible.to_decimal() - exception_released_quantity.to_decimal()).max(Decimal::ZERO);
        let eligible_quantity = Quantity::try_from(remaining)?;
        Ok(Self {
            fulfillment_line_id: fulfillment_line_id.to_string(),
            net_accepted_quantity,
            eligible_quantity,
        })
    }
}

/// 按事实主键保存分配引用；各组保持原顺序，仅在消费事实时执行数量校验。
pub(crate) struct AcceptanceAllocationIndex<'a> {
    allocations: HashMap<&'a str, Vec<&'a AcceptanceFulfillmentAllocation>>,
}

impl<'a> AcceptanceAllocationIndex<'a> {
    // 多条事实计算前按事实 ID 索引已加载的同类分配，保持组内原顺序；不提前汇总或校验未消费的组。
    pub(crate) fn new(allocations: &'a [AcceptanceFulfillmentAllocation]) -> Self {
        let mut grouped: HashMap<&str, Vec<&AcceptanceFulfillmentAllocation>> = HashMap::new();
        for allocation in allocations {
            grouped.entry(allocation.fulfillment_line_id.as_str()).or_default().push(allocation);
        }
        Self { allocations: grouped }
    }

    // 处理当前履约事实时只汇总对应组并保留组内顺序；负净量、超额或数量精度非法时传播原错误。
    #[cfg(test)]
    pub(crate) fn fact(
        &self,
        fulfillment_line_id: &str,
        net_successful_quantity: Quantity,
    ) -> Result<AcceptanceFactEligibility> {
        let allocations = self.allocations.get(fulfillment_line_id).into_iter().flatten().copied();
        let net = AcceptanceFulfillmentAllocation::net_quantity(allocations)?;
        AcceptanceFactEligibility::from_net_quantity(fulfillment_line_id, net_successful_quantity, net)
    }

    // 扣除本批次已释放异常数量后的事实资格投影。
    pub(crate) fn fact_with_exception(
        &self,
        fulfillment_line_id: &str,
        net_successful_quantity: Quantity,
        exception_released_quantity: Quantity,
    ) -> Result<AcceptanceFactEligibility> {
        let allocations = self.allocations.get(fulfillment_line_id).into_iter().flatten().copied();
        let net = AcceptanceFulfillmentAllocation::net_quantity(allocations)?;
        AcceptanceFactEligibility::from_net_quantity_with_exception(
            fulfillment_line_id,
            net_successful_quantity,
            net,
            exception_released_quantity,
        )
    }
}

/// 销售行验收资格投影（一个销售稳定明细的全部履约事实汇总）。
///
/// 行级净验收与剩余可验收数量由逐事实投影受检汇总；任一事实的净验收超过
/// 成功履约数量或汇总溢出都会向上传递错误，禁止静默降为零（FUL-E07）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptanceLineEligibility {
    /// 销售稳定明细。
    pub sales_order_line_id: String,
    /// 应履约数量。
    pub required_quantity: Quantity,
    /// 逐事实资格投影（保持输入顺序）。
    pub facts: Vec<AcceptanceFactEligibility>,
    /// 净已验收数量（逐事实净验收的受检汇总）。
    pub net_accepted_quantity: Quantity,
    /// 剩余可验收数量（逐事实剩余的受检汇总）。
    pub remaining_eligible_quantity: Quantity,
}

impl AcceptanceLineEligibility {
    /// 装配销售稳定明细的验收资格时，保留逐事实投影顺序，并受检汇总净已验收量及剩余额度。
    /// 算术溢出或超出统一数量精度时返回错误，不把异常汇总降为零。
    pub fn from_facts(
        sales_order_line_id: String,
        required_quantity: Quantity,
        facts: Vec<AcceptanceFactEligibility>,
    ) -> Result<Self> {
        let mut net_accepted = Decimal::ZERO;
        let mut remaining_eligible = Decimal::ZERO;
        for fact in &facts {
            net_accepted =
                net_accepted.checked_add(fact.net_accepted_quantity.to_decimal()).ok_or_else(|| {
                    Error::from(crate::error::messages::fulfillment::ACCEPTANCE_QUANTITY_OVERFLOW)
                })?;
            remaining_eligible =
                remaining_eligible.checked_add(fact.eligible_quantity.to_decimal()).ok_or_else(|| {
                    Error::from(crate::error::messages::fulfillment::FROM_FACTS_ACCEPTANCE_QUANTITY_OVERFLOW)
                })?;
        }

        let net_accepted_quantity = Quantity::try_from(net_accepted).map_err(|error| {
            tracing::warn!(%error, "净验收数量超出统一精度");
            Error::from(crate::error::messages::fulfillment::ACCEPTANCE_QUANTITY_OUT_OF_RANGE)
        })?;
        let remaining_eligible_quantity = Quantity::try_from(remaining_eligible).map_err(|error| {
            tracing::warn!(%error, "剩余可验收数量超出统一精度");
            Error::from(crate::error::messages::fulfillment::ACCEPTANCE_QUANTITY_SCOPE_OUT_OF_RANGE_PRECISION)
        })?;
        Ok(Self {
            sales_order_line_id,
            required_quantity,
            facts,
            net_accepted_quantity,
            remaining_eligible_quantity,
        })
    }

    /// 判断销售行是否已全部验收。
    /// 净已验收数量不小于应履约数量时返回 `true`（应履约数量为零的行视为已满足，与历史进度规则一致）。
    pub fn is_fully_fulfilled(&self) -> bool {
        self.net_accepted_quantity.to_decimal() >= self.required_quantity.to_decimal()
    }

    /// 判断销售行是否存在任一验收。
    /// 净已验收数量不为零时返回 `true`。
    pub fn has_acceptance(&self) -> bool {
        self.net_accepted_quantity.to_decimal() != Decimal::ZERO
    }

    /// 判断销售行是否仍存在剩余可验收数量。
    /// 每条事实的剩余可验收数量由投影保证非负，因此行级汇总不为零当且仅当存在某条事实剩余可验收数量不为零。
    /// 行级剩余可验收数量不为零时返回 `true`。
    pub fn has_remaining_eligible(&self) -> bool {
        self.remaining_eligible_quantity.to_decimal() != Decimal::ZERO
    }

    /// 计算销售行按当前有效应履约数量扣除净已验收数量后仍需验收的上限（不小于 0）。
    pub fn remaining_need_quantity(&self) -> Quantity {
        let need = (self.required_quantity.to_decimal() - self.net_accepted_quantity.to_decimal())
            .max(Decimal::ZERO);
        Quantity::try_from(need).unwrap_or(self.required_quantity)
    }

    /// 将单条履约事实的可验收数量收敛到销售行当前仍需验收的上限内，防止改单减量或归零后仍提示超额待验。
    pub fn capped_fact_eligible(&self, fact: &AcceptanceFactEligibility) -> Quantity {
        let capped = fact.eligible_quantity.to_decimal().min(self.remaining_need_quantity().to_decimal());
        Quantity::try_from(capped).unwrap_or(fact.eligible_quantity)
    }
}

/// 销售单验收进度派生投影（数据模型 §4.3.1：客户验收通过即履约完成）。
///
/// 全部销售行净验收达到应履约数量 → 已完成；任一销售行存在验收但未全部
/// 完成 → 部分履约；否则 → 未开始。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceptanceProgress {
    /// 派生出的销售履约进度。
    pub progress: FulfillmentProgress,
    /// 是否仍存在剩余可验收数量。
    pub has_remaining_eligible: bool,
}

impl AcceptanceProgress {
    /// 刷新销售履约进度时按全部销售行的净验收量判断是否完成、有部分履约或尚未开始，并派生是否仍可验收。
    /// 没有销售行时返回 `None`，调用方不得写回进度。
    pub fn derive(lines: &[AcceptanceLineEligibility]) -> Option<Self> {
        if lines.is_empty() {
            return None;
        }

        let mut all_fulfilled = true;
        let mut any_accepted = false;
        let mut has_remaining_eligible = false;
        for line in lines {
            all_fulfilled &= line.is_fully_fulfilled();
            any_accepted |= line.has_acceptance();
            has_remaining_eligible |= !line.is_fully_fulfilled() && line.has_remaining_eligible();
        }

        let progress = if all_fulfilled {
            FulfillmentProgress::Completed
        } else if any_accepted {
            FulfillmentProgress::PartiallyFulfilled
        } else {
            FulfillmentProgress::NotStarted
        };
        Some(Self { progress, has_remaining_eligible })
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;
    use std::time::Instant as Stopwatch;

    use erp_core::ids::AcceptanceFulfillmentAllocationId;
    use rust_decimal::Decimal;

    use super::*;
    use crate::entity::fulfillment::{
        AcceptanceFulfillmentAllocation, AcceptanceFulfillmentAllocationData, AllocationAction,
        FulfillmentFactType,
    };

    // 构造给定数量的原始 `Apply` 分配，供净验收量和反向分配测试复用。
    fn apply_allocation(line_id: &str, quantity: &str) -> AcceptanceFulfillmentAllocation {
        AcceptanceFulfillmentAllocation::new(
            AcceptanceFulfillmentAllocationId::new(format!("allocation-{line_id}-{quantity}")),
            AcceptanceFulfillmentAllocationData {
                customer_acceptance_line_id: erp_core::ids::CustomerAcceptanceLineId::new(
                    "acceptance-line-1",
                ),
                fulfillment_fact_type: FulfillmentFactType::Delivery,
                fulfillment_line_id: line_id.to_string(),
                allocation_action: AllocationAction::Apply,
                allocated_quantity: Quantity::from_str(quantity).unwrap(),
                reverses_allocation_id: None,
            },
        )
        .unwrap()
    }

    // 构造冲销 `applied` 的 REVERSE 分配。
    fn reverse_allocation(
        line_id: &str,
        quantity: &str,
        applied: &AcceptanceFulfillmentAllocation,
    ) -> AcceptanceFulfillmentAllocation {
        AcceptanceFulfillmentAllocation::new(
            AcceptanceFulfillmentAllocationId::new(format!("allocation-{line_id}-reverse")),
            AcceptanceFulfillmentAllocationData {
                customer_acceptance_line_id: erp_core::ids::CustomerAcceptanceLineId::new(
                    "acceptance-line-1",
                ),
                fulfillment_fact_type: FulfillmentFactType::Delivery,
                fulfillment_line_id: line_id.to_string(),
                allocation_action: AllocationAction::Reverse,
                allocated_quantity: Quantity::from_str(quantity).unwrap(),
                reverses_allocation_id: Some(applied.base.id.clone().into()),
            },
        )
        .unwrap()
    }

    // 验证单条事实投影按 APPLY − REVERSE 计算净验收与剩余可验收数量。
    #[test]
    fn fact_projection_conserves_apply_reverse_net() {
        let applied = apply_allocation("dl-1", "4");
        let reversed = reverse_allocation("dl-1", "1.5", &applied);
        let allocations = vec![applied, reversed];
        let projection =
            AcceptanceFactEligibility::from_fact("dl-1", Quantity::from_str("5").unwrap(), &allocations)
                .unwrap();
        assert_eq!(projection.fulfillment_line_id, "dl-1");
        assert_eq!(projection.net_accepted_quantity, Quantity::from_str("2.5").unwrap());
        assert_eq!(projection.eligible_quantity, Quantity::from_str("2.5").unwrap());
    }

    // 验证大批履约事实仍只消费各自的分配，并保持数量守恒。
    #[test]
    fn large_fact_projection_sample() {
        let allocations =
            (0..1000).map(|index| apply_allocation(&format!("fact-{index}"), "1")).collect::<Vec<_>>();
        let successful = Quantity::from_str("2").unwrap();
        let one = Quantity::from_str("1").unwrap();

        let started = Stopwatch::now();
        for _ in 0..10 {
            for index in 0..1000 {
                let result =
                    AcceptanceFactEligibility::from_fact(&format!("fact-{index}"), successful, &allocations)
                        .unwrap();
                assert_eq!(result.net_accepted_quantity, one);
                assert_eq!(result.eligible_quantity, one);
            }
        }
        eprintln!("fulfillment_1000_facts_10_runs={:?}", started.elapsed());
    }

    // 验证引用索引与公开逐事实入口一致，保持 APPLY/REVERSE 守恒及空组语义。
    #[test]
    fn indexed_fact_matches_slice_projection_for_interleaved_allocations() {
        let first = apply_allocation("dl-1", "4");
        let reversed = reverse_allocation("dl-1", "1.5", &first);
        let allocations = [first, apply_allocation("dl-2", "2"), reversed, apply_allocation("dl-1", "0.5")];
        let index = AcceptanceAllocationIndex::new(&allocations);

        for id in ["dl-1", "dl-2", "missing"] {
            let successful = Quantity::from_str("5").unwrap();
            assert_eq!(
                index.fact(id, successful).unwrap(),
                AcceptanceFactEligibility::from_fact(id, successful, &allocations).unwrap()
            );
        }

        for id in ["dl-1", "dl-2"] {
            let successful = Quantity::from_str("1").unwrap();
            assert_eq!(
                index.fact(id, successful).unwrap_err().to_string(),
                AcceptanceFactEligibility::from_fact(id, successful, &allocations).unwrap_err().to_string()
            );
        }
    }

    // 验证净验收为负、净验收超过成功履约数量时投影明确失败，不得回退为零。
    #[test]
    fn fact_projection_fails_on_negative_net_or_over_acceptance() {
        let applied = apply_allocation("dl-1", "4");
        let reversed = reverse_allocation("dl-1", "4.5", &applied);
        assert!(
            AcceptanceFactEligibility::from_fact(
                "dl-1",
                Quantity::from_str("5").unwrap(),
                &[applied.clone(), reversed],
            )
            .is_err()
        );

        let over = apply_allocation("dl-1", "6");
        assert!(
            AcceptanceFactEligibility::from_fact("dl-1", Quantity::from_str("5").unwrap(), &[applied, over],)
                .is_err()
        );
    }

    // 验证行级投影按输入顺序汇总多条事实并保持事实顺序。
    #[test]
    fn line_projection_sums_facts_in_input_order() {
        let fact_a = AcceptanceFactEligibility {
            fulfillment_line_id: "dl-1".to_string(),
            net_accepted_quantity: Quantity::from_str("2.5").unwrap(),
            eligible_quantity: Quantity::from_str("2.5").unwrap(),
        };
        let fact_b = AcceptanceFactEligibility {
            fulfillment_line_id: "ed-1".to_string(),
            net_accepted_quantity: Quantity::from_str("1").unwrap(),
            eligible_quantity: Quantity::from_str("3").unwrap(),
        };
        let line = AcceptanceLineEligibility::from_facts(
            "sol-1".to_string(),
            Quantity::from_str("10").unwrap(),
            vec![fact_a.clone(), fact_b.clone()],
        )
        .unwrap();
        assert_eq!(line.net_accepted_quantity, Quantity::from_str("3.5").unwrap());
        assert_eq!(line.remaining_eligible_quantity, Quantity::from_str("5.5").unwrap());
        assert_eq!(line.facts, vec![fact_a, fact_b]);
    }

    // 验证空事实集合并入零应履约数量时行级汇总为零。
    #[test]
    fn line_projection_empty_facts_zeroes() {
        let line = AcceptanceLineEligibility::from_facts(
            "sol-1".to_string(),
            Quantity::from_str("0").unwrap(),
            Vec::new(),
        )
        .unwrap();
        assert_eq!(line.net_accepted_quantity, Quantity::from_str("0").unwrap());
        assert_eq!(line.remaining_eligible_quantity, Quantity::from_str("0").unwrap());
        assert!(line.is_fully_fulfilled());
        assert!(!line.has_acceptance());
        assert!(!line.has_remaining_eligible());
    }

    // 验证汇总算术溢出时行级投影明确失败，不得回退为零。
    #[test]
    fn line_projection_overflow_fails() {
        let max = Quantity::from_str(&Decimal::MAX.to_string()).unwrap();
        let fact_a = AcceptanceFactEligibility {
            fulfillment_line_id: "dl-1".to_string(),
            net_accepted_quantity: max,
            eligible_quantity: Quantity::from_str("0").unwrap(),
        };
        let fact_b = AcceptanceFactEligibility {
            fulfillment_line_id: "dl-2".to_string(),
            net_accepted_quantity: max,
            eligible_quantity: Quantity::from_str("0").unwrap(),
        };
        let error = AcceptanceLineEligibility::from_facts(
            "sol-1".to_string(),
            Quantity::from_str("0").unwrap(),
            vec![fact_a, fact_b],
        )
        .unwrap_err();
        assert!(error.to_string().contains("溢出"));
    }

    // 验证行级谓词覆盖未验收、部分验收与全部验收。
    #[test]
    fn line_predicates_cover_not_started_partial_full() {
        let no_acceptance =
            line_with_net(Quantity::from_str("0").unwrap(), Quantity::from_str("10").unwrap());
        assert!(!no_acceptance.has_acceptance());
        assert!(!no_acceptance.is_fully_fulfilled());

        let partial = line_with_net(Quantity::from_str("5").unwrap(), Quantity::from_str("10").unwrap());
        assert!(partial.has_acceptance());
        assert!(!partial.is_fully_fulfilled());

        let full = line_with_net(Quantity::from_str("10").unwrap(), Quantity::from_str("10").unwrap());
        assert!(full.has_acceptance());
        assert!(full.is_fully_fulfilled());

        let over = line_with_net(Quantity::from_str("12").unwrap(), Quantity::from_str("10").unwrap());
        assert!(over.is_fully_fulfilled());
    }

    // 验证行级剩余可验收标记只在仍有剩余时成立。
    #[test]
    fn line_remaining_eligible_flag() {
        let remaining = line_with_net(Quantity::from_str("2").unwrap(), Quantity::from_str("10").unwrap());
        assert!(remaining.has_remaining_eligible());

        let exhausted = line_with_net(Quantity::from_str("10").unwrap(), Quantity::from_str("10").unwrap());
        assert!(!exhausted.has_remaining_eligible());
    }

    // 验证进度派生覆盖未开始、部分履约、已完成及剩余可验收标记。
    #[test]
    fn progress_derive_covers_full_matrix() {
        let not_started = line_with_net(Quantity::from_str("0").unwrap(), Quantity::from_str("10").unwrap());
        let partial = line_with_net(Quantity::from_str("5").unwrap(), Quantity::from_str("10").unwrap());
        let full = line_with_net(Quantity::from_str("10").unwrap(), Quantity::from_str("10").unwrap());

        let derived = AcceptanceProgress::derive(std::slice::from_ref(&not_started)).unwrap();
        assert_eq!(derived.progress, FulfillmentProgress::NotStarted);
        assert!(derived.has_remaining_eligible);

        let derived = AcceptanceProgress::derive(std::slice::from_ref(&partial)).unwrap();
        assert_eq!(derived.progress, FulfillmentProgress::PartiallyFulfilled);
        assert!(derived.has_remaining_eligible);

        let derived = AcceptanceProgress::derive(std::slice::from_ref(&full)).unwrap();
        assert_eq!(derived.progress, FulfillmentProgress::Completed);
        assert!(!derived.has_remaining_eligible);

        // 一条未完成 + 一条完成 → 部分履约。
        let derived = AcceptanceProgress::derive(&[full, partial]).unwrap();
        assert_eq!(derived.progress, FulfillmentProgress::PartiallyFulfilled);

        // 全部行验收通过 → 已完成；剩余可验收标记跨行汇总。
        let derived = AcceptanceProgress::derive(&[
            line_with_net(Quantity::from_str("10").unwrap(), Quantity::from_str("10").unwrap()),
            line_with_net(Quantity::from_str("2").unwrap(), Quantity::from_str("2").unwrap()),
        ])
        .unwrap();
        assert_eq!(derived.progress, FulfillmentProgress::Completed);
        assert!(!derived.has_remaining_eligible);
    }

    // 验证没有任何销售行时进度无法派生（调用方不得写回）。
    #[test]
    fn progress_derive_returns_none_for_empty_lines() {
        assert!(AcceptanceProgress::derive(&[]).is_none());
    }

    // 验证销售改单减量或归零后，单事实待验被行仍需验收量收敛，且已满足行的剩余待验标记清零。
    #[test]
    fn reduced_required_quantity_caps_fact_eligible_and_clears_remaining_flag() {
        let zeroed_after_ship = AcceptanceLineEligibility::from_facts(
            "sol-zero".to_string(),
            Quantity::from_str("0").unwrap(),
            vec![AcceptanceFactEligibility {
                fulfillment_line_id: "dl-1".to_string(),
                net_accepted_quantity: Quantity::from_str("0").unwrap(),
                eligible_quantity: Quantity::from_str("1").unwrap(),
            }],
        )
        .unwrap();
        assert_eq!(
            zeroed_after_ship.capped_fact_eligible(&zeroed_after_ship.facts[0]),
            Quantity::from_str("0").unwrap()
        );
        let derived = AcceptanceProgress::derive(std::slice::from_ref(&zeroed_after_ship)).unwrap();
        assert_eq!(derived.progress, FulfillmentProgress::Completed);
        assert!(!derived.has_remaining_eligible);

        let partial_reduced = AcceptanceLineEligibility::from_facts(
            "sol-partial".to_string(),
            Quantity::from_str("7").unwrap(),
            vec![AcceptanceFactEligibility {
                fulfillment_line_id: "dl-2".to_string(),
                net_accepted_quantity: Quantity::from_str("5").unwrap(),
                eligible_quantity: Quantity::from_str("5").unwrap(),
            }],
        )
        .unwrap();
        assert_eq!(partial_reduced.remaining_need_quantity(), Quantity::from_str("2").unwrap());
        assert_eq!(
            partial_reduced.capped_fact_eligible(&partial_reduced.facts[0]),
            Quantity::from_str("2").unwrap()
        );
        let derived = AcceptanceProgress::derive(std::slice::from_ref(&partial_reduced)).unwrap();
        assert_eq!(derived.progress, FulfillmentProgress::PartiallyFulfilled);
        assert!(derived.has_remaining_eligible);
    }

    // 构造指定净验收与应履约数量的行级投影。
    fn line_with_net(net_accepted: Quantity, required: Quantity) -> AcceptanceLineEligibility {
        AcceptanceLineEligibility::from_facts(
            "sol-1".to_string(),
            required,
            vec![AcceptanceFactEligibility {
                fulfillment_line_id: "dl-1".to_string(),
                net_accepted_quantity: net_accepted,
                eligible_quantity: Quantity::try_from(required.to_decimal() - net_accepted.to_decimal())
                    .unwrap(),
            }],
        )
        .unwrap()
    }
}
