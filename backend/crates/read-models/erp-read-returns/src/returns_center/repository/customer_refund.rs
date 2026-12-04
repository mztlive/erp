//! CustomerRefund 分页查询、客户/销售授权范围过滤与售后来源销售单批量投影仓储。
use std::collections::{HashMap, HashSet};

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::SalesOrderId;
use erp_customer::CustomerExt;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_identity::CompiledAccess;
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::returns::{CustomerRefundFilter, CustomerRefundRow};
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::sales_order::scope::SalesReadScope;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, Pagination, QueryFilter, aggregate, mongo_ops};
use serde::Deserialize;

use crate::{Error, Result};

#[derive(Deserialize)]
struct RefundIdRow {
    id: String,
}

#[derive(Deserialize)]
struct ReceiptIdRefRow {
    customer_receipt_id: String,
}

#[derive(Deserialize)]
struct CaseSalesOrderRow {
    id: String,
    sales_order_id: String,
}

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
    let mut pipeline = customer_scoped_refund_prefix(prepared.base_match.clone(), compiled.stages());
    pipeline.push(doc! { "$project": { "_id": 0, "id": 1 } });
    let matched = aggregate::rows::<RefundIdRow>(
        &db.collection::<RefundIdRow>(Database::CUSTOMER_REFUNDS),
        pipeline,
        executor,
    )
    .await?;
    compiled.ensure_current(executor)?;
    Ok(matched.into_iter().map(|row| row.id).collect())
}

/// 按销售单数据范围查询有权限查看的客户退款主键列表。
pub(in crate::returns_center) async fn authorized_ids_by_sales(
    db: &Database,
    prepared: &PreparedRefundFilter,
    sales_scope: &SalesReadScope,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    sales_scope.ensure_current(executor)?;
    let mut pipeline = sales_scoped_refund_prefix(prepared.base_match.clone(), &sales_scope.stages());
    pipeline.push(doc! { "$project": { "_id": 0, "id": 1 } });
    let matched = aggregate::rows::<RefundIdRow>(
        &db.collection::<RefundIdRow>(Database::CUSTOMER_REFUNDS),
        pipeline,
        executor,
    )
    .await?;
    sales_scope.ensure_current(executor)?;
    Ok(matched.into_iter().map(|row| row.id).collect())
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

/// 批量加载售后处理单 ID 到来源销售单 ID 的映射。
pub(in crate::returns_center) async fn load_case_sales_order_ids(
    db: &Database,
    case_ids: &[String],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, String>> {
    if case_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<CaseSalesOrderRow> = mongo_ops::find_many(
        &db.collection::<CaseSalesOrderRow>(Database::SALES_RETURN_CASES),
        doc! {
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            "id": { "$in": case_ids },
        },
        FindOptions::builder().projection(doc! { "_id": 0, "id": 1, "sales_order_id": 1 }).build(),
        executor,
    )
    .await?;
    Ok(rows.into_iter().map(|row| (row.id, row.sales_order_id)).collect())
}

async fn build_sales_order_refund_filter(
    db: &Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<Option<Document>> {
    let case_rows: Vec<RefundIdRow> = mongo_ops::find_many(
        &db.collection::<RefundIdRow>(Database::SALES_RETURN_CASES),
        doc! {
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            "sales_order_id": sales_order_id.as_ref(),
        },
        FindOptions::builder().projection(doc! { "_id": 0, "id": 1 }).build(),
        executor,
    )
    .await?;
    let case_ids: Vec<String> = case_rows.into_iter().map(|row| row.id).collect();

    let accounts = db.receivable_accounts().find_accounts_by_sales_order_id(sales_order_id, executor).await?;
    let account_ids: Vec<String> = accounts.into_iter().map(|acc| acc.base.id).collect();
    let mut receipt_ids: Vec<String> = Vec::new();
    if !account_ids.is_empty() {
        let entry_rows: Vec<RefundIdRow> = mongo_ops::find_many(
            &db.collection::<RefundIdRow>(<Database as ReceivableExt>::RECEIVABLE_ENTRIES),
            doc! {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "receivable_account_id": { "$in": &account_ids },
            },
            FindOptions::builder().projection(doc! { "_id": 0, "id": 1 }).build(),
            executor,
        )
        .await?;
        let entry_ids: Vec<String> = entry_rows.into_iter().map(|row| row.id).collect();
        if !entry_ids.is_empty() {
            let alloc_rows: Vec<ReceiptIdRefRow> = mongo_ops::find_many(
                &db.collection::<ReceiptIdRefRow>(<Database as ReceivableExt>::RECEIPT_ALLOCATIONS),
                doc! {
                    "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                    "receivable_entry_id": { "$in": &entry_ids },
                },
                FindOptions::builder().projection(doc! { "_id": 0, "customer_receipt_id": 1 }).build(),
                executor,
            )
            .await?;
            let unique: HashSet<String> = alloc_rows.into_iter().map(|row| row.customer_receipt_id).collect();
            receipt_ids = unique.into_iter().collect();
        }
    }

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
    let mut source = vec![doc! {
        "$match": {
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            "$expr": { "$eq": ["$id", "$$refund_customer_id"] },
        }
    }];
    source.extend_from_slice(customer_stages);
    source.extend([doc! { "$project": { "_id": 0, "id": 1 } }, doc! { "$limit": 1 }]);
    vec![
        doc! { "$match": base_match },
        doc! {
            "$lookup": {
                "from": <Database as CustomerExt>::CUSTOMER_ACCOUNTS,
                "let": { "refund_customer_id": "$customer_id" },
                "pipeline": source,
                "as": "__auth_customer",
            }
        },
        doc! { "$match": { "__auth_customer.0": { "$exists": true } } },
        doc! { "$unset": "__auth_customer" },
    ]
}

fn sales_scoped_refund_prefix(base_match: Document, sales_stages: &[Document]) -> Vec<Document> {
    let mut so_pipeline = vec![doc! {
        "$match": {
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            "$expr": { "$eq": ["$id", "$$case_sales_order_id"] },
        }
    }];
    so_pipeline.extend_from_slice(sales_stages);
    so_pipeline.extend([doc! { "$project": { "_id": 0, "id": 1 } }, doc! { "$limit": 1 }]);

    vec![
        doc! { "$match": base_match },
        doc! {
            "$lookup": {
                "from": Database::SALES_RETURN_CASES,
                "let": { "refund_case_id": "$sales_return_case_id" },
                "pipeline": [
                    {
                        "$match": {
                            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                            "$expr": { "$eq": ["$id", "$$refund_case_id"] },
                        }
                    },
                    {
                        "$lookup": {
                            "from": Database::SALES_ORDERS,
                            "let": { "case_sales_order_id": "$sales_order_id" },
                            "pipeline": so_pipeline,
                            "as": "__auth_case_so",
                        }
                    },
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

async fn query_customer_refund_page(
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
    let skip = i64::try_from(filter.skip()).map_err(|_| Error::return_page_number_limit())?;
    let limit = filter.limit();

    let mut page_pipeline = prefix.clone();
    page_pipeline.extend([
        doc! { "$sort": { field: direction, "id": direction } },
        doc! { "$skip": skip },
        doc! { "$limit": limit },
        doc! {
            "$project": {
                "_id": 0,
                "id": 1,
                "status": 1,
                "refund_no": 1,
                "sales_return_case_id": 1,
                "customer_id": 1,
                "original_receipt_id": 1,
                "original_receivable_entry_id": 1,
                "reason_code": 1,
                "reason_text": 1,
                "amount": 1,
                "handled_by": 1,
                "reviewed_by": 1,
                "occurred_at": 1,
                "version": 1,
                "created_at": 1,
            }
        },
    ]);
    let items = aggregate::rows(&collection, page_pipeline, executor).await?;
    let total = aggregate::count(&collection, doc! {}, prefix, executor).await?;
    Ok((items, i64::try_from(total).unwrap_or(i64::MAX)))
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
