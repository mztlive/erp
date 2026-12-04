//! 销售退货/履约异常处理单沿来源销售单、来源采购单、授权仓库范围或明确指派待办执行统一查询。

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_fulfillment::repository::fulfillment::delivery_warehouse_lookup;
use erp_procurement::repository::purchase_order::scope::PurchaseReadScope;
use erp_returns::repository::returns::{SalesReturnCaseFilter, SalesReturnCaseRow, sales_scope};
use erp_sales::repository::sales_order::scope::{SalesReadScope, customer_order_lookup};
pub(in crate::returns_center) use erp_warehouse::repository::authorized_warehouse_ids;
pub(in crate::returns_center) use erp_workflow::repository::work_item::assigned_sales_return_case_ids;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, PageResult, QueryFilter};
pub(in crate::returns_center) use sales_scope::{BatchMember, ReturnDutyScope, batch_members};

use crate::Result;

/// 按来源销售单范围、来源采购单范围与精确仓储/待办职责范围的并集分页查询销售退货/异常处理单。
/// 调用方须确保单次调用仅携带一个活跃编译凭证（`sales_scope` 与 `purchase_scope` 不可在同一读取阶段同时传入）。
pub(in crate::returns_center) async fn search_authorized(
    db: &Database,
    filter: &SalesReturnCaseFilter,
    sales_scope: Option<&SalesReadScope>,
    purchase_scope: Option<&PurchaseReadScope>,
    duty: &ReturnDutyScope,
    executor: &mut dyn Executor,
) -> Result<PageResult<SalesReturnCaseRow>> {
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    let Some(prefix) = build_authorized_prefix(
        filter.to_doc(),
        filter.customer_id.as_deref(),
        sales_scope,
        purchase_scope,
        duty,
    ) else {
        return Ok(PageResult { items: Vec::new(), total: 0 });
    };
    let items = sales_scope::page_rows(db, filter, prefix.clone(), executor).await?;
    let total = sales_scope::scoped_count(db, prefix, executor).await?;
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    Ok(PageResult { items, total })
}

/// 收集当前单一读取阶段内满足业务筛选且在授权范围内的销售退货处理单 ID 列表，
/// 供同时持有销售与采购范围的调用方在同一快照事务中分阶段求并集。
pub(in crate::returns_center) async fn authorized_ids(
    db: &Database,
    filter: &SalesReturnCaseFilter,
    sales_scope: Option<&SalesReadScope>,
    purchase_scope: Option<&PurchaseReadScope>,
    duty: &ReturnDutyScope,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    let Some(pipeline) = build_authorized_prefix(
        filter.to_doc(),
        filter.customer_id.as_deref(),
        sales_scope,
        purchase_scope,
        duty,
    ) else {
        return Ok(Vec::new());
    };
    let ids = sales_scope::scoped_ids(db, pipeline, executor).await?;
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    Ok(ids)
}

/// 按已分阶段校验并去重后的授权 ID 集合执行排序与分页投影。
pub(in crate::returns_center) async fn search_by_ids(
    db: &Database,
    ids: &[String],
    filter: &SalesReturnCaseFilter,
    executor: &mut dyn Executor,
) -> Result<PageResult<SalesReturnCaseRow>> {
    if ids.is_empty() {
        return Ok(PageResult { items: Vec::new(), total: 0 });
    }
    let total = i64::try_from(ids.len()).unwrap_or(i64::MAX);
    let prefix = vec![doc! {
        "$match": {
            "id": { "$in": ids },
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        }
    }];
    let items = sales_scope::page_rows(db, filter, prefix, executor).await?;
    Ok(PageResult { items, total })
}

/// 核验指定销售退货/异常处理单是否在调用方来源销售单范围、来源采购单范围或精确仓储/待办职责范围内。
pub(in crate::returns_center) async fn exists_authorized(
    db: &Database,
    id: &str,
    sales_scope: Option<&SalesReadScope>,
    purchase_scope: Option<&PurchaseReadScope>,
    duty: &ReturnDutyScope,
    executor: &mut dyn Executor,
) -> Result<bool> {
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    let hit = duty
        .contains_case(
            db,
            id,
            sales_scope.map(SalesReadScope::return_source_lookup),
            purchase_scope.map(PurchaseReadScope::return_source_lookup),
            delivery_warehouse_lookup(),
            executor,
        )
        .await?;
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    Ok(hit)
}

// 查询受限身份能打开的同批单据，只遍历候选 ID。
pub(in crate::returns_center) async fn authorized_batch_member_ids(
    db: &Database,
    ids: &[String],
    purchase_scope: Option<&PurchaseReadScope>,
    duty: &ReturnDutyScope,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    ensure_scopes_current(None, purchase_scope, executor)?;
    let base = doc! { "id": { "$in": ids }, "deleted_at": NOT_DELETED_TIMESTAMP_BSON };
    let Some(pipeline) = build_authorized_prefix(base, None, None, purchase_scope, duty) else {
        return Ok(Vec::new());
    };
    let ids = sales_scope::scoped_ids(db, pipeline, executor).await?;
    ensure_scopes_current(None, purchase_scope, executor)?;
    Ok(ids)
}

fn ensure_scopes_current(
    sales_scope: Option<&SalesReadScope>,
    purchase_scope: Option<&PurchaseReadScope>,
    executor: &mut dyn Executor,
) -> Result<()> {
    if let Some(scope) = sales_scope {
        scope.ensure_current(executor)?;
    }
    if let Some(scope) = purchase_scope {
        scope.ensure_current(executor)?;
    }
    Ok(())
}

fn build_authorized_prefix(
    base_match: Document,
    customer_id: Option<&str>,
    sales_scope: Option<&SalesReadScope>,
    purchase_scope: Option<&PurchaseReadScope>,
    duty: &ReturnDutyScope,
) -> Option<Vec<Document>> {
    duty.authorized_prefix(
        base_match,
        customer_id.map(str::trim).filter(|s| !s.is_empty()).map(customer_order_lookup),
        sales_scope.map(SalesReadScope::return_source_lookup),
        purchase_scope.map(PurchaseReadScope::return_source_lookup),
        delivery_warehouse_lookup(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorized_prefix_fails_closed_without_scope_or_duty() {
        let empty = ReturnDutyScope::default();
        assert!(build_authorized_prefix(doc! { "deleted_at": 0 }, None, None, None, &empty).is_none());
    }

    #[test]
    fn warehouse_scope_restricts_company_warehouse_to_authorized_warehouse_ids_without_reship_bypass() {
        let wh_duty =
            ReturnDutyScope { authorized_warehouse_ids: vec!["wh-1".into()], assigned_case_ids: vec![] };
        let stages = build_authorized_prefix(doc! { "deleted_at": 0 }, None, None, None, &wh_duty).unwrap();
        let serialized = serde_json::to_string(&stages).unwrap();
        assert!(serialized.contains("wh-1"));
        assert!(serialized.contains("__auth_warehouse_lines"));
        // 绝不得放行全租户 reship 或无仓库过滤的 company_warehouse。
        assert!(!serialized.contains("\"resolution_mode\":\"reship\""));
        assert!(!serialized.contains("wh-2"));
    }

    #[test]
    fn procurement_with_only_assigned_tasks_cannot_see_unassigned_cases_and_customer_filter_applies() {
        let proc_duty = ReturnDutyScope {
            authorized_warehouse_ids: vec![],
            assigned_case_ids: vec!["src-assigned-1".into()],
        };
        let stages =
            build_authorized_prefix(doc! { "deleted_at": 0 }, Some("cust-1"), None, None, &proc_duty)
                .unwrap();
        let serialized = serde_json::to_string(&stages).unwrap();
        assert!(serialized.contains("\"customer_id\":\"cust-1\""));
        assert!(serialized.contains("src-assigned-1"));
        assert!(!serialized.contains("__auth_warehouse_lines"));
        assert!(!serialized.contains("\"resolution_mode\":\"reship\""));
        assert!(!serialized.contains("\"return_route\":\"company_warehouse\""));
    }
}
