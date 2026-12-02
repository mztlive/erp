//! 工作台搜索条件；仅收窄已授权事项，不参与权限授予。
use chrono::{FixedOffset, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};

use super::SearchDocument;
use crate::Result;
use crate::dto::work_item::WorkItemListParams;

/// 多视图共用查询条件，线协议以 filters JSON 传输。
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorkspaceFilters {
    pub due: Option<String>,
    pub item_types: Vec<String>,
    pub counterparties: Vec<String>,
    pub handlers: Vec<String>,
    pub sales_orders: Vec<String>,
    pub purchase_orders: Vec<String>,
    pub warehouses: Vec<String>,
    pub business_types: Vec<String>,
    pub statuses: Vec<String>,
    pub date_field: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub undated: bool,
    pub blocked: bool,
    pub option_query: Option<String>,
    pub include_options: bool,
}

impl WorkspaceFilters {
    /// 解析并校验查询边界。
    /// 返回去重后的合法条件。
    ///
    /// 非法字段、日期、类型或过长条件返回校验错误。
    ///
    /// `raw` 为可选 JSON 条件。
    pub fn parse(raw: Option<&str>) -> Result<Self> {
        let mut value: Self = match raw {
            Some(raw) if raw.len() <= 32000 => {
                serde_json::from_str(raw).map_err(|_| crate::error::messages::work_item::parse_invalid())?
            },
            Some(_) => return Err(crate::error::messages::work_item::filters_invalid()),
            None => Self::default(),
        };

        for values in [
            &mut value.item_types,
            &mut value.counterparties,
            &mut value.handlers,
            &mut value.sales_orders,
            &mut value.purchase_orders,
            &mut value.warehouses,
            &mut value.business_types,
            &mut value.statuses,
        ] {
            if values.len() > 100 || values.iter().any(|s| s.trim().is_empty() || s.chars().count() > 256) {
                return Err(crate::error::messages::work_item::values_len_iter_invalid());
            }
            for item in values.iter_mut() {
                *item = item.trim().to_owned();
            }
            values.sort();
            values.dedup();
        }

        value.validate_dates()?;
        if value.due.as_deref().is_some_and(|due| !["today", "overdue"].contains(&due)) {
            return Err(crate::error::messages::work_item::value_due_as_deref_invalid());
        }
        if value.due.is_some() && (value.date_from.is_some() || value.date_to.is_some() || value.undated) {
            return Err(crate::error::messages::work_item::date_disallowed());
        }

        if value.option_query.as_ref().is_some_and(|q| q.chars().count() > 128) {
            return Err(crate::error::messages::work_item::value_option_query_as_ref_invalid());
        }
        Ok(value)
    }

    // 规范化队列筛选时检查日期格式及含首尾的区间是否有效，不把非法日期当成无筛选。
    fn validate_dates(&self) -> Result<()> {
        if self.date_field.as_deref().is_some_and(|v| !["created", "due", "completed"].contains(&v)) {
            return Err(crate::error::messages::work_item::time_unsupported());
        }
        if self.undated && (self.date_from.is_some() || self.date_to.is_some()) {
            return Err(crate::error::messages::work_item::validate_dates_date_disallowed());
        }
        let from = self.date_from.as_deref().map(date_seconds).transpose()?;
        let to = self.date_to.as_deref().map(date_seconds).transpose()?;
        if from.zip(to).is_some_and(|(a, b)| a > b) {
            return Err(crate::error::messages::work_item::start_date_disallowed());
        }
        Ok(())
    }

    /// 返回当前维度的已选值，用于保留候选标签。
    /// 该字段的已选值；未知字段返回空切片。
    ///
    /// `key` 为筛选字段名。
    pub fn selected(&self, key: &str) -> &[String] {
        match key {
            "item_types" => &self.item_types,
            "counterparties" => &self.counterparties,
            "handlers" => &self.handlers,
            "sales_orders" => &self.sales_orders,
            "purchase_orders" => &self.purchase_orders,
            "warehouses" => &self.warehouses,
            "business_types" => &self.business_types,
            "statuses" => &self.statuses,
            _ => &[],
        }
    }

    /// 判断全部结构化条件；同维度 OR，不同维度 AND。
    /// 全部条件成立时返回 true。
    ///
    /// 输入条件须先经过 parse 校验。
    ///
    /// `document` 为已授权事项检索资料。
    pub fn matches(&self, document: &SearchDocument) -> bool {
        self.matches_without_item_types(document) && self.matches_item_types(document)
    }

    // 统计分类拆解时先应用除 `item_types` 之外的全部结构化筛选。
    pub(crate) fn matches_without_item_types(&self, document: &SearchDocument) -> bool {
        let facets = [
            (&self.counterparties, "counterparties"),
            (&self.handlers, "handlers"),
            (&self.sales_orders, "sales_orders"),
            (&self.purchase_orders, "purchase_orders"),
            (&self.warehouses, "warehouses"),
            (&self.business_types, "business_types"),
            (&self.statuses, "statuses"),
        ];
        facets.iter().all(|(selected, key)| matches_facet(document, selected, key))
            && (!self.blocked || document.blocked)
            && self.matches_date(document)
    }

    // 仅检查 `item_types` 维度，供统计汇总选中集使用。
    pub(crate) fn matches_item_types(&self, document: &SearchDocument) -> bool {
        matches_facet(document, &self.item_types, "item_types")
    }

    fn matches_date(&self, document: &SearchDocument) -> bool {
        if !self.undated && self.date_from.is_none() && self.date_to.is_none() {
            return true;
        }
        let timestamp = match self.date_field.as_deref().unwrap_or("due") {
            "created" => document.created_at,
            "completed" => document.completed_at,
            _ => document.due_at,
        };
        if self.undated {
            return timestamp.is_none();
        }
        let Some(timestamp) = timestamp else {
            return false;
        };
        self.date_from.as_deref().is_none_or(|date| date_seconds(date).is_ok_and(|v| timestamp >= v))
            && self
                .date_to
                .as_deref()
                .is_none_or(|date| date_seconds(date).is_ok_and(|v| timestamp < v + 86400))
    }
}

fn matches_facet(document: &SearchDocument, selected: &[String], key: &str) -> bool {
    if selected.is_empty() {
        return true;
    }
    document.values.get(key).is_some_and(|values| values.iter().any(|v| selected.contains(&v.value)))
        || document
            .facet_aliases
            .get(key)
            .is_some_and(|aliases| aliases.iter().any(|alias| selected.contains(alias)))
}

fn date_seconds(value: &str) -> Result<i64> {
    let date = NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .filter(|d| d.format("%Y-%m-%d").to_string() == value)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .and_then(|d| FixedOffset::east_opt(8 * 3600)?.from_local_datetime(&d).single());
    date.map(|d| d.timestamp()).ok_or_else(crate::error::messages::work_item::input_date_invalid)
}

/// 工作台 HTTP 查询扩展；保留既有领域调用入参。
#[derive(Debug, Clone)]
pub struct WorkItemSearchParams {
    pub base: WorkItemListParams,
    pub filters: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_dates_and_unknown_filters() {
        for raw in [
            r#"{"date_from":"2026-02-30"}"#,
            r#"{"date_from":"2026-10-24","date_to":"2026-10-23"}"#,
            r#"{"undated":true,"date_to":"2026-10-23"}"#,
            r#"{"owner_scope":"company"}"#,
        ] {
            assert!(WorkspaceFilters::parse(Some(raw)).is_err());
        }
    }
    #[test]
    fn dates_include_end_day_and_missing_is_not_zero() {
        let filter =
            WorkspaceFilters::parse(Some(r#"{"date_from":"2026-10-23","date_to":"2026-10-23"}"#)).unwrap();
        let mut doc = SearchDocument::default();
        assert!(!filter.matches(&doc));
        doc.due_at = Some(date_seconds("2026-10-23").unwrap() + 86399);
        assert!(filter.matches(&doc));
        doc.due_at = Some(date_seconds("2026-10-24").unwrap());
        assert!(!filter.matches(&doc));
    }
    #[test]
    fn dimensions_intersect_and_values_union() {
        let filter =
            WorkspaceFilters::parse(Some(r#"{"handlers":["a","b","a"],"counterparties":["客户"]}"#)).unwrap();
        assert_eq!(filter.handlers, ["a", "b"]);
        let mut doc = SearchDocument::default();
        doc.facet("handlers", "b", "李四");
        assert!(!filter.matches(&doc));
        doc.facet("counterparties", "客户", "客户");
        assert!(filter.matches(&doc));
    }
}
