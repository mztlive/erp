//! 客户退款按来源范围筛选、计数和有界投影。
use erp_query_error::Result;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, Pagination, aggregate};
use serde::Deserialize;

use super::{CustomerRefundFilter, CustomerRefundRow};
use crate::repository::ReturnsExt;
#[derive(Deserialize)]
struct RefundIdRow {
    id: String,
}
/// 当前来源范围下的退款身份。
pub async fn refund_ids(
    db: &Database,
    mut stages: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    stages.push(doc! { "$project": { "_id": 0, "id": 1 } });
    let rows =
        aggregate::rows(&db.collection::<RefundIdRow>(Database::CUSTOMER_REFUNDS), stages, executor).await?;
    Ok(rows.into_iter().map(|row| row.id).collect())
}
/// 当前来源范围下的退款列表与总数。
pub async fn query_customer_refund_page(
    db: &Database,
    prefix: Vec<Document>,
    filter: &CustomerRefundFilter,
    executor: &mut dyn Executor,
) -> Result<(Vec<CustomerRefundRow>, i64)> {
    let collection = db.collection::<CustomerRefundRow>(Database::CUSTOMER_REFUNDS);
    let direction = if filter.sort_ascending { 1_i32 } else { -1_i32 };
    let field = filter
        .sort_by
        .as_deref()
        .filter(|field| ["occurred_at", "amount", "created_at"].contains(field))
        .unwrap_or("created_at");
    let skip = i64::try_from(filter.skip()).map_err(|_| crate::query_errors::return_page_number_limit())?;
    let limit = filter.limit();

    let mut projection = super::customer_refund::customer_refund_projection();
    projection.insert("_id", 0);
    let mut page_pipeline = prefix.clone();
    page_pipeline.extend([
        doc! { "$sort": { field: direction, "id": direction } },
        doc! { "$skip": skip },
        doc! { "$limit": limit },
        doc! {"$project":projection},
    ]);
    let items = aggregate::rows(&collection, page_pipeline, executor).await?;
    let total = aggregate::count(&collection, doc! {}, prefix, executor).await?;
    Ok((items, i64::try_from(total).unwrap_or(i64::MAX)))
}

/// 在分页前约束退款的真实客户来源。
pub fn customer_prefix(base_match: Document, customer_lookup: Document) -> Vec<Document> {
    vec![
        doc! { "$match": base_match },
        customer_lookup,
        doc! { "$match": { "__auth_customer.0": { "$exists": true } } },
        doc! { "$unset": "__auth_customer" },
    ]
}

/// 在分页前沿售后单核对其授权销售来源。
pub fn sales_prefix(base_match: Document, sales_order_lookup: Document) -> Vec<Document> {
    vec![
        doc! { "$match": base_match },
        doc! {
            "$lookup": {
                "from": Database::SALES_RETURN_CASES,
                "let": { "refund_case_id": "$sales_return_case_id" },
                "pipeline": [
                    {
                        "$match": {
                            "deleted_at": entity_core::NOT_DELETED_TIMESTAMP_BSON,
                            "$expr": { "$eq": ["$id", "$$refund_case_id"] },
                        }
                    },
                    sales_order_lookup,
                    { "$match": { "__auth_case_so.0": { "$exists": true } } },
                    { "$project": { "_id": 0, "id": 1 } },
                    { "$limit": 1 }
                ],
                "as": "__auth_refund_case",
            }
        },
        doc! { "$match": { "__auth_refund_case.0": { "$exists": true } } },
        doc! { "$unset": "__auth_refund_case" },
    ]
}
