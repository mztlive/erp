//! 销售退货/履约异常处理单沿来源销售单或仓储职责范围执行统一查询。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_returns::entity::returns::{ResolutionMode, ReturnRoute};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::returns::{SalesReturnCaseFilter, SalesReturnCaseRow};
use erp_sales::repository::sales_order::scope::SalesReadScope;
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};
use persistence_core::{Executor, PageResult, Pagination, QueryFilter, aggregate};
use serde::Deserialize;

use crate::{Error, Result};

#[derive(Deserialize)]
struct CaseIdentity {
    #[allow(dead_code)]
    id: String,
}

/// 按来源销售单授权范围分页查询销售退货/异常处理单。
pub(in crate::returns_center) async fn search_by_sales_scope(
    db: &Database,
    filter: &SalesReturnCaseFilter,
    scope: &SalesReadScope,
    executor: &mut dyn Executor,
) -> Result<PageResult<SalesReturnCaseRow>> {
    scope.ensure_current(executor)?;
    let mut prefix = vec![doc! { "$match": filter.to_doc() }];
    prefix.extend(scope.related_stages("sales_order_id"));
    let collection = db.collection::<SalesReturnCaseRow>(Database::SALES_RETURN_CASES);
    let items = aggregate::rows(&collection, page_pipeline(prefix.clone(), filter)?, executor).await?;
    let total = aggregate::count(&collection, doc! {}, prefix, executor).await?;
    scope.ensure_current(executor)?;
    Ok(PageResult { items, total: i64::try_from(total).unwrap_or(i64::MAX) })
}

/// 按仓储可操作退换货职责范围（退公司仓或补发重做）分页查询销售退货/异常处理单。
pub(in crate::returns_center) async fn search_warehouse_actionable(
    db: &Database,
    filter: &SalesReturnCaseFilter,
    executor: &mut dyn Executor,
) -> Result<PageResult<SalesReturnCaseRow>> {
    let mut base = filter.to_doc();
    append_warehouse_duty_filter(&mut base);
    let prefix = vec![doc! { "$match": base }];
    let collection = db.collection::<SalesReturnCaseRow>(Database::SALES_RETURN_CASES);
    let items = aggregate::rows(&collection, page_pipeline(prefix.clone(), filter)?, executor).await?;
    let total = aggregate::count(&collection, doc! {}, prefix, executor).await?;
    Ok(PageResult { items, total: i64::try_from(total).unwrap_or(i64::MAX) })
}

/// 核验指定销售退货/异常处理单是否在调用方来源销售单授权范围内。
pub(in crate::returns_center) async fn exists_in_sales_scope(
    db: &Database,
    id: &str,
    scope: &SalesReadScope,
    executor: &mut dyn Executor,
) -> Result<bool> {
    scope.ensure_current(executor)?;
    let mut pipeline = vec![doc! { "$match": { "id": id, "deleted_at": NOT_DELETED_TIMESTAMP_BSON } }];
    pipeline.extend(scope.related_stages("sales_order_id"));
    pipeline.extend([doc! { "$limit": 1 }, doc! { "$project": { "_id": 0, "id": 1 } }]);
    let hit = aggregate::rows::<CaseIdentity>(
        &db.collection::<CaseIdentity>(Database::SALES_RETURN_CASES),
        pipeline,
        executor,
    )
    .await?;
    scope.ensure_current(executor)?;
    Ok(!hit.is_empty())
}

fn append_warehouse_duty_filter(filter: &mut Document) {
    let clause = doc! {
        "$or": [
            { "return_route": ReturnRoute::CompanyWarehouse.as_str() },
            { "resolution_mode": ResolutionMode::Reship.as_str() },
        ]
    };
    filter
        .entry("$and".to_string())
        .or_insert_with(|| Bson::Array(Vec::new()))
        .as_array_mut()
        .expect("$and 必为数组")
        .push(clause.into());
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
