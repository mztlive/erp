//! 统一供给覆盖变化后的供给分配任务范围校验与生命周期同步。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_core::ids::{SalesOrderId, WorkItemId};
use erp_core::money::Quantity;
use erp_identity::AuthorizationService;
use erp_procurement::entity::purchase_order::SalesProcurementCoverage;
use erp_query_error::Error as ReadModelError;
use erp_read_purchase::purchase_center::require_creation_task;
use erp_read_purchase::purchase_center::source_impact::{
    load_purchase_source_state, load_sales_procurement_coverage,
};
use erp_sales::entity::sales_order::{CloseStatus, SalesOrder};
use erp_sales::repository::SalesOrderExt;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::{WorkItem, WorkItemStatus, WorkItemType};
use erp_workflow::ports::FinanceResponsibilityPort;
use erp_workflow::repository::prelude::*;
use id_generator::next_id;
use persistence_core::Executor;
use rust_decimal::Decimal;

use super::source_update_sync::SourceUpdateSync;
use crate::{Error, Result};

// 加载当前账号可执行的开放供给分配任务。
//
// `work_item_id` 为客户端从采购创建依据取得的任务 ID；`sales_order_id` 为本次采购依据所属销售单；`rbac` 为当前身份授权源。
//
// 返回业务对象、任务类型、开放状态、责任人和冻结行范围均匹配的任务。任务不存在、不是当前账号开放任务、销售单不匹配、责任范围缺失或仓储失败时返回错误。
//
// 采购创建权限不能只依赖页面筛选；事务内必须重新读取任务事实并校验具体责任行。
pub(super) async fn load_owned_open_procurement_task(
    db: &mongodb::Database,
    rbac: &Arc<AuthorizationService>,
    work_item_id: &str,
    sales_order_id: &SalesOrderId,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<WorkItem> {
    let item =
        db.work_items().find_by_id(work_item_id, executor).await?.ok_or_else(procurement_task_not_found)?;
    require_creation_task(db, rbac, actor, &item, executor).await.map_err(|error| match error {
        ReadModelError::Forbidden(_) => procurement_task_not_found(),
        other => other.into(),
    })?;
    validate_procurement_task_access(&item, sales_order_id)?;
    Ok(item)
}

// 在 identity 已证明当前分配后校验任务来源、开放状态与冻结范围。
//
// `item` 为已按客户端任务 ID 读取的持久化任务；`sales_order_id` 为本次采购依据所属销售单。
//
// 任务属于目标销售单且仍可处理时返回 `Ok(())`。错单或已关闭任务返回未找到；已完成任务及冻结范围损坏时返回冲突。
//
// 调用前必须由 identity 证明分配资格，不得将本函数作为权限入口。
fn validate_procurement_task_access(item: &WorkItem, sales_order_id: &SalesOrderId) -> Result<()> {
    if item.work_item_type != WorkItemType::ProcurementOrderCreation
        || item.business_object_type != "sales_order"
        || item.business_object_id != sales_order_id.to_string()
    {
        return Err(procurement_task_not_found());
    }
    if item.status == WorkItemStatus::Completed {
        return Err(procurement_quantity_changed());
    }
    if item.status != WorkItemStatus::Open {
        return Err(procurement_task_not_found());
    }
    if !item.is_open_procurement_task() {
        return Err(Error::ConflictError(
            crate::errors::messages::procure_to_pay::WORK_ITEM_PROCUREMENT_NOT_FOUND.to_string(),
        ));
    }
    Ok(())
}

/// 按销售单当前统一供给覆盖同步全部供给分配任务与采购依据更新。
///
/// `sales_order_id` 为采购覆盖发生变化的来源销售单；`executor` 为与采购写入共用的数据访问执行器；写链路必须传入同一事务会话。
///
/// 开放任务摘要、自动完成和释放后新任务均同步成功时返回 `Ok(())`。销售单、采购覆盖、任务范围、依据更新记录或仓储写入不一致时返回错误。
///
/// 开放任务归零后进入不可逆终态；历史终态范围重新出现剩余量时创建新任务，不重开旧任务。
pub async fn sync_procurement_tasks_for_sales_order(
    db: &mongodb::Database,
    responsibility: &dyn FinanceResponsibilityPort,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<()> {
    sync_sales_order_supply(db, responsibility, sales_order_id, None, executor).await
}

/// 在退货过账事务内按净需求和净供给同步原供给分配待办。
///
/// 退货使用独立处置流程，只刷新供给分配任务。销售单已关闭时归零任务剩余量。
pub async fn sync_procurement_coverage_after_return(
    db: &mongodb::Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<()> {
    let order = load_sales_order(db, sales_order_id, executor).await?;
    let revision_id = order.current_revision_id().ok_or_else(|| {
        Error::BusinessLogicError(
            crate::errors::messages::procure_to_pay::SALES_ORDER_CURRENT_REVISION_MISSING.into(),
        )
    })?;
    let remaining = if order.close_status == CloseStatus::Closed {
        HashMap::new()
    } else {
        remaining_by_line(
            &load_sales_procurement_coverage(
                &crate::coverage::DatabaseCoverageSource::new(db),
                &order,
                executor,
            )
            .await?,
        )
    };
    sync_coverage_tasks(db, &order, revision_id, &remaining, executor).await
}

/// 销售变更生效后同步供给分配任务与采购依据更新，新受影响采购记录触发的变更单。
///
/// `sales_order_id` 为已生效变更的来源销售单；`sales_change_order_id` 为生效的销售变更单；`executor` 为销售变更生效事务执行器。
///
/// 同步成功时返回 `Ok(())`。销售单、采购覆盖、任务、依据更新记录或仓储写入不一致时返回错误。
pub async fn sync_procurement_after_sales_change(
    db: &mongodb::Database,
    responsibility: &dyn FinanceResponsibilityPort,
    sales_order_id: &SalesOrderId,
    sales_change_order_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    sync_sales_order_supply(db, responsibility, sales_order_id, Some(sales_change_order_id), executor).await
}

// 采购状态变化但供给覆盖不变时，只对账采购依据更新记录与待办。
//
// `sales_order_id` 为采购的来源销售单；`executor` 为与采购写入共用的数据访问执行器。对账成功时返回 `Ok(())`。
//
// 销售单、采购覆盖、依据更新记录或仓储写入不一致时返回错误。
//
// 草稿重新提交审批后，等待提交的依据更新记录才处理完成并关闭待办。
pub(crate) async fn sync_purchase_source_updates(
    db: &mongodb::Database,
    responsibility: &dyn FinanceResponsibilityPort,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<()> {
    let order = load_sales_order(db, sales_order_id, executor).await?;
    let state =
        load_purchase_source_state(&crate::coverage::DatabaseCoverageSource::new(db), &order, executor)
            .await?;
    SourceUpdateSync { db, responsibility, order: &order, state: &state, trigger: None, now: Instant::now() }
        .run(executor)
        .await
}

// 同步采购责任前沿用调用方执行器读取真实来源销售单；缺失返回 `NotFound`。
async fn load_sales_order(
    db: &mongodb::Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<SalesOrder> {
    db.sales_orders().find_by_id(sales_order_id, executor).await?.ok_or_else(|| {
        Error::NotFound(crate::errors::messages::procure_to_pay::SOURCE_SALES_ORDER_NOT_FOUND.to_string())
    })
}

// 以同一批事实同步供给分配任务和采购依据更新记录。
async fn sync_sales_order_supply(
    db: &mongodb::Database,
    responsibility: &dyn FinanceResponsibilityPort,
    sales_order_id: &SalesOrderId,
    trigger: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let order = load_sales_order(db, sales_order_id, executor).await?;
    let state =
        load_purchase_source_state(&crate::coverage::DatabaseCoverageSource::new(db), &order, executor)
            .await?;

    sync_coverage_tasks(
        db,
        &order,
        &state.coverage.revision.base.id,
        &remaining_by_line(&state.coverage),
        executor,
    )
    .await?;

    SourceUpdateSync { db, responsibility, order: &order, state: &state, trigger, now: Instant::now() }
        .run(executor)
        .await
}

fn remaining_by_line(coverage: &SalesProcurementCoverage) -> HashMap<String, Quantity> {
    coverage
        .lines
        .iter()
        .map(|line| (line.revision_line.sales_order_line_id.to_string(), line.summary.remaining_quantity))
        .collect()
}

async fn sync_coverage_tasks(
    db: &mongodb::Database,
    order: &SalesOrder,
    revision_id: &str,
    remaining: &HashMap<String, Quantity>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let tasks =
        db.work_items().list_procurement_by_sales_order_newest_first(&order.base.id, executor).await?;
    synchronize_tasks(db, order, revision_id, remaining, tasks, executor).await
}

// 根据同一销售单的当前剩余量更新任务并补建释放任务。
//
// `order` 为来源销售单；`subject_version` 为当前销售修订 ID；`remaining_by_line` 为稳定销售行到当前剩余数量的映射；`tasks` 为该销售单全部供给分配任务，
// 按更新时间倒序。同步完成返回 `Ok(())`。任务责任键、范围、负责人或仓储写入不一致时返回错误。
async fn synchronize_tasks(
    db: &mongodb::Database,
    order: &SalesOrder,
    subject_version: &str,
    remaining_by_line: &HashMap<String, Quantity>,
    tasks: Vec<WorkItem>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut open_keys = HashSet::new();
    let mut terminal_candidates = Vec::new();
    for mut task in tasks {
        let key = task
            .responsibility_key()
            .ok_or_else(|| {
                Error::ConflictError(
                    crate::errors::messages::procure_to_pay::WORK_ITEM_SCOPE_CONFLICT.to_string(),
                )
            })?
            .to_string();
        let remaining = remaining_for_scope(task.responsibility_scope_ids(), remaining_by_line)?;
        if task.status == WorkItemStatus::Open {
            if !open_keys.insert(key) {
                return Err(Error::ConflictError(
                    crate::errors::messages::procure_to_pay::SCOPE_WORK_ITEM_CONFLICT.to_string(),
                ));
            }
            if remaining.to_decimal().is_zero() {
                task.complete_when_requirement_satisfied(Instant::now()).map_err(Error::Logic)?;
                db.work_items().update(&mut task, executor).await?;
            } else {
                let impact =
                    procurement_impact_summary(order, task.responsibility_scope_ids().len(), remaining);
                if task.impact_summary.as_deref() != Some(impact.as_str()) {
                    task.update_impact_summary(Some(impact)).map_err(Error::Logic)?;
                    db.work_items().update(&mut task, executor).await?;
                }
            }
        } else if !remaining.to_decimal().is_zero() && remaining.to_decimal().is_sign_positive() {
            terminal_candidates.push((key, task, remaining));
        }
    }

    for (key, task, remaining) in terminal_candidates {
        if open_keys.contains(&key) {
            continue;
        }
        let impact = procurement_impact_summary(order, task.responsibility_scope_ids().len(), remaining);
        let new_task = task
            .successor_for_released_requirement(
                WorkItemId::new(next_id()),
                subject_version.to_string(),
                Some(impact),
            )
            .map_err(Error::Logic)?;
        db.work_items().create(&new_task, executor).await?;
        open_keys.insert(key);
    }
    Ok(())
}

// 汇总冻结责任范围内的当前剩余数量。
//
// `scope_ids` 为任务冻结的稳定销售行 ID；`remaining_by_line` 为当前销售版本逐行剩余数量。
//
// 返回范围内仍存在销售行的剩余数量之和；当前版本已移除的行按零处理。责任范围为空或数量汇总无法构造为领域数量时返回错误。
fn remaining_for_scope(
    scope_ids: &[String],
    remaining_by_line: &HashMap<String, Quantity>,
) -> Result<Quantity> {
    if scope_ids.is_empty() {
        return Err(Error::ConflictError(
            crate::errors::messages::procure_to_pay::TASK_SCOPE_EMPTY.to_string(),
        ));
    }
    let total = scope_ids.iter().fold(Decimal::ZERO, |sum, line_id| {
        sum + remaining_by_line.get(line_id).copied().map(Quantity::to_decimal).unwrap_or(Decimal::ZERO)
    });
    Quantity::try_from(total).map_err(Error::Logic)
}

// 生成供给分配任务当前影响摘要。
//
// `order` 为来源销售单；`line_count` 为冻结责任行数；`remaining` 为当前责任范围剩余数量。
//
// 返回包含销售单号、责任行数和剩余数量的稳定中文摘要。
fn procurement_impact_summary(order: &SalesOrder, line_count: usize, remaining: Quantity) -> String {
    format!("销售单 {} 的 {line_count} 行待分配供给，剩余数量 {remaining}", order.order_no)
}

// 将并发采购消耗剩余量表达为 HTTP 409 对应的冲突，提示调用方刷新后重试。
fn procurement_quantity_changed() -> Error {
    Error::ConflictError(crate::errors::messages::procure_to_pay::QUANTITY_UPDATE_CONFLICT.to_string())
}

// 对不存在和无权访问的采购任务统一使用 `NotFound`，保护他人任务的存在性。
fn procurement_task_not_found() -> Error {
    Error::NotFound(crate::errors::messages::procure_to_pay::TASK_HANDLE_NOT_FOUND.to_string())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::str::FromStr;

    use erp_core::common::time::Instant;
    use erp_core::ids::{SalesOrderId, WorkItemId};
    use erp_core::money::Quantity;
    use erp_workflow::entity::work_item::{
        AssignmentSource, WorkItem, WorkItemData, WorkItemPriority, WorkItemType,
    };

    use super::{remaining_for_scope, validate_procurement_task_access};
    use crate::Error;

    /// 构造带稳定销售行范围的供给分配任务。
    fn procurement_task(owner_user_id: &str) -> WorkItem {
        WorkItem::new_with_responsibility_scope(
            WorkItemId::new("task-1"),
            WorkItemData {
                work_item_type: WorkItemType::ProcurementOrderCreation,
                business_object_type: "sales_order".to_string(),
                business_object_id: "sales-1".to_string(),
                subject_version: "revision-1".to_string(),
                owner_role: "procurement".to_string(),
                owner_organization_id: "company".to_string(),
                owner_user_id: owner_user_id.to_string(),
                assignment_source: AssignmentSource::SystemRule,
                priority: WorkItemPriority::Normal,
                due_at: None,
                reason_code: Some("SALES_ORDER_EFFECTIVE".to_string()),
                impact_summary: None,
            },
            "procurement:user-1",
            vec!["line-1".to_string()],
        )
        .unwrap()
    }

    #[test]
    fn completed_current_owner_task_reports_quantity_conflict() {
        let mut item = procurement_task("user-1");
        item.complete_when_requirement_satisfied(Instant::from_unix_secs(10)).unwrap();

        let error = validate_procurement_task_access(&item, &SalesOrderId::new("sales-1")).unwrap_err();
        assert!(matches!(
            error,
            Error::ConflictError(message) if message == "可分配供给数量已更新，请刷新后重试"
        ));
    }

    #[test]
    fn authorized_open_task_requires_expected_business_object() {
        let mut item = procurement_task("user-1");
        validate_procurement_task_access(&item, &SalesOrderId::new("sales-1")).unwrap();

        item.business_object_type = "purchase_order".into();
        assert!(matches!(
            validate_procurement_task_access(&item, &SalesOrderId::new("sales-1")),
            Err(Error::NotFound(_))
        ));
    }

    #[test]
    fn task_for_another_sales_order_remains_hidden() {
        let item = procurement_task("user-1");

        assert!(matches!(
            validate_procurement_task_access(&item, &SalesOrderId::new("sales-2")),
            Err(Error::NotFound(_))
        ));
    }

    #[test]
    fn scope_remaining_sums_current_lines_and_ignores_removed_lines() {
        let remaining = HashMap::from([
            ("line-a".to_string(), Quantity::from_str("4").unwrap()),
            ("line-b".to_string(), Quantity::from_str("2.5").unwrap()),
        ]);
        let total = remaining_for_scope(
            &["line-a".to_string(), "line-b".to_string(), "removed".to_string()],
            &remaining,
        )
        .unwrap();
        assert_eq!(total, Quantity::from_str("6.5").unwrap());
    }

    #[test]
    fn scope_remaining_rejects_empty_responsibility_scope() {
        assert!(remaining_for_scope(&[], &HashMap::new()).is_err());
    }
}
