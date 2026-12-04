//! 双口径查询规范化：拒绝不支持的口径、分组及排序，不静默忽略筛选。
use chrono::{Days, NaiveDate};

use super::dto::{CurrentQualityQuery, HistoryQualityQuery};
use crate::Result;

pub const PERIOD_BASIS: &str = "sales_order_effective_date";
pub const BASIS_LABEL: &str = "销售单生效日";
/// 已校验的上海自然日边界。
pub struct PeriodBounds {
    pub from: i64,
    pub until: i64,
}

impl CurrentQualityQuery {
    /// 校验客户质量报表筛选时，单次最多一年；现任分组下钻只接受现任人员或组织精确身份。
    ///
    /// # 返回
    /// 返回上海自然日左闭右开的 UTC 秒边界：`from` 为开始日零点，`until` 为结束日次日零点。
    ///
    /// # 错误
    /// 分页、排序、筛选文本、`dimension` 不在 `customer`／`owner_user`／`owner_org`、
    /// `owner_group` 不是精确人员或组织身份，或期间颠倒、相隔超过 366 天、日期不是 `YYYY-MM-DD` 时返回 `ValidationError`。
    pub fn validate(&self) -> Result<PeriodBounds> {
        validate_paging(self.page, self.page_size, self.scope_version.as_deref())?;
        validate_sort(&self.sort, &["orderCount", "grossTotal", "customerNo", "label", "customerCount"])?;
        validate_text([&self.q, &self.customer_id])?;
        if !["customer", "owner_user", "owner_org"].contains(&self.dimension.as_str()) {
            return Err(crate::errors::quality_current_group_invalid());
        }
        validate_group(self.owner_group.as_deref(), "当前负责人员或组织", &["user", "org"])?;
        validate_period(&self.from, &self.to)
    }
}

impl HistoryQualityQuery {
    /// 校验客户质量报表筛选时，单次最多一年；历史下钻只接受冻结人员或组织的精确分组身份。
    ///
    /// # 返回
    /// 返回上海自然日左闭右开的 UTC 秒边界：`from` 为开始日零点，`until` 为结束日次日零点。
    ///
    /// # 错误
    /// 分页、排序、筛选文本、`dimension` 不在 `attribution_user`／`attribution_org`、
    /// `attribution_group` 不是精确冻结人员或组织身份，或期间颠倒、相隔超过 366 天、日期不是 `YYYY-MM-DD` 时返回 `ValidationError`。
    pub fn validate(&self) -> Result<PeriodBounds> {
        validate_paging(self.page, self.page_size, self.scope_version.as_deref())?;
        validate_sort(&self.sort, &["orderCount", "grossTotal", "label"])?;
        validate_text([&self.q, &self.customer_id])?;
        if !["attribution_user", "attribution_org"].contains(&self.dimension.as_str()) {
            return Err(crate::errors::quality_attribution_group_invalid());
        }
        validate_group(
            self.attribution_group.as_deref(),
            "历史归属人员或组织",
            &["attribution_user", "attribution_org"],
        )?;
        validate_period(&self.from, &self.to)
    }
}

// 生成客户质量报表筛选分页时，分页与跨页版本在读取事实前验证。
fn validate_paging(page: usize, page_size: usize, scope_version: Option<&str>) -> Result<()> {
    if page == 0 || page > 1_000_000 || ![20, 50, 100].contains(&page_size) {
        return Err(crate::errors::quality_pagination_invalid());
    }
    if page > 1 && scope_version.is_none_or(str::is_empty) {
        return Err(crate::errors::quality_scope_version_required());
    }
    if scope_version.is_some_and(|version| version.len() > 512) {
        return Err(crate::errors::quality_query_expired());
    }
    Ok(())
}

// 校验客户质量报表筛选时，使用界面列排序白名单，空值统一排最后。
fn validate_sort(sort: &str, fields: &[&str]) -> Result<()> {
    let Some((field, direction)) = sort.split_once(':') else {
        return Err(crate::errors::quality_sort_invalid());
    };
    if !["asc", "desc"].contains(&direction) || !fields.contains(&field) {
        return Err(crate::errors::quality_sort_unsupported());
    }
    Ok(())
}

// 校验客户质量报表筛选时，文本有界且不接受超长身份。
fn validate_text<'a>(values: impl IntoIterator<Item = &'a Option<String>>) -> Result<()> {
    for value in values.into_iter().flatten() {
        if value.len() > 512 {
            return Err(crate::errors::report_text_filter_too_long());
        }
    }
    Ok(())
}

// 校验客户质量报表筛选时，下钻仅接受精确分组身份；空后缀明确表示未知归属。
fn validate_group(group: Option<&str>, name: &str, dimensions: &[&str]) -> Result<()> {
    let Some(group) = group else {
        return Ok(());
    };
    let Some((dimension, id)) = group.split_once(':') else {
        return Err(crate::errors::quality_group_invalid(name));
    };
    if !dimensions.contains(&dimension)
        || id.len() > 128
        || (!id.is_empty() && !id.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)))
    {
        return Err(crate::errors::quality_group_invalid(name));
    }
    Ok(())
}

// 校验客户质量报表筛选时，严格校验零填充日期，区间左闭右开且不超过 367 天。
fn validate_period(from: &str, to: &str) -> Result<PeriodBounds> {
    let from = parse_date(from)?;
    let to = parse_date(to)?;
    if to < from || (to - from).num_days() > 366 {
        return Err(crate::errors::report_date_range_invalid());
    }
    let next = to.checked_add_days(Days::new(1)).ok_or_else(crate::errors::end_date_invalid)?;
    Ok(PeriodBounds { from: midnight(from), until: midnight(next) })
}

// 规范化客户质量报表筛选输入时，严格校验零填充日期。
fn parse_date(text: &str) -> Result<NaiveDate> {
    let date =
        NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| crate::errors::date_format_invalid())?;
    if date.format("%Y-%m-%d").to_string() != text {
        return Err(crate::errors::date_format_invalid());
    }
    Ok(date)
}

// 处理客户质量报表筛选时，上海自然日零点换算 UTC 秒，固定时区不依赖机器时区。
fn midnight(date: NaiveDate) -> i64 {
    date.and_hms_opt(0, 0, 0).expect("合法零点").and_utc().timestamp() - 8 * 3600
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_and_history_dimensions_are_not_interchangeable() {
        let current = CurrentQualityQuery {
            from: "2026-09-01".into(),
            to: "2026-09-30".into(),
            dimension: "attribution_user".into(),
            ..Default::default()
        };
        assert!(current.validate().is_err());

        let history = HistoryQualityQuery {
            from: "2026-09-01".into(),
            to: "2026-09-30".into(),
            dimension: "owner_user".into(),
            ..Default::default()
        };
        assert!(history.validate().is_err());
    }

    #[test]
    fn invalid_group_identifies_the_business_filter_without_echoing_the_input() {
        let query: CurrentQualityQuery = serde_json::from_value(serde_json::json!({
            "from": "2026-09-01",
            "to": "2026-09-30",
            "owner_group": "PRIVATE_GROUP"
        }))
        .unwrap();
        assert!(matches!(
            query.validate(),
            Err(crate::Error::ValidationError(note)) if note == "未选中有效的当前负责人员或组织，请返回报表重新选择分组"
        ));
    }

    #[test]
    fn unknown_fields_and_mixed_caliber_params_are_rejected() {
        let mixed = serde_json::json!({"from":"2026-09-01","to":"2026-09-30","attribution_user_ids":"u-1"});
        assert!(serde_json::from_value::<CurrentQualityQuery>(mixed).is_err());
        let mixed = serde_json::json!({"from":"2026-09-01","to":"2026-09-30","owner_user_ids":"u-1"});
        assert!(serde_json::from_value::<HistoryQualityQuery>(mixed).is_err());
        let paged = CurrentQualityQuery { page: 2, ..Default::default() };
        assert!(paged.validate().is_err());
    }
}
