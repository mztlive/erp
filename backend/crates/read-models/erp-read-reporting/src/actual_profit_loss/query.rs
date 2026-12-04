//! 查询规范化：拒绝不支持的口径、分组及排序，不静默忽略筛选。
use chrono::{Days, NaiveDate};
use erp_finance::entity::cost::CostType;

use super::dto::ProfitLossQuery;
use crate::Result;

pub const PERIOD_BASIS: &str = "sales_order_effective_date";
pub const BASIS_LABEL: &str = "销售单生效日（累计实际成本）";
pub const FORMULA_VERSION: &str = "non-voucher-net-v1";
/// 已校验的上海自然日边界。
pub struct PeriodBounds {
    pub from: i64,
    pub until: i64,
}
impl ProfitLossQuery {
    /// 校验实际盈亏报表时，单次最多一年；分页和所有枚举在读取事实前验证。
    /// 第二页起缺范围版本按范围变化冲突拒绝，与销售／成本列表一致。
    ///
    /// # 返回
    /// 成功时返回上海自然日的起止边界，`until` 为结束日的下一自然日零点。
    ///
    /// # 错误
    /// 口径、覆盖、分组、分页、范围版本、排序、筛选文本、成本类型或日期非法时返回 `ValidationError`；第二页起缺少范围版本时返回范围变化错误。
    pub fn validate(&self) -> Result<PeriodBounds> {
        if self.period_basis != PERIOD_BASIS {
            return Err(crate::errors::profit_loss_period_basis_invalid());
        }
        if !["covered", "uncovered", "all"].contains(&self.coverage.as_str()) {
            return Err(crate::errors::profit_loss_coverage_filter_invalid());
        }
        if !["sales_order", "customer", "scenario", "attribution_user", "attribution_org"]
            .contains(&self.dimension.as_str())
        {
            return Err(crate::errors::profit_loss_group_unsupported());
        }

        if self.page == 0 || self.page > 1_000_000 || ![20, 50, 100].contains(&self.page_size) {
            return Err(crate::errors::profit_loss_pagination_invalid());
        }
        if self.page > 1 && self.scope_version.as_deref().is_none_or(str::is_empty) {
            return Err(crate::errors::profit_loss_scope_version_required());
        }
        if self.scope_version.as_ref().is_some_and(|version| version.len() > 128) {
            return Err(crate::errors::profit_loss_query_expired());
        }

        self.validate_sort()?;
        self.validate_text()?;
        self.validate_attribution_group()?;

        let from = parse_date(&self.from)?;
        let to = parse_date(&self.to)?;
        if to < from || (to - from).num_days() > 366 {
            return Err(crate::errors::report_date_range_invalid());
        }
        let next = to.checked_add_days(Days::new(1)).ok_or_else(crate::errors::end_date_invalid)?;
        Ok(PeriodBounds { from: midnight(from), until: midnight(next) })
    }
    // 校验实际盈亏报表时，下钻仅接受历史人员或组织的精确分组身份；空后缀明确表示未知归属。
    fn validate_attribution_group(&self) -> Result<()> {
        let Some(group) = &self.attribution_group else {
            return Ok(());
        };
        let Some((dimension, id)) = group.split_once(':') else {
            return Err(crate::errors::profit_loss_attribution_group_invalid());
        };
        if !["attribution_user", "attribution_org"].contains(&dimension)
            || id.len() > 128
            || !id.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        {
            return Err(crate::errors::profit_loss_attribution_identity_invalid());
        }
        Ok(())
    }
    // 校验实际盈亏报表时，使用界面列排序白名单，空值统一排最后。
    fn validate_sort(&self) -> Result<()> {
        let Some((field, direction)) = self.sort.split_once(':') else {
            return Err(crate::errors::profit_loss_sort_invalid());
        };
        if !["asc", "desc"].contains(&direction)
            || ![
                "identityLabel",
                "netSalesRevenue",
                "actualProcurementCostNet",
                "actualFulfillmentCostNet",
                "reductionsNet",
                "actualProfitLossNet",
                "marginRate",
                "coverageState",
            ]
            .contains(&field)
        {
            return Err(crate::errors::profit_loss_sort_field_unsupported());
        }
        Ok(())
    }
    // 校验实际盈亏报表时，文本有界，成本类别只接受财务领域已有代码。
    fn validate_text(&self) -> Result<()> {
        for value in
            [&self.q, &self.customer_id, &self.sales_order_id, &self.benefit_scenario, &self.cost_types]
                .into_iter()
                .flatten()
        {
            if value.len() > 512 {
                return Err(crate::errors::report_text_filter_too_long());
            }
        }

        for code in self.cost_codes() {
            if !cost_types().iter().any(|t| t.as_str() == code) {
                return Err(crate::errors::profit_loss_cost_type_invalid());
            }
        }
        Ok(())
    }
    /// 处理实际盈亏报表时，成本筛选命中销售单后保留整单成本，不能只减所选类别而虚增利润。
    ///
    /// # 返回
    /// 返回逗号分隔的成本代码；未筛选时为空。
    pub fn cost_codes(&self) -> Vec<&str> {
        self.cost_types.as_deref().unwrap_or("").split(',').map(str::trim).filter(|s| !s.is_empty()).collect()
    }
}
/// 处理实际盈亏报表时，完整费用字典，也用于空结果时仍可修改筛选。
///
/// # 返回
/// 返回九种 `CostType`。
pub fn cost_types() -> [CostType; 9] {
    [
        CostType::Product,
        CostType::Logistics,
        CostType::Printing,
        CostType::Storage,
        CostType::Delivery,
        CostType::PlatformTech,
        CostType::OfflineService,
        CostType::Rebate,
        CostType::Other,
    ]
}
// 规范化实际盈亏报表输入时，严格校验零填充日期。
fn parse_date(text: &str) -> Result<NaiveDate> {
    let date =
        NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| crate::errors::date_format_invalid())?;
    if date.format("%Y-%m-%d").to_string() != text {
        return Err(crate::errors::date_format_invalid());
    }
    Ok(date)
}
// 处理实际盈亏报表时，上海自然日零点换算 UTC 秒，固定时区不依赖机器时区。
//
// # Panics
// `NaiveDate::and_hms_opt(0, 0, 0)` 对合法日期应成功；失败时 panic。
fn midnight(date: NaiveDate) -> i64 {
    date.and_hms_opt(0, 0, 0).expect("合法零点").and_utc().timestamp() - 8 * 3600
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_use_shanghai_and_reject_unsupported_filters() {
        let mut q = ProfitLossQuery {
            from: "2026-09-01".into(),
            to: "2026-09-30".into(),
            period_basis: PERIOD_BASIS.into(),
            coverage: "all".into(),
            dimension: "sales_order".into(),
            sort: "actualProfitLossNet:asc".into(),
            page: 1,
            page_size: 20,
            ..Default::default()
        };
        assert_eq!(
            chrono::DateTime::from_timestamp(q.validate().unwrap().from, 0).unwrap().to_rfc3339(),
            "2026-08-31T16:00:00+00:00"
        );

        q.period_basis = "cost_occurred_date".into();
        assert!(q.validate().is_err());
        q.period_basis = PERIOD_BASIS.into();
        q.to = "2026-08-01".into();
        assert!(q.validate().is_err());
        q.to = "2026-09-30".into();
        q.cost_types = Some("$where".into());
        assert!(q.validate().is_err());
    }

    #[test]
    fn second_page_without_scope_version_is_data_scope_changed_conflict() {
        let mut q = ProfitLossQuery {
            from: "2026-09-01".into(),
            to: "2026-09-30".into(),
            period_basis: PERIOD_BASIS.into(),
            coverage: "all".into(),
            dimension: "sales_order".into(),
            sort: "actualProfitLossNet:asc".into(),
            page: 2,
            page_size: 20,
            ..Default::default()
        };

        match q.validate() {
            Err(crate::Error::ConflictError(message)) => {
                assert_eq!(
                    message,
                    "DATA_SCOPE_CHANGED：无法继续查看盈亏报表的后续页，请从第一页刷新后再翻页"
                );
            },
            Err(_) | Ok(_) => panic!("expected DATA_SCOPE_CHANGED conflict"),
        }
        q.scope_version = Some("v1".into());
        assert!(q.validate().is_ok());
    }
}
