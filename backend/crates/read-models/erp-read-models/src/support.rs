//! Crate 内复用的纯查询装配。
//!
//! 只收敛本 crate 内复用的纯逻辑（分页守卫文案、保序/排序去重、
//! 范围变化错误），不改变任何过滤、排序、总数与回退语义；
//! 事实权限仍由拥有领域执行，本模块不接触数据库。

use std::collections::HashSet;

use application_core::{EmptyScopeVersion, ScopeVersion};
use erp_core::money::Quantity;
use rust_decimal::Decimal;
use serde::Serialize;

use crate::{Error, Result};

/// 订单当前生效行的独立退货数量与净有效数量。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct OrderLineReturnQuantityView {
    /// 销售稳定行或采购当前版本行的身份。
    pub line_id: String,
    /// 当前订单版本之外，由已确认退货扣减的数量。
    pub returned_quantity: Quantity,
    /// 当前版本数量扣除已确认退货，最低为零。
    pub net_effective_quantity: Quantity,
}

impl OrderLineReturnQuantityView {
    pub(crate) fn new(line_id: &str, ordered: Quantity, returned: Option<Quantity>) -> Result<Self> {
        let returned_quantity = returned.unwrap_or(Quantity::try_from(Decimal::ZERO)?);
        let net = ordered
            .to_decimal()
            .checked_sub(returned_quantity.to_decimal())
            .ok_or_else(Error::net_effective_quantity_overflow)?;
        Ok(Self {
            line_id: line_id.to_owned(),
            returned_quantity,
            net_effective_quantity: Quantity::try_from(net.max(Decimal::ZERO))?,
        })
    }
}

// 核对读模型通用查询边界时，深分页必须携带范围版本，禁止不同授权页拼接。
//
// 调用参数：
// * `page` - 请求页码（已规整为从 1 起）
// * `scope_version` - 调用方回传的范围版本
//
// 首页或携带非空版本时成功。
//
// 失败边界：
// * `ConflictError` - 后续页缺失范围版本时拒绝，要求从第一页刷新
pub fn ensure_deep_page(page: u64, scope_version: Option<&str>) -> Result<()> {
    ScopeVersion::new(scope_version, EmptyScopeVersion::Missing)
        .require_for_page(page)
        .map_err(|error| Error::data_scope_changed(error.detail()))
}

pub use application_core::dedup_ordered;

// 为跨域仓储准备批量 `$in` 键时排序并去重，保证候选顺序稳定。
//
// 调用参数：
// * `values` - 待去重的迭代器
//
// 返回按升序稳定排序的唯一集合。
pub fn dedup_sorted<T>(values: impl IntoIterator<Item = T>) -> Vec<T>
where
    T: Ord,
{
    let mut values = values.into_iter().collect::<Vec<_>>();
    values.sort();
    values.dedup();
    values
}

// 整理关联账号 ID 时去除首尾空白及空键，并按首次出现顺序去重。
//
// 调用参数：
// * `values` - 原始账号 ID 引用迭代器，允许空白与重复
//
// 返回去空白、去重后按首次出现顺序排列的账号 ID。
pub fn dedup_trimmed_nonempty<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() || !seen.insert(trimmed) {
            continue;
        }
        unique.push(trimmed.to_string());
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_quantities_keep_exact_decimals_and_clamp_net_at_zero() {
        let ordered = "1.000003".parse().unwrap();
        let no_returns = OrderLineReturnQuantityView::new("unreturned", ordered, None).unwrap();
        assert_eq!(no_returns.returned_quantity, "0".parse().unwrap());
        assert_eq!(no_returns.net_effective_quantity, ordered);

        let partially_returned =
            OrderLineReturnQuantityView::new("partial", ordered, Some("0.000002".parse().unwrap())).unwrap();
        assert_eq!(
            serde_json::to_value(partially_returned).unwrap(),
            serde_json::json!({
                "line_id": "partial",
                "returned_quantity": "0.000002",
                "net_effective_quantity": "1.000001",
            })
        );

        let returned = "2.1".parse().unwrap();
        let entire_line = OrderLineReturnQuantityView::new("returned", ordered, Some(returned)).unwrap();
        assert_eq!(entire_line.returned_quantity, returned);
        assert_eq!(entire_line.net_effective_quantity, "0".parse().unwrap());
    }

    #[test]
    fn deep_page_guard_accepts_first_page_and_versioned_later_pages() {
        assert!(ensure_deep_page(1, None).is_ok());
        assert!(ensure_deep_page(2, Some("v1")).is_ok());
        assert!(ensure_deep_page(2, None).is_err());
        assert!(ensure_deep_page(2, Some("")).is_err());
        assert!(
            matches!(ensure_deep_page(2, None).unwrap_err(), Error::ConflictError(message) if message == "DATA_SCOPE_CHANGED：请从第一页刷新后继续查询")
        );
    }

    #[test]
    fn scope_changed_error_keeps_unified_prefix() {
        let error = Error::data_scope_changed("请从第一页刷新后继续查询");
        assert!(
            matches!(error, Error::ConflictError(message) if message == "DATA_SCOPE_CHANGED：请从第一页刷新后继续查询")
        );
    }

    #[test]
    fn ordered_dedup_keeps_first_seen_order() {
        assert_eq!(
            dedup_ordered(["sup-1".to_string(), "sup-2".to_string(), "sup-1".to_string()]),
            vec!["sup-1".to_string(), "sup-2".to_string()]
        );
        assert!(dedup_ordered(Vec::<String>::new()).is_empty());
    }

    #[test]
    fn sorted_dedup_is_stable_for_batch_queries() {
        assert_eq!(
            dedup_sorted(["b".to_string(), "a".to_string(), "b".to_string()]),
            vec!["a".to_string(), "b".to_string()]
        );
    }

    #[test]
    fn trimmed_ids_skip_blank_and_dedup() {
        assert_eq!(
            dedup_trimmed_nonempty([" buyer-1 ", "buyer-1", "   ", "buyer-2"]),
            vec!["buyer-1".to_string(), "buyer-2".to_string()]
        );
        assert!(dedup_trimmed_nonempty(["   ", ""]).is_empty());
    }
}
