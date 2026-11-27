//! CustomerRefund 详情与分页视图装配（含记录级数据范围隔离与售后/销售单筛选）。
use std::collections::{HashMap, HashSet};

use application_core::AuditActor;
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::SalesOrderId;
use erp_customer::CustomerExt;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_identity::{AccessTarget, Error as IdentityError};
use erp_permissions::{
    customer as customer_permissions, policy_permission::FINANCE_LEDGER_READ, returns,
    sales_order as sales_order_permissions,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::returns::CustomerRefundRow;
use erp_sales::repository::SalesOrderExt;
use erp_workflow::DocumentRegistryExt;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::repository::prelude::*;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, Pagination, QueryFilter, Transactional, aggregate, mongo_ops};
use serde::Deserialize;
use validator::Validate;

use super::ReturnsReadService;
use super::customer_refund_list::{
    CustomerRefundListFacts, customer_refund_view_from_facts, enrich_customer_refund_sales_orders,
    map_customer_refund_list_page,
};
use super::dto::{CustomerRefundListParams, CustomerRefundView, PageView, SortDir};
use crate::sales_center::access::SalesAccess;
use crate::{Error, Result};

/// 客户退款列表筛选条件类型。
type CustomerRefundFilter = <mongodb::Database as ReturnsExt>::CustomerRefundFilter;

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

impl ReturnsReadService {
    // -----------------------------------------------------------------------

    /// 调用此入口时，分页查询客户退款列表（按财务整账资格或客户/销售数据范围执行记录级隔离）。
    pub async fn customer_refund_list(
        &self,
        actor: &AuditActor,
        params: &CustomerRefundListParams,
    ) -> Result<PageView<CustomerRefundView>> {
        let this = self.clone();
        let actor = actor.clone();
        let params = params.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { this.customer_refund_list_snapshot(&actor, &params, executor).await })
            })
            .await
    }

    // 处理客户退款时，授权、完整过滤及结果投影共用调用方快照。
    async fn customer_refund_list_snapshot(
        &self,
        actor: &AuditActor,
        params: &CustomerRefundListParams,
        executor: &mut dyn Executor,
    ) -> Result<PageView<CustomerRefundView>> {
        self.authorization
            .require(actor, &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_LIST, AccessTarget::Operation, executor)
            .await?;

        params.validate()?;
        let query = params.normalized()?;
        let filter = CustomerRefundFilter {
            refund_no: query.refund_no,
            customer_id: query.customer_id,
            sales_return_case_id: query.sales_return_case_id,
            sales_order_id: query.sales_order_id,
            status: query.status,
            page: query.paging.page,
            page_size: query.paging.page_size,
            sort_by: Some(query.paging.sort_by.to_string()),
            sort_ascending: matches!(query.paging.sort_dir, SortDir::Asc),
        };

        let mut base_match = filter.to_doc();
        if let Some(sales_order_id) = filter.sales_order_id.as_ref() {
            let Some(so_clause) = build_sales_order_refund_filter(&self.db, sales_order_id, executor).await?
            else {
                return Ok(PageView {
                    items: Vec::new(),
                    total: 0,
                    page: filter.page,
                    page_size: filter.page_size,
                });
            };
            base_match = combine_match_docs(base_match, so_clause);
        }

        let has_ledger_read =
            self.authorization.has_permission(actor, &FINANCE_LEDGER_READ, executor).await?;

        let (rows, total) = if has_ledger_read {
            query_customer_refund_page(&self.db, vec![doc! { "$match": base_match }], &filter, executor)
                .await?
        } else {
            let has_customer =
                self.authorization.has_permission(actor, &customer_permissions::LIST, executor).await?;
            let has_sales =
                self.authorization.has_permission(actor, &sales_order_permissions::LIST, executor).await?;
            let mut authorized_ids: HashSet<String> = HashSet::new();
            if has_customer {
                let compiled = self.authorization.query(actor, &customer_permissions::LIST, executor).await?;
                let mut pipeline = customer_scoped_refund_prefix(base_match.clone(), compiled.stages());
                pipeline.push(doc! { "$project": { "_id": 0, "id": 1 } });
                let matched = aggregate::rows::<RefundIdRow>(
                    &self.db.collection::<RefundIdRow>(Database::CUSTOMER_REFUNDS),
                    pipeline,
                    executor,
                )
                .await?;
                self.authorization.validate(&compiled, executor).await?;
                authorized_ids.extend(matched.into_iter().map(|row| row.id));
            }
            if has_sales {
                let access = SalesAccess::new(self.db.clone(), self.authorization.clone());
                let (sales_ctx, sales_scope) =
                    access.resolve(actor, &sales_order_permissions::LIST, executor).await?;
                let mut pipeline = sales_scoped_refund_prefix(base_match.clone(), &sales_scope.stages());
                pipeline.push(doc! { "$project": { "_id": 0, "id": 1 } });
                let matched = aggregate::rows::<RefundIdRow>(
                    &self.db.collection::<RefundIdRow>(Database::CUSTOMER_REFUNDS),
                    pipeline,
                    executor,
                )
                .await?;
                sales_ctx.validate(executor).await?;
                authorized_ids.extend(matched.into_iter().map(|row| row.id));
            }
            if authorized_ids.is_empty() {
                (Vec::new(), 0)
            } else {
                let id_list: Vec<String> = authorized_ids.into_iter().collect();
                let prefix = vec![doc! {
                    "$match": {
                        "id": { "$in": id_list },
                        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                    }
                }];
                query_customer_refund_page(&self.db, prefix, &filter, executor).await?
            }
        };

        let document_ids = rows.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
        let documents = self.db.business_documents().find_documents_by_ids(&document_ids, executor).await?;
        let case_ids = rows
            .iter()
            .filter_map(|row| row.sales_return_case_id.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let case_sales_orders = load_case_sales_order_ids(&self.db, &case_ids, executor).await?;
        let mut facts: Vec<CustomerRefundListFacts> =
            rows.into_iter().map(CustomerRefundListFacts::from).collect();
        enrich_customer_refund_sales_orders(&mut facts, &case_sales_orders);

        let items = map_customer_refund_list_page(facts, documents);
        Ok(PageView { items, total, page: filter.page, page_size: filter.page_size })
    }

    /// 读取客户退款详情（执行记录级数据范围校验，越权统一返回 NotFound 不泄露存在性）。
    pub async fn customer_refund_detail(&self, id: &str, actor: &AuditActor) -> Result<CustomerRefundView> {
        let this = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    this.authorization
                        .require(
                            &actor,
                            &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_DETAIL,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let refund = this
                        .db
                        .customer_refunds()
                        .find_by_id(&id, executor)
                        .await?
                        .ok_or_else(|| Error::NotFound("客户退款单不存在或无权查看".into()))?;
                    if !this.can_view_customer_refund(&refund, &actor, executor).await? {
                        return Err(Error::NotFound("客户退款单不存在或无权查看".into()));
                    }
                    this.load_customer_refund_view(&id, executor).await
                })
            })
            .await
    }

    async fn can_view_customer_refund(
        &self,
        refund: &erp_returns::entity::returns::CustomerRefund,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        if self.authorization.has_permission(actor, &FINANCE_LEDGER_READ, executor).await? {
            return Ok(true);
        }
        if self.authorization.has_permission(actor, &customer_permissions::DETAIL, executor).await? {
            match self
                .authorization
                .require(
                    actor,
                    &customer_permissions::DETAIL,
                    AccessTarget::record(refund.customer_id.as_ref())?,
                    executor,
                )
                .await
            {
                Ok(()) => return Ok(true),
                Err(IdentityError::Forbidden(_)) => {},
                Err(err) => return Err(err.into()),
            }
        }
        if self.authorization.has_permission(actor, &sales_order_permissions::DETAIL, executor).await? {
            let mut candidate_sales_orders: HashSet<String> = HashSet::new();
            if let Some(case_id) = refund.sales_return_case_id.as_ref()
                && let Some(case) =
                    self.db.sales_return_cases().find_by_id(case_id.as_ref(), executor).await?
            {
                candidate_sales_orders.insert(case.sales_order_id.to_string());
            }
            if let Some(receipt_id) = refund.original_receipt_id.as_ref() {
                let so_ids =
                    erp_finance::service::receivable::receipt_reversal::receipt_allocation_sales_order_ids(
                        &self.db, receipt_id, executor,
                    )
                    .await?;
                for so_id in so_ids {
                    candidate_sales_orders.insert(so_id.to_string());
                }
            }
            for so_id in candidate_sales_orders {
                match self
                    .authorization
                    .require(actor, &sales_order_permissions::DETAIL, AccessTarget::record(&so_id)?, executor)
                    .await
                {
                    Ok(()) => return Ok(true),
                    Err(IdentityError::Forbidden(_)) => {},
                    Err(err) => return Err(err.into()),
                }
            }
        }
        Ok(false)
    }

    // -----------------------------------------------------------------------
    // 私有视图装配
    // -----------------------------------------------------------------------

    /// 读取客户退款时，调用方必须先完成所属命令授权，并传入原执行器。
    /// 装配客户退款单视图。
    pub async fn load_customer_refund_view(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<CustomerRefundView> {
        Self::ensure_command_snapshot(executor)?;
        let id = id.to_owned();

        let refund = self
            .db
            .customer_refunds()
            .find_by_id(&id, executor)
            .await?
            .ok_or_else(|| Error::NotFound("客户退款单不存在".to_string()))?;
        let binding = super::approval::optional_approval_binding(&self.db, &id, executor).await?;
        let mut facts = CustomerRefundListFacts::from_refund(&refund);
        if let Some(case_id) = refund.sales_return_case_id.as_ref() {
            let case_sales_orders =
                load_case_sales_order_ids(&self.db, &[case_id.to_string()], executor).await?;
            enrich_customer_refund_sales_orders(std::slice::from_mut(&mut facts), &case_sales_orders);
        }

        let mut view = customer_refund_view_from_facts(facts, binding.as_ref());
        view.approval = super::approval::load_runtime(
            &self.db,
            DocumentType::CustomerRefund,
            &id,
            view.approval,
            executor,
        )
        .await?;
        Ok(view)
    }
}

async fn load_case_sales_order_ids(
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
    let skip = i64::try_from(filter.skip()).map_err(|_| Error::ValidationError("页码超出上限".into()))?;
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
