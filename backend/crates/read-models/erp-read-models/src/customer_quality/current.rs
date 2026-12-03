//! 当前负责口径：现任主责客户及其期间订单汇总。
//!
//! 分组只用现任归属（客户当前主责与主责所属组织），永不读取冻结归属快照。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use erp_customer::repository::CustomerAccountFilter;
use erp_customer::repository::scope::authorized_versions;
use erp_customer::{CustomerAccess, CustomerResolvedScope};
use erp_permissions::internal;
use erp_sales::repository::sales_order::scope::SalesReadScope;
use persistence_core::{Executor, Transactional};
use rust_decimal::Decimal;

use super::dto::{
    CurrentQualityQuery, CurrentQualityRow, CurrentQualityView, QualityPeriod, QualityRows, QualityScope,
    QualityTotals,
};
use super::query::{BASIS_LABEL, PERIOD_BASIS};
use super::source::{CustomerFact, QualityOrder, effective_label, load_current_snapshot, load_orders};
use crate::Result;
use crate::sales_center::access::SalesReadContext;

/// 同一快照产生的当前视图与请求问询；版本校验需要原查询。
pub(super) struct CurrentSnapshotOutput {
    pub view: CurrentQualityView,
    pub query: CurrentQualityQuery,
}

impl super::CustomerQualityReadModel {
    // 读取客户质量现任负责报表时，在调用方事务内完成现任授权、业务筛选与事实装载。
    //
    // 调用参数：
    // * `query` - 现任口径筛选；其中的范围版本用于和本次快照比对
    // * `bounds` - 已校验的期间边界
    // * `export` - 为真时不按页截断行
    //
    // 返回当前视图、原查询，以及本次客户与销售范围合成的版本指纹。
    //
    // 失败边界：
    // 授权解析失败、期间订单或候选客户数超过业务上限、包含下级却没有组织、
    // 组织展开或订单与客户事实读取失败时返回错误。查询已带的范围版本与本次快照不一致时返回范围变化错误。
    pub(super) async fn snapshot_current(
        &self,
        query: &CurrentQualityQuery,
        actor: &application_core::AuditActor,
        bounds: super::query::PeriodBounds,
        export: bool,
        executor: &mut dyn Executor,
    ) -> Result<(CurrentSnapshotOutput, String)> {
        let compiled = Arc::new(self.rbac.query(actor, &internal::CUSTOMER_QUALITY_CURRENT, executor).await?);
        let sales_scope = SalesReadScope::from_compiled(compiled.clone(), self.rbac.clone());
        let sales_context = SalesReadContext::from_access(compiled, self.rbac.clone());

        let expanded = expand_requested_orgs(&self.customer_scope, query, executor).await?;
        let order_customer_ids = query.customer_id.clone().map(|id| vec![id]);
        let order_filter = super::source::quality_order_filter(&bounds, order_customer_ids);
        let raw_orders = load_orders(&self.db, order_filter, &sales_scope, executor).await?;
        sales_context.validate(executor).await?;

        let compiled =
            Arc::new(self.rbac.query(actor, &internal::CUSTOMER_QUALITY_CUSTOMERS, executor).await?);
        let customer_context = CustomerResolvedScope {
            user_id: actor.id().into(),
            scope_version: compiled.version(),
            as_of: compiled.as_of(),
            compiled,
        };
        let mut sources = self.current_sources(query, &customer_context, raw_orders, executor).await?;
        self.customer_scope.validate(&customer_context, executor).await?;

        apply_request_filters(&mut sources, query, expanded.as_ref());
        let mut view = project_current(query, sources);
        apply_context(&mut view, &customer_context);

        let expected = combined_version(&customer_context.scope_version, &sales_context.scope_version, &view);
        super::ensure_version(query.scope_version.as_deref(), &expected)?;
        if !export {
            view.rows.items = page_items(view.rows.items, query);
        }
        Ok((CurrentSnapshotOutput { view, query: query.clone() }, expected))
    }

    // 处理客户质量现任负责报表时，仅读取期间订单关联客户及显式客户，并保留无订单客户的授权检查。
    async fn current_sources(
        &self,
        query: &CurrentQualityQuery,
        customer: &CustomerResolvedScope,
        mut orders: Vec<QualityOrder>,
        executor: &mut dyn Executor,
    ) -> Result<super::source::CurrentSnapshot> {
        let mut candidates = orders.iter().map(|order| order.customer_id.clone()).collect::<BTreeSet<_>>();
        candidates.extend(query.customer_id.iter().cloned());
        let filter = CustomerAccountFilter {
            customer_ids: Some(candidates.into_iter().collect()),
            ..Default::default()
        };

        let authorized: Vec<String> =
            authorized_versions(&self.db, &filter, customer, &self.customer_scope, executor)
                .await?
                .into_iter()
                .map(|customer| customer.id)
                .collect();

        let allowed: BTreeSet<_> = authorized.iter().cloned().collect();
        orders.retain(|order| allowed.contains(&order.customer_id));
        load_current_snapshot(&self.db, authorized, orders, executor).await
    }

    // 交付客户质量现任负责报表结果前，在新的读取事务内重验账号、组织、协作及业务责任集合，防止返回旧宽范围文件。
    //
    // 调用参数：
    // * `query` - 与快照相同的现任筛选
    // * `expected` - 快照事务返回的版本指纹
    //
    // 重算版本与 `expected` 一致时无返回值。
    //
    // 重验事务内的授权、筛选、组织展开或事实读取失败时返回错误。重算版本与 `expected` 不一致时返回范围变化错误。
    pub(super) async fn recheck_current(
        &self,
        query: &CurrentQualityQuery,
        actor: &application_core::AuditActor,
        expected: &str,
    ) -> Result<()> {
        let this = self.clone();
        let query = query.clone();
        let actor = actor.clone();
        let current = self
            .db
            .client()
            .clone()
            .with_transaction(move |executor| {
                let this = this.clone();
                let query = query.clone();
                let actor = actor.clone();
                Box::pin(async move {
                    let bounds = query.validate()?;
                    let (_, version) = this.snapshot_current(&query, &actor, bounds, true, executor).await?;
                    Ok::<_, crate::Error>(version)
                })
            })
            .await?;
        super::ensure_version(Some(expected), &current)
    }
}

// 准备客户质量现任负责报表候选时，请求组织展开为启用节点；未知组织拒绝，不得忽略后查询全部。
async fn expand_requested_orgs(
    port: &CustomerAccess,
    query: &CurrentQualityQuery,
    executor: &mut dyn Executor,
) -> Result<Option<BTreeSet<String>>> {
    let Some(org_ids) = &query.org_unit_ids else {
        if query.include_descendants == Some(true) {
            return Err(crate::Error::organization_required_for_descendants());
        }
        return Ok(None);
    };
    if query.include_descendants == Some(true) && org_ids.as_slice().is_empty() {
        return Err(crate::Error::organization_required_for_descendants());
    }
    let expanded = port
        .organization()
        .expand_org_units(org_ids.as_slice(), query.include_descendants.unwrap_or(false), executor)
        .await
        .map_err(crate::Error::from)?;
    Ok(Some(expanded))
}

// 组装客户质量现任负责报表时，现任负责人、组织、分组与关键词在同一快照内求交；只看现任归属。
fn apply_request_filters(
    sources: &mut super::source::CurrentSnapshot,
    query: &CurrentQualityQuery,
    expanded: Option<&BTreeSet<String>>,
) {
    filter_current_owners(sources, query, expanded);
    if let Some(requested) = &query.customer_id {
        sources.customers.retain(|c| &c.id == requested);
    }
    if let Some(q) = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        let lower = q.to_lowercase();
        let order_hit = sources
            .orders
            .iter()
            .filter(|o| o.order_no.to_lowercase().contains(&lower))
            .map(|o| o.customer_id.clone())
            .collect::<BTreeSet<_>>();
        sources.customers.retain(|c| {
            c.customer_no.to_lowercase().contains(&lower)
                || c.name.to_lowercase().contains(&lower)
                || order_hit.contains(&c.id)
        });
    }

    let kept = sources.customers.iter().map(|c| c.id.clone()).collect::<BTreeSet<_>>();
    sources.orders.retain(|o| kept.contains(&o.customer_id));
}

// 应用客户质量现任负责报表筛选时，人员、组织和下钻条件同时匹配单据责任；客户名单只保留沉默客户。
fn matches_current_owner(
    user: &str,
    org: Option<&str>,
    query: &CurrentQualityQuery,
    expanded: Option<&BTreeSet<String>>,
) -> bool {
    query.owner_user_ids.as_ref().is_none_or(|ids| ids.as_slice().iter().any(|id| id == user))
        && expanded.is_none_or(|orgs| org.is_some_and(|id| orgs.contains(id)))
        && query.owner_group.as_deref().is_none_or(|group| match group.split_once(':') {
            Some(("user", id)) => user == id,
            Some(("org", id)) => org.unwrap_or_default() == id,
            _ => false,
        })
}

fn filter_current_owners(
    sources: &mut super::source::CurrentSnapshot,
    query: &CurrentQualityQuery,
    expanded: Option<&BTreeSet<String>>,
) {
    sources.orders.retain(|order| {
        matches_current_owner(&order.sales_owner_user_id, Some(&order.business_org_unit_id), query, expanded)
    });
    sources.customers.retain(|customer| {
        sources.orders.iter().any(|order| order.customer_id == customer.id)
            || customer
                .owners
                .iter()
                .any(|(user, org)| matches_current_owner(user, org.as_deref(), query, expanded))
            || (customer.owners.is_empty() && matches_current_owner("", None, query, expanded))
    });
    for customer in &mut sources.customers {
        customer.owners.retain(|(user, org)| matches_current_owner(user, org.as_deref(), query, expanded));
    }
}

// 生成客户质量现任负责报表视图时，同一快照内投影汇总、分组与排序；排序分页最后执行。
fn project_current(
    query: &CurrentQualityQuery,
    sources: super::source::CurrentSnapshot,
) -> CurrentQualityView {
    let has_period_orders = !sources.orders.is_empty() || !sources.customers.is_empty();
    let orders_by_customer = group_orders_by_customer(&sources.orders);
    let mut rows = Vec::new();
    for customer in &sources.customers {
        let orders = orders_by_customer.get(&customer.id).map(Vec::as_slice).unwrap_or(&[]);
        rows.extend(current_customer_rows(customer, orders, &sources, &query.dimension));
    }

    let grouped = group_current_rows(rows, &query.dimension, &sources);
    let totals = totals_for(&grouped);
    let mut view = assemble_current(query, grouped, totals);
    if view.rows.total == 0 {
        view.empty_reason = Some(if has_period_orders { "filtered_empty" } else { "no_data" }.into());
    }
    view
}

// 依据单据负责销售和业务组织分摊客户业务；客户明细总额只计算一次。
fn current_customer_rows(
    customer: &CustomerFact,
    orders: &[&QualityOrder],
    sources: &super::source::CurrentSnapshot,
    dimension: &str,
) -> Vec<CurrentQualityRow> {
    let groups = customer_order_groups(customer, orders, dimension);
    groups
        .into_iter()
        .map(|((user, org), orders)| {
            let (count, gross, unpriced, first, latest) = summarize_orders(&orders, &sources.revision_gross);
            CurrentQualityRow::new(
                format!(
                    "customer:{}:{}:{}",
                    customer.id,
                    user.as_deref().unwrap_or(""),
                    org.as_deref().unwrap_or("")
                ),
                "customer".into(),
                money(gross),
            )
            .with_customer(
                Some(customer.id.clone()),
                Some(customer.customer_no.clone()),
                Some(customer.name.clone()),
            )
            .with_ownership(
                user.clone(),
                user.as_ref().and_then(|id| sources.account_names.get(id).cloned()),
                org.clone(),
                org.as_ref().and_then(|id| sources.org_names.get(id).cloned()),
            )
            .with_counts(count, unpriced)
            .with_effective_range(
                first.and_then(|at| effective_label(Some(at))),
                latest.and_then(|at| effective_label(Some(at))),
            )
        })
        .collect()
}

type CurrentOwnerKey = (Option<String>, Option<String>);

fn customer_order_groups<'a>(
    customer: &CustomerFact,
    orders: &[&'a QualityOrder],
    dimension: &str,
) -> BTreeMap<CurrentOwnerKey, Vec<&'a QualityOrder>> {
    let mut groups: BTreeMap<CurrentOwnerKey, Vec<&QualityOrder>> = BTreeMap::new();
    if dimension == "customer" {
        let owners = orders.iter().map(|order| order.sales_owner_user_id.clone()).collect::<BTreeSet<_>>();
        let orgs = orders.iter().map(|order| order.business_org_unit_id.clone()).collect::<BTreeSet<_>>();
        let user = if orders.is_empty() {
            customer.owner_user_id.clone()
        } else if owners.len() == 1 {
            owners.into_iter().next()
        } else {
            None
        };
        let org = if orders.is_empty() {
            customer.owner_org_unit_id.clone()
        } else if orgs.len() == 1 {
            orgs.into_iter().next()
        } else {
            None
        };
        groups.insert((user, org), orders.to_vec());
    } else {
        for order in orders {
            groups
                .entry((Some(order.sales_owner_user_id.clone()), Some(order.business_org_unit_id.clone())))
                .or_default()
                .push(order);
        }

        if orders.is_empty() {
            for (user, org) in &customer.owners {
                groups.entry((Some(user.clone()), org.clone())).or_default();
            }
            if groups.is_empty() {
                groups.insert((None, None), Vec::new());
            }
        }
    }
    groups
}

// 依据客户聚合订单引用；同一订单只归属其当前客户一次。
fn group_orders_by_customer(orders: &[QualityOrder]) -> BTreeMap<String, Vec<&QualityOrder>> {
    let mut map: BTreeMap<String, Vec<&QualityOrder>> = BTreeMap::new();
    for order in orders {
        map.entry(order.customer_id.clone()).or_default().push(order);
    }
    map
}

// 汇总客户质量现任负责报表时，汇总订单数、含税总额与缺版本数；缺版本不写作零。
fn summarize_orders(
    orders: &[&QualityOrder],
    gross: &BTreeMap<String, Decimal>,
) -> (usize, Decimal, usize, Option<i64>, Option<i64>) {
    let mut total = Decimal::ZERO;
    let mut unpriced = 0;
    let mut first = None;
    let mut latest = None;
    for order in orders {
        match order.current_revision_id.as_ref().and_then(|id| gross.get(id)) {
            Some(amount) => {
                total = total.checked_add(*amount).unwrap_or(Decimal::MAX);
            },
            None => unpriced += 1,
        }
        if let Some(at) = order.effective_at {
            first = Some(first.map_or(at, |v: i64| v.min(at)));
            latest = Some(latest.map_or(at, |v: i64| v.max(at)));
        }
    }
    (orders.len(), total, unpriced, first, latest)
}

// 汇总客户质量现任负责报表时，现任分组：客户行、负责人分组、组织分组三者互斥，永不混排。
fn group_current_rows(
    rows: Vec<CurrentQualityRow>,
    dimension: &str,
    sources: &super::source::CurrentSnapshot,
) -> Vec<CurrentQualityRow> {
    if dimension == "customer" {
        return rows;
    }
    let mut groups: BTreeMap<String, Vec<CurrentQualityRow>> = BTreeMap::new();
    for row in rows {
        let key = match dimension {
            "owner_user" => row.owner_user_id.clone().unwrap_or_default(),
            _ => row.owner_org_unit_id.clone().unwrap_or_default(),
        };
        groups.entry(key).or_default().push(row);
    }

    groups
        .into_iter()
        .map(|(key, values)| {
            let (order_count, gross, unpriced, customer_count) = aggregate_group(&values);
            let (label, user_name, org_name) = group_labels(dimension, &key, &values, sources);
            CurrentQualityRow::new(
                format!("{dimension}:{key}"),
                if dimension == "owner_user" { "owner_user".into() } else { "owner_org".into() },
                money(gross),
            )
            .with_group(Some(key.clone()), Some(label), Some(customer_count))
            .with_ownership(
                (dimension == "owner_user" && !key.is_empty()).then(|| key.clone()),
                user_name,
                (dimension == "owner_org" && !key.is_empty()).then(|| key.clone()),
                org_name,
            )
            .with_counts(order_count, unpriced)
            .with_effective_range(
                values.iter().filter_map(|r| r.first_effective_at.clone()).min(),
                values.iter().filter_map(|r| r.latest_effective_at.clone()).max(),
            )
        })
        .collect()
}

// 处理客户质量现任负责报表时，分组汇总只累计一次；缺版本数按行累加。
fn aggregate_group(rows: &[CurrentQualityRow]) -> (usize, Decimal, usize, usize) {
    let mut orders = 0;
    let mut gross = Decimal::ZERO;
    let mut unpriced = 0;
    for row in rows {
        orders += row.order_count;
        unpriced += row.unpriced_count;
        if let Ok(amount) = row.gross_total.parse::<Decimal>() {
            gross = gross.checked_add(amount).unwrap_or(Decimal::MAX);
        }
    }
    (
        orders,
        gross,
        unpriced,
        rows.iter().filter_map(|row| row.customer_id.as_ref()).collect::<BTreeSet<_>>().len(),
    )
}

// 汇总客户质量现任负责报表时，分组标签只用现任名称；未知分组单列，不用其他分组回填。
fn group_labels(
    dimension: &str,
    key: &str,
    values: &[CurrentQualityRow],
    sources: &super::source::CurrentSnapshot,
) -> (String, Option<String>, Option<String>) {
    if key.is_empty() {
        return ("未知归属".into(), None, None);
    }
    if dimension == "owner_user" {
        let name = sources.account_names.get(key).cloned().unwrap_or_else(|| {
            values.iter().filter_map(|r| r.owner_user_name.clone()).next().unwrap_or_default()
        });
        let label = if name.is_empty() { key.into() } else { format!("{name} · {key}") };
        return (label, Some(name), None);
    }
    let name = sources.org_names.get(key).cloned().unwrap_or_else(|| {
        values.iter().filter_map(|r| r.owner_org_unit_name.clone()).next().unwrap_or_default()
    });
    let label = if name.is_empty() { key.into() } else { format!("{name} · {key}") };
    (label, None, Some(name))
}

// 计算客户质量现任负责报表金额时，全量汇总不依赖当前分页；缺版本订单不计入总额但保留计数。
fn totals_for(rows: &[CurrentQualityRow]) -> QualityTotals {
    let mut orders = 0;
    let mut gross = Decimal::ZERO;
    let mut unpriced = 0;
    for row in rows {
        orders += row.order_count;
        unpriced += row.unpriced_count;
        if let Ok(amount) = row.gross_total.parse::<Decimal>() {
            gross = gross.checked_add(amount).unwrap_or(Decimal::MAX);
        }
    }
    QualityTotals {
        object_count: rows.len(),
        order_count: orders,
        gross_total: money(gross),
        unpriced_count: unpriced,
    }
}

// 处理客户质量现任负责报表时，金额保留分，服务端已完成舍入。
fn money(value: Decimal) -> String {
    format!("{value:.2}")
}

// 处理客户质量现任负责报表时，排序分页最后执行；导出保留全部匹配行。
fn page_items(mut items: Vec<CurrentQualityRow>, query: &CurrentQualityQuery) -> Vec<CurrentQualityRow> {
    items.sort_by(|a, b| compare_current(a, b, &query.sort));
    items.into_iter().skip((query.page - 1) * query.page_size).take(query.page_size).collect()
}

// 排列客户质量现任负责报表结果时，页内顺序与导出一致，同值按稳定键排序。
fn compare_current(a: &CurrentQualityRow, b: &CurrentQualityRow, sort: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (field, direction) = sort.split_once(':').unwrap_or(("orderCount", "desc"));
    let ordering = match field {
        "customerNo" => a.customer_no.cmp(&b.customer_no),
        "label" => a.label.cmp(&b.label),
        "customerCount" => a.customer_count.cmp(&b.customer_count),
        "grossTotal" => numeric(&a.gross_total).cmp(&numeric(&b.gross_total)),
        _ => a.order_count.cmp(&b.order_count),
    };
    let ordering = if direction == "desc" { ordering.reverse() } else { ordering };
    if ordering == Ordering::Equal {
        return a.row_id.cmp(&b.row_id);
    }
    ordering
}

// 处理客户质量现任负责报表时，字符串金额排序使用 Decimal，禁止按字典序排列负数和大金额。
fn numeric(value: &str) -> Decimal {
    value.parse::<Decimal>().unwrap_or(Decimal::ZERO)
}

// 生成客户质量现任负责报表视图时，页面主合同只装配各独立投影，金额与字段来源不在 HTTP 层重算。
fn assemble_current(
    query: &CurrentQualityQuery,
    rows: Vec<CurrentQualityRow>,
    totals: QualityTotals,
) -> CurrentQualityView {
    let total = rows.len();
    CurrentQualityView {
        empty_reason: None,
        scope_summary: "当前负责客户".into(),
        as_of: String::new(),
        scope_version: String::new(),
        scope: QualityScope::new("authorized".into(), "当前负责客户".into(), String::new()),
        period: QualityPeriod {
            from: query.from.clone(),
            to: query.to.clone(),
            basis: PERIOD_BASIS.into(),
            basis_label: BASIS_LABEL.into(),
            timezone: "Asia/Shanghai".into(),
        },
        ownership_basis: "sales_order_current_responsibility".into(),
        totals,
        rows: QualityRows { dimension: query.dimension.clone(), items: rows, total },
        filter_summary: current_filter_summary(query),
        can_export: true,
    }
}

// 应用客户质量现任负责报表筛选时，导出必须保留所有已应用筛选，内部身份只作为精确筛选追溯值。
fn current_filter_summary(query: &CurrentQualityQuery) -> String {
    let mut parts =
        vec![format!("{} 至 {}", query.from, query.to), BASIS_LABEL.into(), "口径：当前负责客户".into()];
    if let Some(ids) = &query.owner_user_ids {
        parts.push(format!("现任负责人：{}", ids.as_slice().join("、")));
    }
    if let Some(ids) = &query.org_unit_ids {
        parts.push(format!("现任组织：{}", ids.as_slice().join("、")));
    }
    if let Some(id) = &query.customer_id {
        parts.push(format!("客户：{id}"));
    }
    if let Some(group) = &query.owner_group {
        parts.push(format!("现任分组下钻：{group}"));
    }
    if let Some(q) = &query.q {
        parts.push(format!("搜索：{q}"));
    }
    parts.join("；")
}

// 组装客户质量现任负责报表时，授权时点与版本随响应返回；不暴露完整角色证明或人员集合。
fn apply_context(view: &mut CurrentQualityView, customer: &CustomerResolvedScope) {
    view.as_of = customer.as_of.as_utc().to_rfc3339();
}

// 分页前绑定完整行，金额、名称或责任变化可能改变下一页的内容及排序。
fn combined_version(customer_version: &str, sales_version: &str, view: &CurrentQualityView) -> String {
    use std::hash::{Hash, Hasher};
    let mut fingerprint = std::collections::hash_map::DefaultHasher::new();
    let mut rows: Vec<_> = view.rows.items.iter().collect();
    rows.sort_unstable_by_key(|row| &row.row_id);
    rows.hash(&mut fingerprint);
    view.totals.order_count.hash(&mut fingerprint);
    format!("{customer_version}:{sales_version}:{:x}", fingerprint.finish())
}

#[cfg(test)]
mod shared_sales_tests {
    use super::super::source::CurrentSnapshot;
    use super::*;

    fn snapshot() -> CurrentSnapshot {
        let orders = [("a", "sales-a", "org-a"), ("b", "sales-b", "org-b"), ("c", "sales-a", "org-a")]
            .into_iter()
            .map(|(id, owner, org)| QualityOrder {
                id: id.into(),
                order_no: id.into(),
                version: 1,
                customer_id: "customer".into(),
                sales_owner_user_id: owner.into(),
                business_org_unit_id: org.into(),
                current_revision_id: Some(id.into()),
                effective_at: Some(1),
                attribution: None,
            })
            .collect();
        CurrentSnapshot {
            customers: vec![CustomerFact {
                id: "customer".into(),
                customer_no: "KH-1".into(),
                name: "共用客户".into(),
                owner_user_id: None,
                owner_org_unit_id: None,
                owners: vec![
                    ("sales-a".into(), Some("org-a".into())),
                    ("sales-b".into(), Some("org-b".into())),
                ],
            }],
            orders,
            revision_gross: BTreeMap::from([
                ("a".into(), Decimal::from(10)),
                ("b".into(), Decimal::from(20)),
                ("c".into(), Decimal::from(5)),
            ]),
            org_names: BTreeMap::new(),
            account_names: BTreeMap::new(),
        }
    }

    fn query(dimension: &str) -> CurrentQualityQuery {
        CurrentQualityQuery {
            dimension: dimension.into(),
            page: 1,
            page_size: 20,
            sort: "grossTotal:desc".into(),
            ..Default::default()
        }
    }

    #[test]
    fn customer_is_counted_once_and_business_amounts_follow_each_sales_owner() {
        let customer = project_current(&query("customer"), snapshot());
        assert_eq!(customer.rows.total, 1);
        assert_eq!(customer.totals.order_count, 3);
        assert_eq!(customer.totals.gross_total, "35.00");
        assert!(customer.rows.items[0].owner_user_id.is_none());

        let grouped = project_current(&query("owner_user"), snapshot());
        assert_eq!(grouped.rows.total, 2);
        assert_eq!(grouped.totals.gross_total, "35.00");
        let sales_a =
            grouped.rows.items.iter().find(|row| row.owner_user_id.as_deref() == Some("sales-a")).unwrap();
        assert_eq!(sales_a.order_count, 2);
        assert_eq!(sales_a.gross_total, "15.00");
    }

    #[test]
    fn selecting_sales_owner_filters_orders_even_when_customer_is_shared() {
        let mut sources = snapshot();
        let mut selected = query("customer");
        selected.owner_user_ids = Some(serde_json::from_str("\"sales-a\"").unwrap());
        apply_request_filters(&mut sources, &selected, None);
        let view = project_current(&selected, sources);
        assert_eq!(view.totals.order_count, 2);
        assert_eq!(view.totals.gross_total, "15.00");
        assert_eq!(view.rows.items[0].owner_user_id.as_deref(), Some("sales-a"));
    }

    #[test]
    fn rejects_paging_after_an_amount_change_reorders_the_same_rows() {
        let mut query = query("owner_user");
        query.page_size = 1;
        let mut before = project_current(&query, snapshot());
        let mut changed = snapshot();
        changed.revision_gross.insert("b".into(), Decimal::from(12));
        let after = project_current(&query, changed);

        assert_eq!(before.totals.order_count, after.totals.order_count);
        assert_eq!(
            before.rows.items.iter().map(|row| &row.row_id).collect::<Vec<_>>(),
            after.rows.items.iter().map(|row| &row.row_id).collect::<Vec<_>>()
        );
        let version = combined_version("customer-scope", "sales-scope", &before);
        before.rows.items.reverse();
        assert_eq!(version, combined_version("customer-scope", "sales-scope", &before));
        let changed_version = combined_version("customer-scope", "sales-scope", &after);
        assert!(super::super::ensure_version(Some(&version), &changed_version).is_err());

        let first_page = page_items(before.rows.items, &query);
        query.page = 2;
        let changed_second_page = page_items(after.rows.items, &query);
        assert_eq!(first_page[0].row_id, changed_second_page[0].row_id);
    }
}
