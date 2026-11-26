//! 销售退货/履约异常处理单沿来源销售单、来源采购单或仓储职责范围执行统一查询。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::purchase_order::scope::PurchaseReadScope;
use erp_returns::entity::returns::{ResolutionMode, ReturnRoute};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::returns::{SalesReturnCaseFilter, SalesReturnCaseRow};
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::sales_order::scope::SalesReadScope;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, PageResult, Pagination, QueryFilter, aggregate};
use serde::Deserialize;

use crate::{Error, Result};

#[derive(Deserialize)]
struct CaseIdentity {
    id: String,
}

/// 按来源销售单范围、来源采购单范围与仓储退换货职责的并集分页查询销售退货/异常处理单。
/// 调用方须确保单次调用仅携带一个活跃编译凭证（`sales_scope` 与 `purchase_scope` 不可在同一读取阶段同时传入）。
pub(in crate::returns_center) async fn search_authorized(
    db: &Database,
    filter: &SalesReturnCaseFilter,
    sales_scope: Option<&SalesReadScope>,
    purchase_scope: Option<&PurchaseReadScope>,
    warehouse_duty: bool,
    executor: &mut dyn Executor,
) -> Result<PageResult<SalesReturnCaseRow>> {
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    let Some(prefix) = build_authorized_prefix(filter.to_doc(), sales_scope, purchase_scope, warehouse_duty) else {
        return Ok(PageResult { items: Vec::new(), total: 0 });
    };
    let collection = db.collection::<SalesReturnCaseRow>(Database::SALES_RETURN_CASES);
    let items = aggregate::rows(&collection, page_pipeline(prefix.clone(), filter)?, executor).await?;
    let total = aggregate::count(&collection, doc! {}, prefix, executor).await?;
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    Ok(PageResult { items, total: i64::try_from(total).unwrap_or(i64::MAX) })
}

/// 收集当前单一读取阶段内满足业务筛选且在授权范围内的销售退货处理单 ID 列表，
/// 供同时持有销售与采购范围的调用方在同一快照事务中分阶段求并集。
pub(in crate::returns_center) async fn authorized_ids(
    db: &Database,
    filter: &SalesReturnCaseFilter,
    sales_scope: Option<&SalesReadScope>,
    purchase_scope: Option<&PurchaseReadScope>,
    warehouse_duty: bool,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    let Some(mut pipeline) =
        build_authorized_prefix(filter.to_doc(), sales_scope, purchase_scope, warehouse_duty)
    else {
        return Ok(Vec::new());
    };
    pipeline.push(doc! { "$project": { "_id": 0, "id": 1 } });
    let rows = aggregate::rows::<CaseIdentity>(
        &db.collection::<CaseIdentity>(Database::SALES_RETURN_CASES),
        pipeline,
        executor,
    )
    .await?;
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    Ok(rows.into_iter().map(|row| row.id).collect())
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
    let collection = db.collection::<SalesReturnCaseRow>(Database::SALES_RETURN_CASES);
    let items = aggregate::rows(&collection, page_pipeline(prefix, filter)?, executor).await?;
    Ok(PageResult { items, total })
}

/// 核验指定销售退货/异常处理单是否在调用方来源销售单范围、来源采购单范围或仓储职责范围内。
pub(in crate::returns_center) async fn exists_authorized(
    db: &Database,
    id: &str,
    sales_scope: Option<&SalesReadScope>,
    purchase_scope: Option<&PurchaseReadScope>,
    warehouse_duty: bool,
    executor: &mut dyn Executor,
) -> Result<bool> {
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    let base = doc! { "id": id, "deleted_at": NOT_DELETED_TIMESTAMP_BSON };
    let Some(mut pipeline) = build_authorized_prefix(base, sales_scope, purchase_scope, warehouse_duty) else {
        return Ok(false);
    };
    pipeline.extend([doc! { "$limit": 1 }, doc! { "$project": { "_id": 0, "id": 1 } }]);
    let hit = aggregate::rows::<CaseIdentity>(
        &db.collection::<CaseIdentity>(Database::SALES_RETURN_CASES),
        pipeline,
        executor,
    )
    .await?;
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    Ok(!hit.is_empty())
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
    sales_scope: Option<&SalesReadScope>,
    purchase_scope: Option<&PurchaseReadScope>,
    warehouse_duty: bool,
) -> Option<Vec<Document>> {
    let mut stages = vec![doc! { "$match": base_match }];
    let mut or_clauses: Vec<Document> = Vec::new();
    let mut unset_fields: Vec<&'static str> = Vec::new();

    if let Some(sales) = sales_scope {
        let mut source = vec![doc! { "$match": { "$expr": { "$eq": ["$id", "$$sales_source_id"] } } }];
        source.extend(sales.stages());
        source.extend([doc! { "$project": { "_id": 0, "id": 1 } }, doc! { "$limit": 1 }]);
        stages.push(doc! {
            "$lookup": {
                "from": Database::SALES_ORDERS,
                "let": { "sales_source_id": "$sales_order_id" },
                "pipeline": source,
                "as": "__auth_sales_source",
            }
        });
        or_clauses.push(doc! { "__auth_sales_source.0": { "$exists": true } });
        unset_fields.push("__auth_sales_source");
    }

    if let Some(purchase) = purchase_scope {
        let mut source = vec![doc! {
            "$match": {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "$expr": { "$eq": ["$sales_order_id", "$$sales_source_id"] },
            }
        }];
        source.extend_from_slice(purchase.stages());
        source.extend([doc! { "$project": { "_id": 0, "id": 1 } }, doc! { "$limit": 1 }]);
        stages.push(doc! {
            "$lookup": {
                "from": <Database as PurchaseOrderExt>::PURCHASE_ORDERS,
                "let": { "sales_source_id": "$sales_order_id" },
                "pipeline": source,
                "as": "__auth_purchase_source",
            }
        });
        or_clauses.push(doc! { "__auth_purchase_source.0": { "$exists": true } });
        unset_fields.push("__auth_purchase_source");
    }

    if warehouse_duty {
        or_clauses.push(doc! { "return_route": ReturnRoute::CompanyWarehouse.as_str() });
        or_clauses.push(doc! { "resolution_mode": ResolutionMode::Reship.as_str() });
    }

    if or_clauses.is_empty() {
        return None;
    }
    stages.push(doc! { "$match": { "$or": or_clauses } });
    if !unset_fields.is_empty() {
        stages.push(doc! { "$unset": unset_fields });
    }
    Some(stages)
}

fn page_pipeline(mut prefix: Vec<Document>, filter: &SalesReturnCaseFilter) -> Result<Vec<Document>> {
    let direction = if filter.sort_ascending { 1_i32 } else { -1_i32 };
    let field = filter
        .sort_by
        .as_deref()
        .filter(|field| ["discovered_at", "return_no", "created_at"].contains(field))
        .unwrap_or("created_at");
    let skip = i64::try_from(filter.skip()).map_err(|_| Error::ValidationError("页码超出上限".into()))?;
    let limit = i64::try_from(filter.limit()).map_err(|_| Error::ValidationError("分页大小超出上限".into()))?;
    prefix.extend([
        doc! { "$sort": { field: direction, "id": direction } },
        doc! { "$skip": skip },
        doc! { "$limit": limit },
        doc! {
            "$project": {
                "_id": 0,
                "id": 1,
                "status": 1,
                "current_revision_id": 1,
                "created_by": 1,
                "updated_by": 1,
                "return_no": 1,
                "sales_order_id": 1,
                "acceptance_id": 1,
                "case_type": 1,
                "resolution_mode": 1,
                "reason": 1,
                "discovered_at": 1,
                "return_route": 1,
                "evidence_attachment_ids": 1,
                "version": 1,
                "created_at": 1,
            }
        },
    ]);
    Ok(prefix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorized_prefix_fails_closed_without_any_scope_and_includes_warehouse_clauses_when_enabled() {
        assert!(build_authorized_prefix(doc! { "deleted_at": 0 }, None, None, false).is_none());

        let stages = build_authorized_prefix(doc! { "deleted_at": 0 }, None, None, true).unwrap();
        assert_eq!(stages.len(), 2);
        let or = stages[1].get_document("$match").unwrap().get_array("$or").unwrap();
        assert_eq!(or.len(), 2);
    }
}
