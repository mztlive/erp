//! 销售退货处理单查询先按读取用例提供的完整来源范围筛选，再投影身份、分页或统计。
use std::collections::{HashMap, HashSet};

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_query_error::Result;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, Pagination, aggregate, mongo_ops};
use serde::Deserialize;

use super::{SalesReturnCaseFilter, SalesReturnCaseRow};
use crate::dto::SalesReturnSiblingCaseSummary;
use crate::repository::ReturnsExt;
#[derive(Deserialize)]
struct CaseIdentity {
    id: String,
}

/// 返回来源范围中命中的身份。单张详情的候选阶段已限定一条。
pub async fn scoped_ids(
    db: &Database,
    mut stages: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    stages.push(doc! {"$project":{"_id":0,"id":1}});
    let rows =
        aggregate::rows(&db.collection::<CaseIdentity>(Database::SALES_RETURN_CASES), stages, executor)
            .await?;
    Ok(rows.into_iter().map(|row| row.id).collect())
}

/// 使用同一来源前缀统计匹配单据。
pub async fn scoped_count(db: &Database, stages: Vec<Document>, executor: &mut dyn Executor) -> Result<i64> {
    let total = aggregate::count(
        &db.collection::<SalesReturnCaseRow>(Database::SALES_RETURN_CASES),
        doc! {},
        stages,
        executor,
    )
    .await?;
    Ok(i64::try_from(total).unwrap_or(i64::MAX))
}

/// 按完整来源范围查询当前页。
pub async fn page_rows(
    db: &Database,
    filter: &SalesReturnCaseFilter,
    stages: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<Vec<SalesReturnCaseRow>> {
    Ok(aggregate::rows(
        &db.collection::<SalesReturnCaseRow>(Database::SALES_RETURN_CASES),
        page_pipeline(stages, filter)?,
        executor,
    )
    .await?)
}

#[derive(Deserialize)]
pub struct BatchMember {
    pub sales_order_id: String,
    pub application_batch_id: String,
    #[serde(flatten)]
    pub summary: SalesReturnSiblingCaseSummary,
}

pub async fn batch_members(
    db: &Database,
    groups: HashSet<(String, String)>,
    executor: &mut dyn Executor,
) -> Result<Vec<BatchMember>> {
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let groups: Vec<_> = groups
        .into_iter()
        .map(|(id, sales)| {
            doc! { "application_batch_id": id, "sales_order_id": sales }
        })
        .collect();
    Ok(aggregate::rows(
        &db.collection::<BatchMember>(Database::SALES_RETURN_CASES),
        vec![
            doc! { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "$or": groups } },
            doc! { "$sort": { "return_no": 1, "id": 1 } },
            doc! { "$project": {
                "_id": 0, "id": 1, "sales_order_id": 1, "application_batch_id": 1, "return_no": 1,
                "status": 1, "source_purchase_order_id": 1
            } },
        ],
        executor,
    )
    .await?)
}

fn page_pipeline(mut prefix: Vec<Document>, filter: &SalesReturnCaseFilter) -> Result<Vec<Document>> {
    let direction = if filter.sort_ascending { 1_i32 } else { -1_i32 };
    let field = filter
        .sort_by
        .as_deref()
        .filter(|field| ["discovered_at", "return_no", "created_at"].contains(field))
        .unwrap_or("created_at");
    let skip = i64::try_from(filter.skip()).map_err(|_| crate::query_errors::return_page_number_limit())?;
    let limit = filter.limit();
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
                "source_purchase_order_id": 1,
                "application_batch_id": 1,
                "supplier_recovery_waived_at": 1,
                "supplier_recovery_waived_by": 1,
                "supplier_recovery_waived_note": 1,
                "procurement_return_reason": 1,
                "acceptance_id": 1,
                "case_type": 1,
                "resolution_mode": 1,
                "reason": 1,
                "discovered_at": 1,
                "return_route": 1,
                "evidence_attachment_ids": 1,
                "void_reason": 1,
                "inspection_note": 1,
                "completion_note": 1,
                "version": 1,
                "created_at": 1,
            }
        },
    ]);
    Ok(prefix)
}

#[derive(Deserialize)]
struct CaseSalesOrderRow {
    id: String,
    sales_order_id: String,
}

/// 批量加载售后处理单 ID 到来源销售单 ID 的映射。
pub async fn load_case_sales_order_ids(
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

/// 找出指定销售单关联的全部未删除售后单身份。
pub async fn case_ids_for_sales_order(
    db: &Database,
    sales_order_id: &erp_core::ids::SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    let case_rows: Vec<CaseIdentity> = mongo_ops::find_many(
        &db.collection::<CaseIdentity>(Database::SALES_RETURN_CASES),
        doc! {
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            "sales_order_id": sales_order_id.as_ref(),
        },
        FindOptions::builder().projection(doc! { "_id": 0, "id": 1 }).build(),
        executor,
    )
    .await?;
    Ok(case_rows.into_iter().map(|row| row.id).collect())
}

/// 仓储/执行岗位对销售退货单的精确数据范围：
/// - `authorized_warehouse_ids`：调用方具备入仓验收权且在其仓库数据范围内的仓库 ID 列表（仅匹配关联该仓库的 `company_warehouse` 处理单）；
/// - `assigned_case_ids`：指派给当前账号的开放或历史售后相关 W10 待办所关联的 `sales_return_case_id` 列表。
///
/// 禁止任何全租户无条件 `company_warehouse` 或 `reship` 放行。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ReturnDutyScope {
    pub authorized_warehouse_ids: Vec<String>,
    pub assigned_case_ids: Vec<String>,
}

impl ReturnDutyScope {
    pub fn is_empty(&self) -> bool {
        self.authorized_warehouse_ids.is_empty() && self.assigned_case_ids.is_empty()
    }

    /// 核对单张处理单的采购、销售或履约职责，采用当前事务内编译的来源阶段。
    pub async fn contains_case(
        &self,
        db: &Database,
        id: &str,
        sales: Option<Document>,
        purchase: Option<Document>,
        delivery_warehouse: Document,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let base = doc! {"id":id, "deleted_at": NOT_DELETED_TIMESTAMP_BSON};
        let Some(mut stages) = self.authorized_prefix(base, None, sales, purchase, delivery_warehouse) else {
            return Ok(false);
        };
        stages.push(doc! {"$limit":1});
        Ok(!scoped_ids(db, stages, executor).await?.is_empty())
    }

    /// 组合拥有域产生的来源阶段，按其授权并集过滤售后单，再交付给分页或身份查询。
    pub fn authorized_prefix(
        &self,
        base_match: Document,
        customer: Option<Document>,
        sales: Option<Document>,
        purchase: Option<Document>,
        delivery_warehouse: Document,
    ) -> Option<Vec<Document>> {
        let mut stages = vec![doc! { "$match": base_match }];
        if let Some(lookup) = customer {
            stages.push(lookup);
            stages.push(doc! { "$match": { "__filter_customer_so.0": { "$exists": true } } });
            stages.push(doc! { "$unset": "__filter_customer_so" });
        }

        let mut or_clauses: Vec<Document> = Vec::new();
        let mut unset_fields: Vec<&'static str> = Vec::new();

        if let Some(lookup) = sales {
            stages.push(lookup);
            or_clauses.push(doc! { "__auth_sales_source.0": { "$exists": true } });
            unset_fields.push("__auth_sales_source");
        }

        if let Some(lookup) = purchase {
            stages.push(lookup);
            or_clauses.push(doc! { "__auth_purchase_source.0": { "$exists": true } });
            unset_fields.push("__auth_purchase_source");
        }

        if !self.authorized_warehouse_ids.is_empty() {
            stages.push(doc! {
            "$lookup": {
                "from": Database::SALES_RETURN_LINES,
                "let": { "case_id": "$id" },
                "pipeline": [
                    {
                        "$match": {
                            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                            "$expr": { "$eq": ["$sales_return_case_id", "$$case_id"] },
                        }
                    },
                    delivery_warehouse,
                    {
                        "$match": {
                            "$or": [
                                { "warehouse_id": { "$in": &self.authorized_warehouse_ids } },
                                { "__auth_src_delivery.warehouse_id": { "$in": &self.authorized_warehouse_ids } },
                            ]
                        }
                    },
                    { "$project": { "_id": 0, "id": 1 } },
                    { "$limit": 1 }
                ],
                "as": "__auth_warehouse_lines",
            }
        });
            or_clauses.push(doc! {
                "$and": [
                    { "return_route": crate::entity::returns::ReturnRoute::CompanyWarehouse.as_str() },
                    { "__auth_warehouse_lines.0": { "$exists": true } },
                ]
            });
            unset_fields.push("__auth_warehouse_lines");
        }

        if !self.assigned_case_ids.is_empty() {
            or_clauses.push(doc! { "id": { "$in": &self.assigned_case_ids } });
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
}
