//! 验收身份与分页投影，销售来源授权阶段先于分页和计数。
use erp_query_error::Result;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, PageResult, Pagination, QueryFilter, aggregate};
use serde::Deserialize;

use super::{CustomerAcceptanceFilter, CustomerAcceptanceRow, FulfillmentExt};
use crate::error::messages::fulfillment::{acceptance_page_offset_limit, acceptance_total_limit};

/// 在当前快照按来源销售范围筛选验收单，分页与计数共用同一前缀。
pub async fn page(
    db: &Database,
    filter: &CustomerAcceptanceFilter,
    sales_source: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<PageResult<CustomerAcceptanceRow>> {
    let prefix = acceptance_prefix(filter, sales_source);
    let collection = db.collection::<CustomerAcceptanceRow>(Database::CUSTOMER_ACCEPTANCES);
    let items = aggregate::rows(&collection, page_pipeline(prefix.clone(), filter)?, executor).await?;
    let total = aggregate::count(&collection, doc! {}, prefix, executor).await?;
    let total = i64::try_from(total).map_err(|_| acceptance_total_limit())?;
    Ok(PageResult { items, total })
}

/// 仅在验收身份命中完整销售来源范围后交付其 ID。
pub async fn identity(
    db: &Database,
    id: &str,
    sales_source: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<Option<String>> {
    let identities = aggregate::rows(
        &db.collection::<AcceptanceIdentity>(Database::CUSTOMER_ACCEPTANCES),
        identity_pipeline(id, sales_source),
        executor,
    )
    .await?;
    Ok(identities.into_iter().next().map(|identity| identity.id))
}
#[derive(Deserialize)]
struct AcceptanceIdentity {
    id: String,
}

// 组装客户验收列表的聚合管道时，绑定精确验收身份及真实来源，完整授权先于身份投影。
fn identity_pipeline(id: &str, sales_source: Vec<Document>) -> Vec<Document> {
    let mut pipeline = vec![doc! { "$match": { "id": id, "deleted_at": 0_i64 } }];
    pipeline.extend(sales_source);
    pipeline.extend([doc! { "$limit": 1 }, doc! { "$project": { "_id": 0, "id": 1 } }]);
    pipeline
}

fn acceptance_prefix(filter: &CustomerAcceptanceFilter, authorization: Vec<Document>) -> Vec<Document> {
    let mut pipeline = vec![doc! { "$match": filter.to_doc() }];
    pipeline.extend(authorization);
    pipeline
}

fn page_pipeline(mut prefix: Vec<Document>, filter: &CustomerAcceptanceFilter) -> Result<Vec<Document>> {
    let skip = i64::try_from(filter.skip()).map_err(|_| acceptance_page_offset_limit())?;
    prefix.extend([
        doc! { "$sort": { filter.sort_by.as_deref().unwrap_or("created_at"): if filter.sort_ascending {1} else {-1} } },
        doc! { "$skip": skip },
        doc! { "$limit": filter.limit() },
        doc! { "$project": CustomerAcceptanceRow::projection() },
    ]);
    Ok(prefix)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_projects_only_after_source_scope() {
        let stages = vec![doc! {"$match":{"authorized":true}}];
        let pipeline = identity_pipeline("acceptance", stages.clone());
        assert_eq!(pipeline[0], doc! {"$match":{"id":"acceptance","deleted_at":0_i64}});
        assert_eq!(&pipeline[1..pipeline.len() - 2], stages.as_slice());
        assert_eq!(pipeline.last(), Some(&doc! {"$project":{"_id":0,"id":1}}));
    }
    #[test]
    fn acceptance_query_filters_actual_source_before_authorization_and_pagination() {
        let filter = CustomerAcceptanceFilter {
            sales_order_id: Some(erp_core::ids::SalesOrderId::new("sales-one")),
            status: Some(crate::entity::fulfillment::CustomerAcceptanceState::Posted),
            page: 2,
            page_size: 20,
            sort_by: Some("accepted_at".into()),
            sort_ascending: true,
        };
        let authorization = vec![doc! {"$match": {"authorized_source": true}}];
        let prefix = acceptance_prefix(&filter, authorization.clone());

        assert_eq!(
            prefix[0],
            doc! { "$match": { "deleted_at": 0_i64, "sales_order_id": "sales-one", "status": "POSTED" } }
        );
        assert_eq!(&prefix[1..], authorization.as_slice());

        let page = page_pipeline(prefix.clone(), &filter).unwrap();
        assert_eq!(&page[..prefix.len()], prefix.as_slice());
        assert_eq!(page[page.len() - 3], doc! { "$skip": 20_i64 });
        assert_eq!(page[page.len() - 2], doc! { "$limit": 20_i64 });
        assert_eq!(page.last().unwrap(), &doc! { "$project": CustomerAcceptanceRow::projection() });
    }
}
