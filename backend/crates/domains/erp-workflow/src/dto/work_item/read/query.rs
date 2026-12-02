use std::collections::{BTreeMap, HashMap};

use application_core::{normalized_text, page_or_default, page_size_or_default};
use serde::{Deserialize, Serialize};
use validator::Validate;

use super::status::{WORK_ITEM_TYPES, WorkItemFamily, WorkItemScope, WorkItemSort, family_of};
use super::view::WorkItemView;
pub use crate::entity::work_item::WorkItemDueFilter;
use crate::entity::work_item::{WorkItemPriority, WorkItemStatus, WorkItemType};
use crate::error::{Error, Result};

pub(super) const DEFAULT_TIMEZONE: &str = "Asia/Shanghai";

/// 队列查询参数。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct WorkItemListParams {
    /// 必填责任范围。
    pub scope: WorkItemScope,
    /// 可选任务族。
    pub family: Option<WorkItemFamily>,
    /// 可选固定任务类型。
    pub work_item_type: Option<WorkItemType>,
    /// 历史状态筛选；开放范围只允许 `OPEN`。
    pub status: Option<WorkItemStatus>,
    /// 到期时间筛选。
    pub due: Option<WorkItemDueFilter>,
    /// 逗号分隔优先级序号，1 至 4 对应紧急至低。
    pub priorities: Option<String>,
    /// 在授权结果内按固定安全摘要字段检索。
    #[validate(length(max = 128, message = "检索词不能超过128个字符"))]
    pub q: Option<String>,
    /// 逗号分隔的当前处理人稳定 ID，最多 100 项；只收窄授权结果。
    #[validate(length(max = 8000, message = "处理人筛选不能超过8000个字符"))]
    pub handler_user_ids: Option<String>,
    /// 逗号分隔的来源销售单 ID，最多 100 项；只收窄授权结果。
    #[validate(length(max = 8000, message = "来源销售单筛选不能超过8000个字符"))]
    pub sales_order_ids: Option<String>,
    /// 逗号分隔的来源采购单 ID，最多 100 项；只收窄授权结果。
    #[validate(length(max = 8000, message = "来源采购单筛选不能超过8000个字符"))]
    pub purchase_order_ids: Option<String>,
    /// 逗号分隔的往来单位稳定 ID（客户/供应商/结算主体），最多 100 项；只收窄授权结果。
    #[serde(default)]
    #[validate(length(max = 8000, message = "往来单位筛选不能超过8000个字符"))]
    pub counterparty_ids: Option<String>,
    /// 排序方式，默认按创建时间倒序。
    pub sort: Option<WorkItemSort>,
    /// 服务端返回的队列上下文；当前实现只接受同查询重算值。
    pub queue_context_id: Option<String>,
    /// 首次查询返回的范围版本；后续页必须原样回传。
    #[validate(length(max = 128, message = "任务列表查询信息无效，请从第一页重新查询"))]
    pub scope_version: Option<String>,
    /// 希望聚焦的任务；不可见时服务端失败关闭。
    #[validate(length(max = 128, message = "定位任务编号不能超过128个字符"))]
    pub current_work_item_id: Option<String>,
    /// IANA 时区；当前版本固定支持 `Asia/Shanghai`。
    pub timezone: Option<String>,
    /// 页码（1 起）。
    #[validate(range(min = 1, message = "页码必须大于0"))]
    pub page: Option<u64>,
    /// 单页条数（1 至 100）。
    #[validate(range(min = 1, max = 100, message = "分页大小必须在1-100之间"))]
    pub page_size: Option<u32>,
}

/// Service 使用的规范化队列查询。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkItemListQuery {
    pub filters: crate::service::work_item::read::WorkspaceFilters,
    pub scope: WorkItemScope,
    pub work_item_types: Vec<WorkItemType>,
    pub statuses: Vec<WorkItemStatus>,
    pub due: Option<WorkItemDueFilter>,
    pub priorities: Vec<WorkItemPriority>,
    pub query: Option<String>,
    pub handler_user_ids: Vec<String>,
    pub sales_order_ids: Vec<String>,
    pub purchase_order_ids: Vec<String>,
    pub counterparty_ids: Vec<String>,
    pub current_work_item_id: Option<String>,
    pub sort_by: &'static str,
    pub sort_ascending: bool,
    pub page: u64,
    pub page_size: u32,
    pub queue_context_id: Option<String>,
    /// 首次查询返回的范围版本；后续页必须原样回传。
    pub scope_version: Option<String>,
}

impl WorkItemListParams {
    // 校验并规范化责任队列查询。
    // 返回不包含客户端责任过滤条件的服务端查询事实。
    //
    // 开放范围与历史状态不兼容、任务类型已退役或不属于所选任务族、优先级不是 1 至 4、时区不是 `Asia/Shanghai`，或处理人与来源订单 ID 为空、过长或超过 100 项时，返回 `Error::ValidationError`。
    pub(crate) fn normalized(&self) -> Result<WorkItemListQuery> {
        let statuses = normalize_statuses(self.scope, self.status)?;
        let work_item_types = normalize_work_item_types(self.family, self.work_item_type)?;
        let priorities = parse_priorities(self.priorities.as_deref())?;
        ensure_supported_query(self)?;
        let (sort_by, sort_ascending) = normalize_sort(self.sort);

        Ok(WorkItemListQuery {
            filters: Default::default(),
            scope: self.scope,
            work_item_types,
            statuses,
            due: self.due,
            priorities,
            query: normalized_text(self.q.as_deref()),
            handler_user_ids: parse_id_list(self.handler_user_ids.as_deref(), "处理人")?,
            sales_order_ids: parse_id_list(self.sales_order_ids.as_deref(), "来源销售单")?,
            purchase_order_ids: parse_id_list(self.purchase_order_ids.as_deref(), "来源采购单")?,
            counterparty_ids: parse_id_list(self.counterparty_ids.as_deref(), "往来单位")?,
            current_work_item_id: normalized_text(self.current_work_item_id.as_deref()),
            sort_by,
            sort_ascending,
            page: page_or_default(self.page),
            page_size: page_size_or_default(self.page_size),
            queue_context_id: normalized_text(self.queue_context_id.as_deref()),
            scope_version: normalized_text(self.scope_version.as_deref()),
        })
    }
}

/// 分页责任队列响应。
#[derive(Debug, Clone, Serialize)]
pub struct WorkItemPageView {
    /// 完整授权候选的可搜索筛选项，不受分页影响。
    pub filter_options: crate::service::work_item::read::SearchOptions,
    /// 当前页任务。
    pub items: Vec<WorkItemView>,
    /// 授权范围内总数。
    pub total: i64,
    /// 当前页码。
    pub page: u64,
    /// 单页条数。
    pub page_size: u32,
    /// 服务端形成的稳定队列上下文。
    pub queue_context_id: String,
    /// 当前完整授权结果及身份授权版本。
    pub scope_version: String,
}

/// 待办统计查询参数。
///
/// 统计与正式列表复用同一责任范围、任务族、类型、时限、关键词、结构化条件和工作时区语义；
/// 所有业务条件只收窄授权结果，不接受分页参数。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct WorkItemStatsParams {
    /// 指标预警所依据的当前责任范围。
    pub scope: WorkItemScope,
    /// 可选任务族。
    pub family: Option<WorkItemFamily>,
    /// 可选固定任务类型。
    pub work_item_type: Option<WorkItemType>,
    /// 可选状态筛选；开放范围只允许 `OPEN`，历史范围允许 `COMPLETED`/`CLOSED`。
    #[serde(default)]
    pub status: Option<WorkItemStatus>,
    /// 可选时限筛选。
    pub due: Option<WorkItemDueFilter>,
    /// 在授权结果内按固定安全摘要字段及往来方名称检索。
    #[serde(default)]
    #[validate(length(max = 128, message = "检索词不能超过128个字符"))]
    pub q: Option<String>,
    /// 可选结构化筛选 JSON，与列表 `filters` 合同一致。
    #[serde(default)]
    pub filters: Option<String>,
    /// 逗号分隔的当前处理人稳定 ID，最多 100 项；只收窄授权结果。
    pub handler_user_ids: Option<String>,
    /// 逗号分隔的来源销售单 ID，最多 100 项；只收窄授权结果。
    pub sales_order_ids: Option<String>,
    /// 逗号分隔的来源采购单 ID，最多 100 项；只收窄授权结果。
    pub purchase_order_ids: Option<String>,
    /// 逗号分隔的往来单位稳定 ID，最多 100 项；只收窄授权结果。
    #[serde(default)]
    #[validate(length(max = 8000, message = "往来单位筛选不能超过8000个字符"))]
    pub counterparty_ids: Option<String>,
    /// IANA 时区；当前版本固定支持 `Asia/Shanghai`。
    pub timezone: Option<String>,
}

impl WorkItemStatsParams {
    // 复用正式队列规范化逻辑形成服务端统计查询。
    // 返回固定第 1 页、每页 100 条、按创建时间倒序，且合并结构化 `filters` 的队列查询。
    //
    // 任务类型已退役或不属于所选任务族、时区不是 `Asia/Shanghai`、`filters` 非法，或筛选 ID 越界时返回 `Error::ValidationError`。
    pub(crate) fn normalized(&self) -> Result<WorkItemListQuery> {
        let mut query = WorkItemListParams {
            scope: self.scope,
            family: self.family,
            work_item_type: self.work_item_type,
            status: self.status,
            due: self.due,
            priorities: None,
            q: self.q.clone(),
            handler_user_ids: self.handler_user_ids.clone(),
            sales_order_ids: self.sales_order_ids.clone(),
            purchase_order_ids: self.purchase_order_ids.clone(),
            counterparty_ids: self.counterparty_ids.clone(),
            sort: Some(WorkItemSort::CreatedDesc),
            queue_context_id: None,
            scope_version: None,
            current_work_item_id: None,
            timezone: self.timezone.clone(),
            page: Some(1),
            page_size: Some(100),
        }
        .normalized()?;
        query.filters = crate::service::work_item::read::WorkspaceFilters::parse(self.filters.as_deref())?;
        query.merge_filters()?;
        query.due = match query.filters.due.as_deref() {
            Some("today") => Some(WorkItemDueFilter::Today),
            Some("overdue") => Some(WorkItemDueFilter::Overdue),
            _ => query.due,
        };
        Ok(query)
    }
}

/// 服务端权限过滤后的任务族数量。
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct WorkItemFamilyCountsView {
    /// 审批与确认任务数。
    pub approval: u64,
    /// 供给与采购任务数。
    pub procurement: u64,
    /// 履约与库存任务数。
    pub fulfillment: u64,
    /// 票款与结算任务数。
    pub finance: u64,
    /// 数据治理与异常任务数。
    pub exception: u64,
}

/// 本人任务按类型汇总的到期指标；两个时限集合允许重叠。
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct WorkItemTypeTiming {
    pub due_today: u64,
    pub overdue: u64,
}

/// 服务端权限过滤后的待办统计。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct WorkItemStatsView {
    /// 已分配给当前用户的开放任务总数。
    pub assigned: u64,
    /// 当前选中责任范围及筛选条件下的匹配任务总数。
    pub total: u64,
    /// 当前选中责任范围内、工作时区今天到期的开放任务数。
    pub due_today: u64,
    /// 当前选中责任范围内、截止时间早于统计时点的开放任务数。
    pub overdue: u64,
    /// 当前选中责任范围内的结果未知与业务异常任务数。
    pub exception: u64,
    /// 当前责任范围内按任务族划分的任务数。
    pub family_counts: WorkItemFamilyCountsView,
    /// 当前责任范围内按固定任务类型汇总；不受列表分页及当前类型选择影响。
    pub work_item_type_counts: HashMap<WorkItemType, u64>,
    /// 与类型计数共用授权扫描和统计时点，不受当前分页影响。
    pub work_item_type_timing: HashMap<WorkItemType, WorkItemTypeTiming>,
    /// 当前责任范围内单据审批任务按 `approval:<document_type>` 键拆分的计数。
    pub approval_document_type_counts: BTreeMap<String, u64>,
    /// 当前责任范围内按工作台 `item_types` 键（`approval:<document_type>` / `task:<WORK_ITEM_TYPE>`）拆分的计数。
    pub item_type_counts: BTreeMap<String, u64>,
    /// 服务端统计时点。
    pub as_of: erp_core::common::time::Instant,
}

fn normalize_work_item_types(
    family: Option<WorkItemFamily>,
    work_item_type: Option<WorkItemType>,
) -> Result<Vec<WorkItemType>> {
    if work_item_type.is_some_and(|value| !WORK_ITEM_TYPES.contains(&value)) {
        return Err(crate::error::messages::work_item::normalize_work_item_types_task_invalid());
    }
    let Some(family) = family else {
        return Ok(work_item_type.map_or_else(|| WORK_ITEM_TYPES.to_vec(), |value| vec![value]));
    };
    if let Some(work_item_type) = work_item_type {
        if family_of(work_item_type) != family {
            return Err(crate::error::messages::work_item::task_invalid());
        }
        return Ok(vec![work_item_type]);
    }
    Ok(family.work_item_types())
}

fn normalize_statuses(scope: WorkItemScope, status: Option<WorkItemStatus>) -> Result<Vec<WorkItemStatus>> {
    match scope {
        WorkItemScope::History => match status {
            None => Ok(vec![WorkItemStatus::Completed, WorkItemStatus::Closed]),
            Some(WorkItemStatus::Completed | WorkItemStatus::Closed) => Ok(vec![status.unwrap()]),
            Some(WorkItemStatus::Open) => Err(crate::error::messages::work_item::handle_query_restricted()),
        },
        _ => match status {
            None | Some(WorkItemStatus::Open) => Ok(vec![WorkItemStatus::Open]),
            Some(_) => Err(crate::error::messages::work_item::work_item_task_restricted()),
        },
    }
}

// 解析逗号分隔的优先级序号。
// 返回按输入顺序对应的 `WorkItemPriority`；空输入返回空向量。`1` 至 `4` 依次为紧急、高、普通、低。
//
// 任一项不是 `1` 至 `4` 时返回 `Error::ValidationError`。
//
// `value`：逗号分隔的原始查询值；空或缺省表示不筛选。
pub(super) fn parse_priorities(value: Option<&str>) -> Result<Vec<WorkItemPriority>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(Vec::new());
    };
    value
        .split(',')
        .map(|part| match part.trim() {
            "1" => Ok(WorkItemPriority::Urgent),
            "2" => Ok(WorkItemPriority::High),
            "3" => Ok(WorkItemPriority::Normal),
            "4" => Ok(WorkItemPriority::Low),
            _ => Err(crate::error::messages::work_item::parse_priorities_invalid()),
        })
        .collect()
}

// 解析逗号分隔的稳定 ID 列表，同字段 OR；只收窄授权结果。
// 返回去重排序后的稳定 ID；空输入返回空集。
//
// 单项为空、超长或总数超过 100 时返回校验错误。
//
// `value`：逗号分隔的原始查询值；`label`：字段中文名，用于错误提示。
fn parse_id_list(value: Option<&str>, label: &str) -> Result<Vec<String>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(Vec::new());
    };

    let mut ids = Vec::new();
    for part in value.split(',') {
        let id = part.trim();
        if id.is_empty() {
            return Err(Error::ValidationError(crate::error::formatting::work_item!(
                id_invalid,
                label = label
            )));
        }
        if id.len() > 128 {
            return Err(Error::ValidationError(crate::error::formatting::work_item!(
                id_len_invalid,
                label = label
            )));
        }
        if !ids.contains(&id.to_string()) {
            ids.push(id.to_string());
        }
    }

    if ids.len() > 100 {
        return Err(Error::ValidationError(crate::error::formatting::work_item!(
            ids_len_invalid,
            label = label
        )));
    }
    ids.sort();
    Ok(ids)
}

fn ensure_supported_query(params: &WorkItemListParams) -> Result<()> {
    let timezone = params.timezone.as_deref().unwrap_or(DEFAULT_TIMEZONE).trim();
    if timezone != DEFAULT_TIMEZONE {
        return Err(crate::error::messages::work_item::task_time_unsupported());
    }
    Ok(())
}

fn normalize_sort(sort: Option<WorkItemSort>) -> (&'static str, bool) {
    match sort.unwrap_or(WorkItemSort::CreatedDesc) {
        WorkItemSort::PriorityDue | WorkItemSort::DueAsc => ("due_at", true),
        WorkItemSort::CreatedDesc => ("created_at", false),
    }
}

impl WorkItemListQuery {
    // 统一结构化条件与旧 URL 条件；两种表达同时存在时取交集。
    // 查询和范围版本使用同一组 ID，空交集不扩大范围。
    //
    // 同一维度两种筛选相互矛盾时拒绝。
    //
    // 字段已经分别完成输入规范化。
    pub(crate) fn merge_filters(&mut self) -> Result<()> {
        for ids in [&self.filters.handlers, &self.filters.sales_orders, &self.filters.purchase_orders] {
            if ids.iter().any(|id| id.len() > 128) {
                return Err(crate::error::messages::work_item::ids_iter_any_invalid());
            }
        }

        for (ids, selected) in [
            (&mut self.handler_user_ids, &mut self.filters.handlers),
            (&mut self.sales_order_ids, &mut self.filters.sales_orders),
            (&mut self.purchase_order_ids, &mut self.filters.purchase_orders),
        ] {
            if ids.is_empty() {
                *ids = selected.clone();
            } else if !selected.is_empty() {
                ids.retain(|id| selected.contains(id));
                if ids.is_empty() {
                    return Err(crate::error::messages::work_item::field_invalid());
                }
            }
            *selected = ids.clone();
        }
        Ok(())
    }
}

#[cfg(test)]
mod id_filter_tests {
    use super::*;
    use crate::service::work_item::read::WorkspaceFilters;
    #[test]
    fn legacy_and_array_filters_share_canonical_ids_and_conflicts_fail_closed() {
        let params: WorkItemListParams = serde_json::from_value(
            serde_json::json!({"scope":"mine", "sales_order_ids":" b, a, b ", "handler_user_ids":"user"}),
        )
        .unwrap();
        let mut query = params.normalized().unwrap();
        query.filters =
            WorkspaceFilters::parse(Some(r#"{"sales_orders":["b","c","b"],"handlers":["user"]}"#)).unwrap();
        query.merge_filters().unwrap();
        assert_eq!(query.sales_order_ids, ["b"]);
        assert_eq!(query.filters.sales_orders, ["b"]);

        query.filters.sales_orders = vec!["other".into()];
        assert!(query.merge_filters().is_err());
    }
    #[test]
    fn stats_and_list_compile_identical_source_and_handler_ids() {
        let value = serde_json::json!({"scope":"mine", "sales_order_ids":"s1,s2", "purchase_order_ids":"p1", "handler_user_ids":"u1,u2"});
        let list = serde_json::from_value::<WorkItemListParams>(value.clone()).unwrap().normalized().unwrap();
        let stats = serde_json::from_value::<WorkItemStatsParams>(value).unwrap().normalized().unwrap();
        assert_eq!(list.handler_user_ids, stats.handler_user_ids);
        assert_eq!(list.sales_order_ids, stats.sales_order_ids);
        assert_eq!(list.purchase_order_ids, stats.purchase_order_ids);
    }
}
