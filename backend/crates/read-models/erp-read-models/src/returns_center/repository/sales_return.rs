//! 销售退货/履约异常处理单沿来源销售单、来源采购单、授权仓库范围或明确指派待办执行统一查询。
use std::collections::HashSet;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::PurchaseOrderId;
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::CompiledAccess;
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::purchase_order::scope::PurchaseReadScope;
use erp_returns::dto::SalesReturnSiblingCaseSummary;
use erp_returns::entity::returns::ReturnRoute;
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::returns::{SalesReturnCaseFilter, SalesReturnCaseRow};
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::sales_order::scope::SalesReadScope;
use erp_warehouse::WarehouseExt;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::WorkItemType;
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, PageResult, Pagination, QueryFilter, aggregate, mongo_ops};
use serde::Deserialize;

use crate::{Error, Result};

/// 仓储/执行岗位对销售退货单的精确数据范围：
/// - `authorized_warehouse_ids`：调用方具备入仓验收权且在其仓库数据范围内的仓库 ID 列表（仅匹配关联该仓库的 `company_warehouse` 处理单）；
/// - `assigned_case_ids`：指派给当前账号的开放或历史售后相关 W10 待办所关联的 `sales_return_case_id` 列表。
/// 禁止任何全租户无条件 `company_warehouse` 或 `reship` 放行。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(in crate::returns_center) struct ReturnDutyScope {
    pub authorized_warehouse_ids: Vec<String>,
    pub assigned_case_ids: Vec<String>,
}

impl ReturnDutyScope {
    pub(in crate::returns_center) fn is_empty(&self) -> bool {
        self.authorized_warehouse_ids.is_empty() && self.assigned_case_ids.is_empty()
    }
}

#[derive(Deserialize)]
struct CaseIdentity {
    id: String,
}

// 区分旧单缺少来源字段与已确认无采购来源的 BSON null。
#[derive(Deserialize)]
struct CaseProcurementSource {
    #[serde(default = "unclassified_procurement_source")]
    source_purchase_order_id: Bson,
}

fn unclassified_procurement_source() -> Bson {
    Bson::Undefined
}

pub(in crate::returns_center) async fn source_purchase_order_id(
    db: &Database,
    case_id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<PurchaseOrderId>> {
    if case_id.trim().is_empty() {
        return Err(Error::return_case_id_missing());
    }
    let collection = db.sales_return_cases().collection().clone_with_type::<CaseProcurementSource>();
    let rows = mongo_ops::find_many(
        &collection,
        doc! { "id": case_id, "deleted_at": NOT_DELETED_TIMESTAMP_BSON },
        FindOptions::builder().projection(doc! { "_id": 0, "source_purchase_order_id": 1 }).limit(1).build(),
        executor,
    )
    .await?;
    case_purchase_order_id(rows.into_iter().next())
}

fn case_purchase_order_id(row: Option<CaseProcurementSource>) -> Result<Option<PurchaseOrderId>> {
    let row = row.ok_or_else(Error::return_case_for_original_buyer_not_found)?;
    match row.source_purchase_order_id {
        Bson::Null => Ok(None),
        Bson::Undefined => Err(Error::return_procurement_source_unconfirmed()),
        Bson::String(id) if !id.is_empty() && id.trim() == id => Ok(Some(PurchaseOrderId::new(id))),
        _ => Err(Error::return_source_purchase_id_invalid()),
    }
}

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
    duty: &ReturnDutyScope,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    ensure_scopes_current(sales_scope, purchase_scope, executor)?;
    let Some(mut pipeline) = build_authorized_prefix(
        filter.to_doc(),
        filter.customer_id.as_deref(),
        sales_scope,
        purchase_scope,
        duty,
    ) else {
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
    let base = doc! { "id": id, "deleted_at": NOT_DELETED_TIMESTAMP_BSON };
    let Some(mut pipeline) = build_authorized_prefix(base, None, sales_scope, purchase_scope, duty) else {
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

#[derive(Deserialize)]
pub(in crate::returns_center) struct BatchMember {
    pub sales_order_id: String,
    pub application_batch_id: String,
    #[serde(flatten)]
    pub summary: SalesReturnSiblingCaseSummary,
}

pub(in crate::returns_center) async fn batch_members(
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
    let Some(mut pipeline) = build_authorized_prefix(base, None, None, purchase_scope, duty) else {
        return Ok(Vec::new());
    };
    pipeline.push(doc! { "$project": { "_id": 0, "id": 1 } });
    let rows = aggregate::rows::<CaseIdentity>(
        &db.collection::<CaseIdentity>(Database::SALES_RETURN_CASES),
        pipeline,
        executor,
    )
    .await?;
    ensure_scopes_current(None, purchase_scope, executor)?;
    Ok(rows.into_iter().map(|row| row.id).collect())
}

/// 按仓库授权凭证查询当前账号有权入仓验收的仓库 ID 列表。
pub(in crate::returns_center) async fn authorized_warehouse_ids(
    db: &Database,
    compiled: &CompiledAccess,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    compiled.ensure_current(executor)?;
    let mut pipeline = vec![doc! { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON } }];
    pipeline.extend_from_slice(compiled.stages());
    pipeline.push(doc! { "$project": { "_id": 0, "id": 1 } });
    let rows = aggregate::rows::<CaseIdentity>(
        &db.collection::<CaseIdentity>(<Database as WarehouseExt>::WAREHOUSES),
        pipeline,
        executor,
    )
    .await?;
    compiled.ensure_current(executor)?;
    Ok(rows.into_iter().map(|row| row.id).collect())
}

/// 查询指派给指定用户的售后相关待办所关联的销售退货处理单 ID 列表。
pub(in crate::returns_center) async fn assigned_sales_return_case_ids(
    db: &Database,
    owner_user_id: &str,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    let assigned_rows: Vec<WorkItemLinksRow> = mongo_ops::find_many(
        &db.collection::<WorkItemLinksRow>(<Database as WorkItemExt>::WORK_ITEMS),
        doc! {
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            "owner_user_id": owner_user_id,
            "$or": [
                {
                    "work_item_type": {
                        "$in": [
                            WorkItemType::SalesReturnWarehouseInspection.as_str(),
                            WorkItemType::SalesReturnReshipExecution.as_str(),
                            WorkItemType::PurchaseDirectReturn.as_str(),
                            WorkItemType::PurchaseReturnArrange.as_str(),
                            WorkItemType::SalesReturnCustomerRefund.as_str(),
                            WorkItemType::SalesReturnRedInvoice.as_str(),
                        ]
                    }
                },
                {
                    "work_item_type": WorkItemType::DocumentApproval.as_str(),
                    "business_object_type": "sales_return_case",
                }
            ]
        },
        FindOptions::builder()
            .projection(doc! {
                "_id": 0,
                "links": 1,
                "work_item_type": 1,
                "business_object_type": 1,
                "business_object_id": 1,
            })
            .build(),
        executor,
    )
    .await?;
    Ok(collect_assigned_case_ids(assigned_rows))
}

#[derive(Deserialize)]
struct WorkItemLinksRow {
    #[serde(default)]
    links: Vec<WorkItemLinkItem>,
    #[serde(default)]
    work_item_type: String,
    #[serde(default)]
    business_object_type: String,
    #[serde(default)]
    business_object_id: String,
}

#[derive(Deserialize)]
struct WorkItemLinkItem {
    object_type: String,
    object_id: String,
}

fn collect_assigned_case_ids(rows: Vec<WorkItemLinksRow>) -> Vec<String> {
    let mut assigned_case_ids: Vec<String> = Vec::new();
    let mut seen_cases: HashSet<String> = HashSet::new();
    for row in rows {
        if row.work_item_type == WorkItemType::DocumentApproval.as_str()
            && row.business_object_type == "sales_return_case"
            && !row.business_object_id.trim().is_empty()
            && seen_cases.insert(row.business_object_id.clone())
        {
            assigned_case_ids.push(row.business_object_id);
        }
        for link in row.links {
            if link.object_type == "sales_return_case" && seen_cases.insert(link.object_id.clone()) {
                assigned_case_ids.push(link.object_id);
            }
        }
    }
    assigned_case_ids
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
    let mut stages = vec![doc! { "$match": base_match }];
    if let Some(customer_id) = customer_id.map(str::trim).filter(|s| !s.is_empty()) {
        stages.push(doc! {
            "$lookup": {
                "from": Database::SALES_ORDERS,
                "let": { "sales_source_id": "$sales_order_id" },
                "pipeline": [
                    {
                        "$match": {
                            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                            "customer_id": customer_id,
                            "$expr": { "$eq": ["$id", "$$sales_source_id"] },
                        }
                    },
                    { "$project": { "_id": 0, "id": 1 } },
                    { "$limit": 1 }
                ],
                "as": "__filter_customer_so",
            }
        });
        stages.push(doc! { "$match": { "__filter_customer_so.0": { "$exists": true } } });
        stages.push(doc! { "$unset": "__filter_customer_so" });
    }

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

    if !duty.authorized_warehouse_ids.is_empty() {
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
                    {
                        "$lookup": {
                            "from": <Database as FulfillmentExt>::DELIVERIES,
                            "let": { "delivery_id": "$source_delivery_id" },
                            "pipeline": [
                                {
                                    "$match": {
                                        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                                        "$expr": { "$eq": ["$id", "$$delivery_id"] },
                                    }
                                },
                                { "$project": { "_id": 0, "warehouse_id": 1 } },
                                { "$limit": 1 }
                            ],
                            "as": "__auth_src_delivery",
                        }
                    },
                    {
                        "$match": {
                            "$or": [
                                { "warehouse_id": { "$in": &duty.authorized_warehouse_ids } },
                                { "__auth_src_delivery.warehouse_id": { "$in": &duty.authorized_warehouse_ids } },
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
                { "return_route": ReturnRoute::CompanyWarehouse.as_str() },
                { "__auth_warehouse_lines.0": { "$exists": true } },
            ]
        });
        unset_fields.push("__auth_warehouse_lines");
    }

    if !duty.assigned_case_ids.is_empty() {
        or_clauses.push(doc! { "id": { "$in": &duty.assigned_case_ids } });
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
    let skip = i64::try_from(filter.skip()).map_err(|_| Error::return_page_number_limit())?;
    let limit = i64::try_from(filter.limit()).map_err(|_| Error::return_page_size_limit())?;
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

#[cfg(test)]
mod tests {
    use mongodb::bson::{deserialize_from_slice, serialize_to_vec};

    use super::*;

    #[test]
    fn only_explicitly_confirmed_no_procurement_source_can_skip() {
        let decode = |document: Document| {
            deserialize_from_slice::<CaseProcurementSource>(&serialize_to_vec(&document).unwrap()).unwrap()
        };
        assert!(matches!(case_purchase_order_id(Some(decode(doc! {}))), Err(Error::ConflictError(_))));
        let own_stock = decode(doc! { "source_purchase_order_id": Bson::Null });
        assert_eq!(case_purchase_order_id(Some(own_stock)).unwrap(), None);
        assert_eq!(
            case_purchase_order_id(Some(decode(doc! { "source_purchase_order_id": "po-1" }))).unwrap(),
            Some(PurchaseOrderId::new("po-1"))
        );
        for malformed in [Bson::from(""), Bson::from("  "), Bson::from(" po-1 "), Bson::from(1)] {
            assert!(matches!(
                case_purchase_order_id(Some(decode(doc! { "source_purchase_order_id": malformed }))),
                Err(Error::ValidationError(_))
            ));
        }
        assert!(matches!(case_purchase_order_id(None), Err(Error::NotFound(_))));
    }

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

    #[test]
    fn collect_assigned_case_ids_extracts_document_approval_and_dedupes_with_links() {
        let rows = vec![
            WorkItemLinksRow {
                links: Vec::new(),
                work_item_type: WorkItemType::DocumentApproval.as_str().into(),
                business_object_type: "sales_return_case".into(),
                business_object_id: "case-approval-1".into(),
            },
            WorkItemLinksRow {
                links: Vec::new(),
                work_item_type: WorkItemType::DocumentApproval.as_str().into(),
                business_object_type: "purchase_order".into(),
                business_object_id: "po-other".into(),
            },
            WorkItemLinksRow {
                links: vec![
                    WorkItemLinkItem {
                        object_type: "sales_return_case".into(),
                        object_id: "case-approval-1".into(),
                    },
                    WorkItemLinkItem {
                        object_type: "sales_return_case".into(),
                        object_id: "case-link-2".into(),
                    },
                    WorkItemLinkItem { object_type: "sales_order".into(), object_id: "so-ignored".into() },
                ],
                work_item_type: WorkItemType::PurchaseReturnArrange.as_str().into(),
                business_object_type: "purchase_order".into(),
                business_object_id: "po-1".into(),
            },
        ];

        let ids = collect_assigned_case_ids(rows);
        assert_eq!(ids, vec!["case-approval-1", "case-link-2"]);
    }
}
