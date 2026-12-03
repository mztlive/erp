//! `receipt_allocation` 回款核销分配（数据模型 §6.8）。

use std::collections::{HashMap, HashSet};

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::time::Instant;
use erp_core::ids::{CustomerReceiptId, ReceiptAllocationId, ReceivableEntryId};
use erp_core::money::Amount;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// 分配动作（数据模型 §6.8：`APPLY` 或 `REVERSE`）。
///
/// 全部金额存正数，方向只由动作表达；`REVERSE` 必须引用原 `APPLY` 分配。
/// 本域内 `sales_invoice_allocation` 复用同一枚举（跨域不共享枚举，D19 各自定义，
/// 见 A-G7 报告「地基修订候选」）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllocationAction {
    /// 正向核销分配。
    Apply,
    /// 反向冲减（引用原 `APPLY` 分配）。
    Reverse,
}

impl AllocationAction {
    /// 为界面或响应展示提供回款核销分配动作的中文名称；机器筛选和存储不使用该名称。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Apply => "核销",
            Self::Reverse => "冲减",
        }
    }

    /// 将回款核销分配动作转成用于持久化和查询的稳定代码，与中文展示文案分开。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Apply => "apply",
            Self::Reverse => "reverse",
        }
    }

    /// 将本动作应用于净额累计（`APPLY` 加、`REVERSE` 减）。
    ///
    /// 投影与账本快照共用同一求和语义；溢出语义与 [`Amount::checked_add`] /
    /// [`Amount::checked_sub`] 一致。
    /// 返回更新后的净额。
    ///
    /// 输入约定：
    /// - `total`：当前净额
    /// - `amount`：本次分配金额（正数）
    pub fn apply_to_net(self, total: Amount, amount: Amount) -> Amount {
        match self {
            Self::Apply => total.checked_add(amount),
            Self::Reverse => total.checked_sub(amount),
        }
    }
}

impl From<crate::entity::payable::AllocationAction> for AllocationAction {
    // 将付款分配动作转为回款分配动作（变体逐一对应，枚举定义本身不动）。
    // 返回语义相同的回款侧分配动作。
    //
    // 输入约定：
    // - `action`：付款侧分配动作
    fn from(action: crate::entity::payable::AllocationAction) -> Self {
        match action {
            crate::entity::payable::AllocationAction::Apply => Self::Apply,
            crate::entity::payable::AllocationAction::Reverse => Self::Reverse,
        }
    }
}

/// 回款核销分配创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceiptAllocationData {
    /// 回款单。
    pub customer_receipt_id: CustomerReceiptId,
    /// 被核销应收分录。
    pub receivable_entry_id: ReceivableEntryId,
    /// 回款单内追加序号（从 1 开始）。
    pub allocation_seq: u32,
    /// 分配动作。
    pub allocation_action: AllocationAction,
    /// 本次核销金额（正数）。
    pub allocated_amount: Amount,
    /// 核销时间。
    pub allocated_at: Instant,
    /// `REVERSE` 必填的原 `APPLY` 分配。
    pub reverses_allocation_id: Option<ReceiptAllocationId>,
}

/// 回款核销分配实体（正式事实，数据模型 §6.8）。
///
/// `(customer_receipt_id, allocation_seq)` 唯一；`REVERSE` 必须引用同一回款的
/// 有效 `APPLY` 且累计反向不超过原分配、净分配合计不得超过已过账回款金额是
/// 跨行约束，由 P3 过账事务校验（§8.3）。分配行过账后不可更新或删除，冲减
/// 追加引用原行的 `REVERSE`。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct ReceiptAllocation {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 回款单。
    pub customer_receipt_id: CustomerReceiptId,
    /// 被核销应收分录。
    pub receivable_entry_id: ReceivableEntryId,
    /// 回款单内追加序号。
    pub allocation_seq: u32,
    /// 分配动作。
    pub allocation_action: AllocationAction,
    /// 本次核销金额。
    pub allocated_amount: Amount,
    /// 核销时间。
    pub allocated_at: Instant,
    /// 原 `APPLY` 分配。
    pub reverses_allocation_id: Option<ReceiptAllocationId>,
}

impl ReceiptAllocation {
    /// 把回款核销或反向核销关联到具体应收分录，保留金额、顺序与原分配引用。
    ///
    /// 完成金额正数、序号从 1 起与「动作 ↔ 原分配引用」一致性校验：
    /// `REVERSE` 必填 `reverses_allocation_id`，`APPLY` 不得携带。
    /// 返回新建的分配实体。
    /// 当金额非正、序号为 0 或动作与引用不一致时返回错误。
    ///
    /// 输入约定：
    /// - `id`：实体主键（`erp_core::ids::ReceiptAllocationId`）
    pub fn new(id: ReceiptAllocationId, data: ReceiptAllocationData) -> Result<Self> {
        if data.allocated_amount.to_decimal().is_sign_negative()
            || data.allocated_amount.to_decimal().is_zero()
        {
            return Err(Error::from(crate::error::messages::shared::WRITE_OFF_AMOUNT_MUST_BE_POSITIVE));
        }
        if data.allocation_seq == 0 {
            return Err(Error::from(crate::error::messages::shared::START_REQUIRED));
        }
        validate_action_reference(data.allocation_action, data.reverses_allocation_id.is_some())?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            customer_receipt_id: data.customer_receipt_id,
            receivable_entry_id: data.receivable_entry_id,
            allocation_seq: data.allocation_seq,
            allocation_action: data.allocation_action,
            allocated_amount: data.allocated_amount,
            allocated_at: data.allocated_at,
            reverses_allocation_id: data.reverses_allocation_id,
        })
    }

    /// 拒绝改写或删除已过账的回款核销分配，保留原回款和应收分录的关联。
    pub fn update(&mut self, update: ReceiptAllocationData, updated_by: impl Into<String>) -> Result<()> {
        let _ = (update, updated_by);
        Err(Error::from(crate::error::messages::shared::UPDATE_DELETE_INVALID))
    }
}

// 校验分配动作与反向引用的一致性。
// 结果：一致返回 `Ok(())`。
// `REVERSE` 未携带引用或 `APPLY` 携带引用时返回错误。
//
// 输入约定：
// - `action`：分配动作
// - `has_reverse_reference`：是否携带原 `APPLY` 分配引用
pub(crate) fn validate_action_reference(action: AllocationAction, has_reverse_reference: bool) -> Result<()> {
    match action {
        AllocationAction::Apply if has_reverse_reference => {
            Err(Error::from(crate::error::messages::receivable::WRITE_OFF_RECORD_DISALLOWED))
        },
        AllocationAction::Reverse if !has_reverse_reference => {
            Err(Error::from(crate::error::messages::receivable::RECORD_REQUIRED))
        },
        _ => Ok(()),
    }
}

/// 回款核销反向计划行（SALES-E16）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptReversePlanRow {
    /// 被反向的原 `APPLY` 分配 ID。
    pub original_id: ReceiptAllocationId,
    /// 本次反向金额。
    pub amount: Amount,
    /// 被核销应收分录。
    pub entry_id: ReceivableEntryId,
}

/// 回款核销冲减计划块（按原分配逐条分摊，SALES-E16）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptReverseChunk {
    /// 被冲减的增加分录。
    pub increase_entry_id: ReceivableEntryId,
    /// 冲减金额。
    pub amount: Amount,
}

impl ReceiptAllocation {
    /// 计算下一可用分配序号（SALES-E17）。
    /// 返回 `max(allocation_seq) + 1`，空集合返回 `1`。
    /// 当最大序号已为 `u32::MAX` 时返回错误，调用方不得通过 `wrapping_add` 静默溢出。
    /// 调用边界：仅基于传入切片计算，不读取持久化或全局状态；并发唯一性仍由唯一索引或等价约束保证。
    ///
    /// 输入约定：
    /// - `allocations`：同一回款单已持久化分配集合
    pub fn next_allocation_seq(allocations: &[Self]) -> Result<u32> {
        let max = allocations.iter().map(|a| a.allocation_seq).max();
        match max {
            None => Ok(1),
            Some(value) if value == u32::MAX => {
                Err(Error::from(crate::error::messages::receivable::WRITE_OFF_LIMIT_INVALID))
            },
            Some(value) => Ok(value + 1),
        }
    }

    /// 为批量反向分配分配连续序号区间（SALES-E17）。
    /// 返回长度为 `count` 的连续序号向量，起点为 `next_allocation_seq`。
    /// 当空集合且 `count > 0` 时从 1 起算；当 `count == 0` 返回空向量；当区间末值超过 `u32::MAX` 或 `count` 导致溢出时返回错误。
    /// 调用边界：不触及持久化或全局 ID 生成器；调用方需在同一事务内写入并依赖唯一索引检测并发冲突。
    ///
    /// 输入约定：
    /// - `allocations`：同一回款单已持久化分配集合
    /// - `count`：本次需新增的反向行数
    pub fn next_allocation_seq_range(allocations: &[Self], count: usize) -> Result<Vec<u32>> {
        if count == 0 {
            return Ok(Vec::new());
        }
        let start = Self::next_allocation_seq(allocations)?;
        let end = start
            .checked_add((count as u32).saturating_sub(1))
            .ok_or_else(|| Error::from(crate::error::messages::receivable::WRITE_OFF_OVERFLOW))?;
        Ok((start..=end).collect())
    }

    /// 按原回款核销分配规划反向核销（SALES-E16，§8.3-3）。
    ///
    /// 按 `allocation_seq` 确定性排序并预聚合既有 `REVERSE`，逐笔有效 `APPLY` 扣除已反向后再分摊；金额不足时拒绝。
    /// 返回 `(反向分配行计划, 冲减块计划)`，两者一一对应且按序号顺序排列。
    /// 当有效 `APPLY` 净额不足以覆盖 `amount` 时返回 `BusinessLogicError`。
    /// 调用边界：纯内存计算，不依赖 MongoDB 自然顺序或外部 I/O；调用方负责在同一事务内持久化并通过 `revert_settlement` 的条件更新保证并发正确性。
    ///
    /// 输入约定：
    /// - `allocations`：原回款核销分配（`APPLY` + `REVERSE`，任意顺序）
    /// - `amount`：本次反向金额
    pub fn plan_reverse(
        allocations: &[Self],
        amount: Amount,
    ) -> Result<(Vec<ReceiptReversePlanRow>, Vec<ReceiptReverseChunk>)> {
        Self::plan_reverse_scoped(allocations, amount, None)
    }

    /// 按原回款核销分配规划反向核销，支持限定目标应收分录集合（多订单合并回款时严格隔离单笔销售单）。
    ///
    /// 当 `allowed_entry_ids` 为 `Some(set)` 时，仅回冲集合内属于目标订单的 `APPLY` 分配，
    /// 绝不越界回冲同一张回款单下其他销售单的核销分配；若目标订单有效分配不足，直接返回错误。
    pub fn plan_reverse_scoped(
        allocations: &[Self],
        amount: Amount,
        allowed_entry_ids: Option<&HashSet<String>>,
    ) -> Result<(Vec<ReceiptReversePlanRow>, Vec<ReceiptReverseChunk>)> {
        if amount.to_decimal().is_zero() {
            return Ok((Vec::new(), Vec::new()));
        }
        if amount.to_decimal().is_sign_negative() {
            return Err(Error::from(crate::error::messages::shared::PLAN_REVERSE_AMOUNT_MUST_BE_POSITIVE));
        }

        let mut remaining = amount;
        let mut rows = Vec::new();
        let mut chunks = Vec::new();
        for (allocation, effective) in reversible_allocations(allocations, allowed_entry_ids) {
            let chunk = effective.min(remaining);
            rows.push(ReceiptReversePlanRow {
                original_id: allocation.base.id.clone().into(),
                amount: chunk,
                entry_id: allocation.receivable_entry_id.clone(),
            });
            chunks.push(ReceiptReverseChunk {
                increase_entry_id: allocation.receivable_entry_id.clone(),
                amount: chunk,
            });
            remaining = remaining.checked_sub(chunk);
            if remaining.to_decimal().is_zero() {
                break;
            }
        }

        if !remaining.to_decimal().is_zero() {
            return Err(Error::from(if allowed_entry_ids.is_some() {
                crate::error::messages::receivable::ORDER_ALLOCATION_INSUFFICIENT
            } else {
                crate::error::messages::receivable::RECEIPT_ALLOCATION_INSUFFICIENT
            }));
        }
        Ok((rows, chunks))
    }

    pub(crate) fn reversible_total(allocations: &[Self], allowed_entry_ids: &HashSet<String>) -> Amount {
        reversible_allocations(allocations, Some(allowed_entry_ids))
            .into_iter()
            .fold(Amount::zero(), |total, (_, amount)| total.checked_add(amount))
    }

    /// 统计当前回款全部未冲减的核销余额（不限定应收分录）。
    pub fn total_reversible(allocations: &[Self]) -> Amount {
        reversible_allocations(allocations, None)
            .into_iter()
            .fold(Amount::zero(), |total, (_, amount)| total.checked_add(amount))
    }

    /// 统计当前回款历史上已正式核销的正向 `APPLY` 总额。
    pub fn total_applied(allocations: &[Self]) -> Amount {
        allocations
            .iter()
            .filter(|allocation| allocation.allocation_action == AllocationAction::Apply)
            .fold(Amount::zero(), |total, allocation| total.checked_add(allocation.allocated_amount))
    }
}

fn reversible_allocations<'a>(
    allocations: &'a [ReceiptAllocation],
    allowed_entry_ids: Option<&HashSet<String>>,
) -> Vec<(&'a ReceiptAllocation, Amount)> {
    let mut reverse_sums: HashMap<&str, Amount> = HashMap::new();
    for allocation in allocations {
        if allocation.allocation_action == AllocationAction::Reverse
            && let Some(original) = &allocation.reverses_allocation_id
        {
            let total = reverse_sums.entry(original.as_ref()).or_insert_with(Amount::zero);
            *total = total.checked_add(allocation.allocated_amount);
        }
    }

    let mut applies = allocations
        .iter()
        .filter(|allocation| {
            allocation.allocation_action == AllocationAction::Apply
                && allowed_entry_ids
                    .is_none_or(|allowed| allowed.contains(allocation.receivable_entry_id.as_ref()))
        })
        .filter_map(|allocation| {
            let reversed =
                reverse_sums.get(allocation.base.id.as_str()).copied().unwrap_or_else(Amount::zero);
            if allocation.allocated_amount <= reversed {
                return None;
            }
            Some((allocation, allocation.allocated_amount.checked_sub(reversed)))
        })
        .collect::<Vec<_>>();
    applies.sort_by(|(a, _), (b, _)| {
        a.allocation_seq.cmp(&b.allocation_seq).then_with(|| a.base.id.cmp(&b.base.id))
    });
    applies
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn data() -> ReceiptAllocationData {
        ReceiptAllocationData {
            customer_receipt_id: CustomerReceiptId::new("cr-1"),
            receivable_entry_id: ReceivableEntryId::new("re-1"),
            allocation_seq: 1,
            allocation_action: AllocationAction::Apply,
            allocated_amount: Amount::from_str("1000.00").unwrap(),
            allocated_at: Instant::from_unix_secs(1_700_000_000),
            reverses_allocation_id: None,
        }
    }

    #[test]
    fn new_accepts_valid_allocation() {
        let allocation = ReceiptAllocation::new(ReceiptAllocationId::new("rc-1"), data()).unwrap();
        assert_eq!(allocation.allocation_action, AllocationAction::Apply);
        assert_eq!(allocation.allocated_amount, Amount::from_str("1000.00").unwrap());
    }

    #[test]
    fn new_rejects_non_positive_amount_and_zero_seq() {
        let non_positive =
            ReceiptAllocationData { allocated_amount: Amount::from_str("0.00").unwrap(), ..data() };
        assert!(ReceiptAllocation::new(ReceiptAllocationId::new("rc-2"), non_positive).is_err());

        let zero_seq = ReceiptAllocationData { allocation_seq: 0, ..data() };
        assert!(ReceiptAllocation::new(ReceiptAllocationId::new("rc-3"), zero_seq).is_err());
    }

    #[test]
    fn new_enforces_action_reference_consistency() {
        for (action, reference, error) in [
            (AllocationAction::Apply, false, None),
            (AllocationAction::Apply, true, Some("核销分配不能引用其他分配记录")),
            (AllocationAction::Reverse, false, Some("办理冲正时必须关联原分配记录，请核对原单据")),
            (AllocationAction::Reverse, true, None),
        ] {
            let result = ReceiptAllocation::new(
                ReceiptAllocationId::new("allocation"),
                ReceiptAllocationData {
                    allocation_action: action,
                    reverses_allocation_id: reference.then(|| ReceiptAllocationId::new("original")),
                    ..data()
                },
            );
            match error {
                Some(message) => assert!(
                    matches!(result, Err(Error::LogicError(actual)) if actual == message),
                    "{action:?} / {reference}"
                ),
                None => {
                    let allocation = result.unwrap();
                    assert_eq!(allocation.allocation_action, action);
                    assert_eq!(allocation.reverses_allocation_id.is_some(), reference);
                },
            }
        }
    }

    #[test]
    fn formal_fact_rejects_update() {
        let mut allocation = ReceiptAllocation::new(ReceiptAllocationId::new("rc-1"), data()).unwrap();
        assert!(allocation.update(data(), "admin-2").is_err());
    }

    fn receipt_allocation_for_plan(
        id: &str,
        seq: u32,
        action: AllocationAction,
        amount: &str,
        entry: &str,
        reverses: Option<&str>,
    ) -> ReceiptAllocation {
        ReceiptAllocation::new(
            ReceiptAllocationId::new(id),
            ReceiptAllocationData {
                customer_receipt_id: CustomerReceiptId::new("cr-1"),
                receivable_entry_id: ReceivableEntryId::new(entry),
                allocation_seq: seq,
                allocation_action: action,
                allocated_amount: Amount::from_str(amount).unwrap(),
                allocated_at: Instant::from_unix_secs(1_700_000_000),
                reverses_allocation_id: reverses.map(ReceiptAllocationId::new),
            },
        )
        .unwrap()
    }

    #[test]
    fn receipt_plan_sorts_by_seq_deterministically() {
        let a2 = receipt_allocation_for_plan("rc-2", 2, AllocationAction::Apply, "100.00", "re-2", None);
        let a1 = receipt_allocation_for_plan("rc-1", 1, AllocationAction::Apply, "100.00", "re-1", None);
        let allocations = vec![a2.clone(), a1.clone()];
        let (rows, chunks) =
            ReceiptAllocation::plan_reverse(&allocations, Amount::from_str("150.00").unwrap()).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].original_id.to_string(), "rc-1");
        assert_eq!(rows[0].amount, Amount::from_str("100.00").unwrap());
        assert_eq!(rows[1].original_id.to_string(), "rc-2");
        assert_eq!(chunks[0].increase_entry_id.to_string(), "re-1");
    }

    #[test]
    fn receipt_plan_partial_and_full_reverse() {
        let a1 = receipt_allocation_for_plan("rc-1", 1, AllocationAction::Apply, "100.00", "re-1", None);
        let a2 = receipt_allocation_for_plan("rc-2", 2, AllocationAction::Apply, "50.00", "re-2", None);

        // partial 60 -> only first row partially
        let (rows, _) =
            ReceiptAllocation::plan_reverse(&[a1.clone(), a2.clone()], Amount::from_str("60.00").unwrap())
                .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].amount, Amount::from_str("60.00").unwrap());

        // full 150 -> both rows
        let (rows, _) =
            ReceiptAllocation::plan_reverse(&[a1, a2], Amount::from_str("150.00").unwrap()).unwrap();
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn receipt_plan_deducts_multiple_reverses_and_insufficient_fails() {
        let a1 = receipt_allocation_for_plan("rc-1", 1, AllocationAction::Apply, "100.00", "re-1", None);
        let r1 =
            receipt_allocation_for_plan("rc-r1", 2, AllocationAction::Reverse, "30.00", "re-1", Some("rc-1"));
        let r2 =
            receipt_allocation_for_plan("rc-r2", 3, AllocationAction::Reverse, "20.00", "re-1", Some("rc-1"));
        let allocations = vec![a1.clone(), r1, r2];
        let (rows, _) =
            ReceiptAllocation::plan_reverse(&allocations, Amount::from_str("50.00").unwrap()).unwrap();
        assert_eq!(rows[0].amount, Amount::from_str("50.00").unwrap());

        let err =
            ReceiptAllocation::plan_reverse(&allocations, Amount::from_str("60.00").unwrap()).unwrap_err();
        assert!(err.to_string().contains("不足"));
    }

    #[test]
    fn receipt_plan_zero_amount_and_duplicate_seq() {
        let a1 = receipt_allocation_for_plan("rc-1", 1, AllocationAction::Apply, "100.00", "re-1", None);
        let a2 = receipt_allocation_for_plan("rc-2", 1, AllocationAction::Apply, "100.00", "re-2", None);
        let (rows, chunks) =
            ReceiptAllocation::plan_reverse(&[a1.clone(), a2.clone()], Amount::from_str("0.00").unwrap())
                .unwrap();
        assert!(rows.is_empty() && chunks.is_empty());

        // duplicate seq should be deterministic by id
        let (rows, _) =
            ReceiptAllocation::plan_reverse(&[a2.clone(), a1.clone()], Amount::from_str("100.00").unwrap())
                .unwrap();
        assert_eq!(rows[0].original_id.to_string(), "rc-1");
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn receipt_plan_insufficient_and_zero_effective_skipped() {
        let a1 = receipt_allocation_for_plan("rc-1", 1, AllocationAction::Apply, "50.00", "re-1", None);
        let r1 =
            receipt_allocation_for_plan("rc-r1", 2, AllocationAction::Reverse, "50.00", "re-1", Some("rc-1"));
        let a2 = receipt_allocation_for_plan("rc-2", 3, AllocationAction::Apply, "30.00", "re-2", None);
        // a1 already fully reversed, should skip
        let (rows, _) =
            ReceiptAllocation::plan_reverse(&[a1, r1, a2], Amount::from_str("30.00").unwrap()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].original_id.to_string(), "rc-2");
    }

    #[test]
    fn receipt_next_seq_empty_and_sorted_and_duplicate() {
        assert_eq!(ReceiptAllocation::next_allocation_seq(&[]).unwrap(), 1);

        let a1 = receipt_allocation_for_plan("rc-1", 5, AllocationAction::Apply, "10.00", "re-1", None);
        let a2 = receipt_allocation_for_plan("rc-2", 2, AllocationAction::Apply, "10.00", "re-2", None);
        let a3 = receipt_allocation_for_plan("rc-3", 5, AllocationAction::Apply, "10.00", "re-3", None);
        assert_eq!(ReceiptAllocation::next_allocation_seq(&[a1, a2, a3]).unwrap(), 6);

        let range = ReceiptAllocation::next_allocation_seq_range(
            &[receipt_allocation_for_plan("rc-1", 3, AllocationAction::Apply, "10.00", "re-1", None)],
            3,
        )
        .unwrap();
        assert_eq!(range, vec![4, 5, 6]);
        assert!(ReceiptAllocation::next_allocation_seq_range(&[], 0).unwrap().is_empty());
    }

    #[test]
    fn receipt_next_seq_u32_max_fails() {
        let max_alloc =
            receipt_allocation_for_plan("rc-max", u32::MAX, AllocationAction::Apply, "10.00", "re-1", None);
        assert!(ReceiptAllocation::next_allocation_seq(std::slice::from_ref(&max_alloc)).is_err());
        assert!(ReceiptAllocation::next_allocation_seq_range(std::slice::from_ref(&max_alloc), 1).is_err());
        let near_max = receipt_allocation_for_plan(
            "rc-near",
            u32::MAX - 1,
            AllocationAction::Apply,
            "10.00",
            "re-1",
            None,
        );
        assert!(ReceiptAllocation::next_allocation_seq_range(&[near_max], 3).is_err());
    }
}
