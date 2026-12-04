//! 由责任人待办的主体与关联对象解析销售退货处理单。
use std::collections::HashSet;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::doc;
use mongodb::options::FindOptions;
use persistence_core::{Executor, Result, mongo_ops};
use serde::Deserialize;

use crate::WorkItemExt;
use crate::entity::work_item::WorkItemType;
/// 查询指派给指定用户的售后相关待办所关联的销售退货处理单 ID 列表。
pub async fn assigned_sales_return_case_ids(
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

#[cfg(test)]
mod tests {
    use super::*;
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
