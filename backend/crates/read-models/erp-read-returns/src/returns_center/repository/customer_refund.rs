//! CustomerRefund 分页查询、客户/销售授权范围过滤与售后来源销售单批量投影仓储。

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::SalesOrderId;
use erp_customer::repository::scope::refund_customer_lookup;
use erp_finance::repository::ReceivableExt;
use erp_identity::CompiledAccess;
use erp_returns::repository::returns::{CustomerRefundFilter, CustomerRefundRow, refund_scope, sales_scope};
use erp_sales::repository::sales_order::scope::{SalesReadScope, refund_order_lookup};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, QueryFilter};
use refund_scope::query_customer_refund_page;
pub(in crate::returns_center) use sales_scope::load_case_sales_order_ids;

use crate::Result;

/// 已解析业务筛选条件的不透明查询前缀，避免服务层直接构造 BSON 文档。
pub(in crate::returns_center) struct PreparedRefundFilter {
    base_match: Document,
}

/// 根据业务筛选及可选销售单关联关系构造退款查询前缀；销售单无关联售后单且无关联回款时返回 `None`。
pub(in crate::returns_center) async fn prepare_filter(
    db: &Database,
    filter: &CustomerRefundFilter,
    executor: &mut dyn Executor,
) -> Result<Option<PreparedRefundFilter>> {
    let mut base_match = filter.to_doc();
    if let Some(sales_order_id) = filter.sales_order_id.as_ref() {
        let Some(so_clause) = build_sales_order_refund_filter(db, sales_order_id, executor).await? else {
            return Ok(None);
        };
        base_match = combine_match_docs(base_match, so_clause);
    }
    Ok(Some(PreparedRefundFilter { base_match }))
}

/// 按未受额外记录级作用域收窄的筛选条件分页查询客户退款列表。
pub(in crate::returns_center) async fn search_page(
    db: &Database,
    prepared: &PreparedRefundFilter,
    filter: &CustomerRefundFilter,
    executor: &mut dyn Executor,
) -> Result<(Vec<CustomerRefundRow>, i64)> {
    query_customer_refund_page(db, vec![doc! { "$match": prepared.base_match.clone() }], filter, executor)
        .await
}

/// 按客户权限编译结果查询有权限查看的客户退款主键列表。
pub(in crate::returns_center) async fn authorized_ids_by_customer(
    db: &Database,
    prepared: &PreparedRefundFilter,
    compiled: &CompiledAccess,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    compiled.ensure_current(executor)?;
    let pipeline = customer_scoped_refund_prefix(prepared.base_match.clone(), compiled.stages());
    let ids = refund_scope::refund_ids(db, pipeline, executor).await?;
    compiled.ensure_current(executor)?;
    Ok(ids)
}

/// 按销售单数据范围查询有权限查看的客户退款主键列表。
pub(in crate::returns_center) async fn authorized_ids_by_sales(
    db: &Database,
    prepared: &PreparedRefundFilter,
    sales_scope: &SalesReadScope,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    sales_scope.ensure_current(executor)?;
    let pipeline = sales_scoped_refund_prefix(prepared.base_match.clone(), &sales_scope.stages());
    let ids = refund_scope::refund_ids(db, pipeline, executor).await?;
    sales_scope.ensure_current(executor)?;
    Ok(ids)
}

/// 按已授权并去重后的退款 ID 集合执行分页投影与计数。
pub(in crate::returns_center) async fn search_by_ids(
    db: &Database,
    ids: &[String],
    filter: &CustomerRefundFilter,
    executor: &mut dyn Executor,
) -> Result<(Vec<CustomerRefundRow>, i64)> {
    let prefix = vec![doc! {
        "$match": {
            "id": { "$in": ids },
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        }
    }];
    query_customer_refund_page(db, prefix, filter, executor).await
}

async fn build_sales_order_refund_filter(
    db: &Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<Option<Document>> {
    let case_ids = sales_scope::case_ids_for_sales_order(db, sales_order_id, executor).await?;
    let receipt_ids = db.receivable().receipt_ids_for_sales_order(sales_order_id, executor).await?;
    Ok(sales_order_refund_match_doc(&case_ids, &receipt_ids))
}

fn sales_order_refund_match_doc(case_ids: &[String], receipt_ids: &[String]) -> Option<Document> {
    let mut clauses: Vec<Document> = Vec::new();
    if !case_ids.is_empty() {
        clauses.push(doc! { "sales_return_case_id": { "$in": case_ids } });
    }
    if !receipt_ids.is_empty() {
        clauses.push(doc! { "original_receipt_id": { "$in": receipt_ids } });
    }
    if clauses.is_empty() {
        None
    } else if clauses.len() == 1 {
        clauses.pop()
    } else {
        Some(doc! { "$or": clauses })
    }
}

fn combine_match_docs(base: Document, extra: Document) -> Document {
    doc! { "$and": [base, extra] }
}

fn customer_scoped_refund_prefix(base_match: Document, customer_stages: &[Document]) -> Vec<Document> {
    refund_scope::customer_prefix(base_match, refund_customer_lookup(customer_stages))
}

fn sales_scoped_refund_prefix(base_match: Document, sales_stages: &[Document]) -> Vec<Document> {
    refund_scope::sales_prefix(base_match, refund_order_lookup(sales_stages))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sales_order_refund_filter_builds_exact_or_and_short_circuits_empty() {
        assert!(sales_order_refund_match_doc(&[], &[]).is_none());

        let cases_only = sales_order_refund_match_doc(&["src-1".into()], &[]).unwrap();
        assert_eq!(cases_only, doc! { "sales_return_case_id": { "$in": ["src-1"] } });

        let both = sales_order_refund_match_doc(&["src-1".into()], &["rcpt-1".into()]).unwrap();
        let clauses = both.get_array("$or").unwrap();
        assert_eq!(clauses.len(), 2);
    }

    #[test]
    fn customer_and_sales_scoped_refund_prefixes_inject_authorization_lookup() {
        let cust_stages = customer_scoped_refund_prefix(
            doc! { "deleted_at": 0 },
            &[doc! { "$match": { "owner_user_id": "sales-a" } }],
        );
        let cust_json = serde_json::to_string(&cust_stages).unwrap();
        assert!(cust_json.contains("__auth_customer"));
        assert!(cust_json.contains("sales-a"));

        let sales_stages = sales_scoped_refund_prefix(
            doc! { "deleted_at": 0 },
            &[doc! { "$match": { "sales_owner_user_id": "sales-a" } }],
        );
        let sales_json = serde_json::to_string(&sales_stages).unwrap();
        assert!(sales_json.contains("__auth_refund_case"));
        assert!(sales_json.contains("__auth_case_so"));
        assert!(sales_json.contains("sales-a"));
    }
}
