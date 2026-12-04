//! 履约责任队列聚合管道：WorkItem 权限范围与四类履约草稿关联。

use erp_finance::repository::fulfillment_queue::payments_lookup;
use erp_fulfillment::repository::fulfillment_queue::{
    delivery_lookup, electronic_delivery_lookup, purchase_receipt_lookup, service_fulfillment_lookup,
};
use erp_procurement::repository::fulfillment_queue::{purchase_order_lookup, revision_lookup};
use erp_sales::repository::fulfillment_queue::sales_order_lookup;
use erp_warehouse::repository::fulfillment_queue::warehouse_lookup;
use mongodb::bson::{Document, doc};
use persistence_core::Result;

use super::page::{append_optional_filters, page_facet};
use super::{FulfillmentQueueFilter, prepayment};
use crate::errors::queue;

// 生成履约责任队列聚合管道。
//
// 调用参数：
// * `filter` - 已由 Service 校验的筛选和分页
//
// 返回从开放 WorkItem 出发、筛选后一次性分页的聚合阶段。
//
// 分页偏移超出 MongoDB 可表示范围时返回错误。
pub(super) fn page_projection(filter: &FulfillmentQueueFilter) -> Result<Vec<Document>> {
    let offset = i64::try_from(filter.offset).map_err(|_| queue::fulfillment_queue_offset_overflow())?;
    let mut stages = operation_stages();
    stages.extend(source_stages());
    stages.extend(context_stages());
    append_optional_filters(&mut stages, filter);
    stages.push(page_facet(offset, i64::from(filter.page_size)));
    Ok(stages)
}

// 组装履约责任队列的聚合管道时，关联履约草稿并核验冻结任务身份。
fn operation_stages() -> Vec<Document> {
    vec![
        purchase_receipt_lookup(),
        delivery_lookup(),
        electronic_delivery_lookup(),
        service_fulfillment_lookup(),
        doc! {
            "$set": {
                "operation": {
                    "$arrayElemAt": [
                        {
                            "$concatArrays": [
                                "$_purchase_receipt",
                                "$_delivery",
                                "$_electronic_delivery",
                                "$_service_fulfillment",
                            ]
                        },
                        0,
                    ]
                }
            }
        },
        doc! {
            "$match": {
                "operation": { "$type": "object" },
                "$expr": {
                    "$and": [
                        { "$eq": ["$reason_code", "$operation.expected_reason_code"] },
                        { "$eq": ["$owner_role", "$operation.expected_owner_role"] },
                        { "$eq": ["$responsibility_key", "$operation.expected_responsibility_key"] },
                        { "$eq": ["$subject_version", { "$toString": "$operation.edit_version" }] },
                    ]
                }
            }
        },
    ]
}

// 组装履约责任队列的聚合管道时，读取来源采购、销售、仓库及付款门槛事实。
fn source_stages() -> Vec<Document> {
    vec![
        purchase_order_lookup(),
        doc! {
            "$set": {
                "_purchase_order": { "$arrayElemAt": ["$_purchase_orders", 0] },
                "_source_sales_order_id": {
                    "$ifNull": [
                        "$operation.sales_order_id",
                        { "$arrayElemAt": ["$_purchase_orders.sales_order_id", 0] },
                    ]
                }
            }
        },
        revision_lookup(),
        payments_lookup(),
        prepayment::facts(),
        sales_order_lookup(),
        warehouse_lookup(),
    ]
}

// 组装履约责任队列的聚合管道时，核验责任组织并计算付款放行与排序字段。
fn context_stages() -> Vec<Document> {
    vec![
        doc! {
            "$set": {
                "_sales_order": { "$arrayElemAt": ["$_sales_orders", 0] },
                "_warehouse": { "$arrayElemAt": ["$_warehouses", 0] },
                "_expected_owner_organization_id": {
                    "$cond": [
                        { "$in": ["$operation.operation_type", ["RECEIPT", "WAREHOUSE_SHIP"]] },
                        "$operation.warehouse_id",
                        { "$arrayElemAt": ["$_sales_orders.settlement_party_id", 0] },
                    ]
                },
                "gate_state": prepayment::state(),
                "_priority_rank": {
                    "$switch": {
                        "branches": [
                            { "case": { "$eq": ["$priority", "urgent"] }, "then": 4 },
                            { "case": { "$eq": ["$priority", "high"] }, "then": 3 },
                            { "case": { "$eq": ["$priority", "normal"] }, "then": 2 },
                        ],
                        "default": 1,
                    }
                }
            }
        },
        doc! {
            "$match": {
                "$expr": { "$eq": ["$owner_organization_id", "$_expected_owner_organization_id"] }
            }
        },
    ]
}

#[cfg(test)]
mod tests {

    use super::super::FulfillmentQueueFilter;
    use super::page_projection;

    #[test]
    fn projection_joins_operation_sources_and_returns_one_facet() {
        let pipeline = page_projection(
            &FulfillmentQueueFilter::new("user-1".to_string())
                .with_operation_types(vec![
                    "RECEIPT".to_string(),
                    "WAREHOUSE_SHIP".to_string(),
                    "SUPPLIER_DIRECT".to_string(),
                    "ELECTRONIC".to_string(),
                    "SERVICE".to_string(),
                ])
                .with_scope(None, Some("sales-1".to_string()), None, Some("warehouse-1".to_string()))
                .with_conditions(
                    Some("SO.1".to_string()),
                    Some(1_700_000_000),
                    Some(1_800_000_000),
                    Some("SATISFIED".to_string()),
                )
                .with_paging(20, 20),
        )
        .expect("测试分页应有效");
        let rendered = format!("{pipeline:?}");
        assert!(rendered.contains("purchase_receipts"));
        assert!(rendered.contains("electronic_deliveries"));
        assert!(rendered.contains("service_fulfillments"));
        assert!(rendered.contains("purchase_orders"));
        assert!(rendered.contains("sales_orders"));
        assert!(rendered.contains("warehouses"));
        assert!(rendered.contains("$facet"));
        assert!(rendered.contains("metrics"));
        assert!(rendered.contains("warehouses"));
        assert!(rendered.contains("SO\\\\.1"), "检索词必须按字面量转义");

        let keyword = pipeline
            .iter()
            .filter_map(|stage| stage.get_document("$match").ok())
            .filter_map(|matched| matched.get_array("$or").ok())
            .next_back()
            .unwrap();
        let fields = keyword.iter().flat_map(|value| value.as_document().unwrap().keys()).collect::<Vec<_>>();
        assert_eq!(fields, ["id", "operation.operation_id"]);
    }

    #[test]
    fn unknown_operation_type_fails_closed_in_initial_match() {
        let pipeline = page_projection(
            &FulfillmentQueueFilter::new("user-1".to_string())
                .with_operation_types(vec!["UNKNOWN".to_string()]),
        )
        .expect("测试分页应有效");
        let rendered = format!("{pipeline:?}");
        assert!(rendered.contains("Array([])"));
    }
    #[test]
    fn missing_authorization_is_rejected() {
        assert!(FulfillmentQueueFilter::new("user-1".into()).access().is_err());
    }
}
