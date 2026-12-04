//! 采购退货沿实际采购来源执行完整统一授权，分页和版本上限共享同一条件。

use erp_query_error::Result;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, PageResult, Pagination, QueryFilter, aggregate};
use serde::Deserialize;

use crate::repository::ReturnsExt;
use crate::repository::returns::{PurchaseReturnOrderFilter, PurchaseReturnOrderRow, PurchaseReturnVersion};

/// 在采购来源授权范围内返回采购退货列表及总数。
pub async fn search(
    db: &Database,
    filter: &PurchaseReturnOrderFilter,
    stages: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<PageResult<PurchaseReturnOrderRow>> {
    let collection = db.collection::<PurchaseReturnOrderRow>(Database::PURCHASE_RETURN_ORDERS);
    let items =
        aggregate::find(&collection, filter.to_doc(), page_options(filter), stages.clone(), executor).await?;
    let total = aggregate::count(&collection, filter.to_doc(), stages, executor).await?;

    let total = i64::try_from(total).map_err(|_| crate::query_errors::purchase_return_total_overflow())?;
    Ok(PageResult { items, total })
}

/// 仅在采购来源授权范围内提取当前筛选的前 10001 个版本。
pub async fn versions(
    db: &Database,
    filter: &PurchaseReturnOrderFilter,
    stages: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<Vec<PurchaseReturnVersion>> {
    let rows = aggregate::find(
        &db.collection::<PurchaseReturnVersion>(Database::PURCHASE_RETURN_ORDERS),
        filter.to_doc(),
        FindOptions::builder()
            .projection(doc! { "id": 1, "version": 1 })
            .sort(doc! { "id": 1 })
            .limit(10001)
            .build(),
        stages,
        executor,
    )
    .await?;
    Ok(rows)
}

/// 沿完整的关联采购范围和单据筛选返回首个可见退货身份及其来源。
pub async fn identity(
    db: &Database,
    stages: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<Option<(String, String)>> {
    let identities = aggregate::rows(
        &db.collection::<PurchaseReturnSource>(Database::PURCHASE_RETURN_ORDERS),
        identity_pipeline(stages),
        executor,
    )
    .await?;
    Ok(identities.into_iter().next().map(|identity| (identity.id, identity.purchase_order_id)))
}

/// 在来源授权后的最小投影中交付退货身份及其实际采购来源。
#[derive(Deserialize)]
struct PurchaseReturnSource {
    id: String,
    purchase_order_id: String,
}

// 组装采购退货的聚合管道时，业务详情读取前只读取已命中完整来源授权的退货身份与来源身份。
fn identity_pipeline(mut pipeline: Vec<Document>) -> Vec<Document> {
    pipeline
        .extend([doc! { "$limit": 1 }, doc! { "$project": { "_id": 0, "id": 1, "purchase_order_id": 1 } }]);
    pipeline
}

// 处理采购退货时，保持退货列表既有字段投影、排序白名单及稳定次键。
fn page_options(filter: &PurchaseReturnOrderFilter) -> FindOptions {
    let direction = if filter.sort_ascending { 1 } else { -1 };
    let field = filter
        .sort_by
        .as_deref()
        .filter(|field| ["purchase_return_no", "created_at"].contains(field))
        .unwrap_or("created_at");
    FindOptions::builder()
        .sort(doc! { field: direction, "id": direction })
        .skip(filter.skip())
        .limit(filter.limit())
        .projection(projection())
        .build()
}

fn projection() -> Document {
    doc! {
        "id": 1, "status": 1, "current_revision_id": 1, "created_by": 1, "updated_by": 1,
        "purchase_return_no": 1, "purchase_order_id": 1, "sales_return_case_id": 1,
        "return_mode": 1, "void_reason": 1, "outbound_note": 1, "completion_note": 1,
        "version": 1, "created_at": 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_projects_only_after_source_scope() {
        let source = doc! { "$match": { "visible": true } };
        let pipeline = identity_pipeline(vec![source.clone()]);
        assert_eq!(pipeline.first(), Some(&source));
        assert_eq!(
            pipeline.last(),
            Some(&doc! { "$project": { "_id": 0, "id": 1, "purchase_order_id": 1 } })
        );
    }
    #[test]
    fn options_preserve_requested_page_stable_sort_and_projection() {
        let options = page_options(&PurchaseReturnOrderFilter {
            page: 3,
            page_size: 5,
            sort_by: Some("purchase_return_no".into()),
            sort_ascending: true,
            ..Default::default()
        });
        assert_eq!(options.sort, Some(doc! { "purchase_return_no": 1, "id": 1 }));
        assert_eq!(options.skip, Some(10));
        assert_eq!(options.limit, Some(5));
        assert_eq!(options.projection.unwrap().get_i32("purchase_order_id").unwrap(), 1);
    }

    #[test]
    fn options_reject_unknown_sort_fields() {
        let options = page_options(&PurchaseReturnOrderFilter {
            sort_by: Some("arbitrary_field".into()),
            ..Default::default()
        });
        assert_eq!(options.sort, Some(doc! { "created_at": -1, "id": -1 }));
    }
}
