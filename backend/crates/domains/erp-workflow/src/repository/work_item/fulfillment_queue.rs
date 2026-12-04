//! 从当前账号的开放履约任务开始，先应用范围授权，再关联作业事实和计算分页。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_identity::CompiledAccess;
use erp_identity::entity::authorization::QueryOutput;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, aggregate};
use serde::de::DeserializeOwned;

use crate::WorkItemExt;
use crate::entity::work_item::{WorkItemStatus, WorkItemType};

/// 按开放任务与授权范围发起履约队列读取，最终分页和指标由同一个 facet 返回。
pub async fn page<T: DeserializeOwned + Send + Sync>(
    db: &Database,
    access: &CompiledAccess,
    owner_user_id: &str,
    operation_types: &[String],
    operation_id: Option<&str>,
    projection: Vec<Document>,
    executor: &mut dyn Executor,
) -> crate::Result<Vec<T>> {
    if access.model().resource != "work_item"
        || access.model().collection != Database::WORK_ITEMS
        || access.model().key.as_str() != "work_items"
        || access.model().output != QueryOutput::Object
    {
        return Err(crate::error::messages::work_item::queue_model_mismatch());
    }
    validate_projection(&projection)?;
    access.ensure_current(executor)?;
    let mut stages = scoped_tasks(owner_user_id, operation_types, operation_id, access.stages());
    stages.extend(projection);
    let rows =
        aggregate::rows(&db.work_items().collection().clone_with_type::<T>(), stages, executor).await?;
    access.ensure_current(executor)?;
    Ok(rows)
}

// 关联阶段只能逐行补齐或收窄已授权任务，最后一个阶段统一返回分页和计数。
fn validate_projection(stages: &[Document]) -> crate::Result<()> {
    let invalid = crate::error::messages::work_item::queue_projection_invalid;
    let (facet, joins) = stages.split_last().ok_or_else(invalid)?;
    if facet.len() != 1 || !joins.iter().all(|stage| supported(stage, &["$set", "$lookup", "$match"])) {
        return Err(invalid());
    }
    let pages = facet.get_document("$facet").map_err(|_| invalid())?;
    for page in pages.values() {
        for stage in page.as_array().ok_or_else(invalid)? {
            let stage = stage.as_document().ok_or_else(invalid)?;
            if !supported(stage, &["$sort", "$skip", "$limit", "$project", "$count", "$group"]) {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

fn supported(stage: &Document, operators: &[&str]) -> bool {
    stage.len() == 1 && stage.keys().all(|key| operators.contains(&key.as_str()))
}

fn scoped_tasks(
    owner_user_id: &str,
    operation_types: &[String],
    operation_id: Option<&str>,
    access_stages: &[Document],
) -> Vec<Document> {
    let mut matched = doc! {
        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        "status": WorkItemStatus::Open.as_str(),
        "work_item_type": WorkItemType::FulfillmentOperation.as_str(),
        "owner_user_id": owner_user_id,
        "$or": operation_contracts(operation_types),
    };
    if let Some(operation_id) = operation_id {
        matched.insert("business_object_id", operation_id);
    }
    let mut stages = vec![doc! {"$match": matched}];
    stages.extend_from_slice(access_stages);
    stages
}

fn operation_contracts(operation_types: &[String]) -> Vec<Document> {
    operation_types
        .iter()
        .filter_map(|operation_type| match operation_type.as_str() {
            "RECEIPT" => Some(doc! {
                "business_object_type": "purchase_receipt",
                "reason_code": "PURCHASE_RECEIPT_READY",
            }),
            "WAREHOUSE_SHIP" => Some(doc! {
                "business_object_type": "delivery",
                "reason_code": "WAREHOUSE_DELIVERY_READY",
            }),
            "SUPPLIER_DIRECT" => Some(doc! {
                "business_object_type": "delivery",
                "reason_code": "SUPPLIER_DIRECT_DELIVERY_READY",
            }),
            "ELECTRONIC" => Some(doc! {
                "business_object_type": "electronic_delivery",
                "reason_code": "ELECTRONIC_DELIVERY_READY",
            }),
            "SERVICE" => Some(doc! {
                "business_object_type": "service_fulfillment",
                "reason_code": "SERVICE_FULFILLMENT_READY",
            }),
            _ => None,
        })
        .collect()
}

/// 根据采购责任键和关联入库单查询开放任务，按创建时间和身份排序，多取一条供调用方判断超限。
pub async fn open_for_purchase(
    db: &Database,
    purchase_order_id: &str,
    receipt_ids: &[String],
    max_items: u32,
    executor: &mut dyn Executor,
) -> persistence_core::Result<Vec<crate::WorkItem>> {
    let filter = doc! {
        "work_item_type":WorkItemType::FulfillmentOperation.as_str(), "status":WorkItemStatus::Open.as_str(),
        "deleted_at":NOT_DELETED_TIMESTAMP_BSON, "$or":[
            {"responsibility_key":format!("purchase_order:{purchase_order_id}")},
            {"business_object_type":"purchase_receipt","business_object_id":{"$in":receipt_ids}}
        ]
    };
    persistence_core::mongo_ops::find_many(
        &db.work_items().collection(),
        filter,
        mongodb::options::FindOptions::builder()
            .sort(doc! {"created_at":1,"id":1})
            .limit(i64::from(max_items) + 1)
            .build(),
        executor,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn owned_open_tasks_and_authorization_precede_related_sources() {
        let deny = doc! {"$match":{"$expr":false}};
        let stages = scoped_tasks("user-1", &["RECEIPT".into()], Some("r-1"), std::slice::from_ref(&deny));
        let root = stages[0].get_document("$match").unwrap();
        assert_eq!(root.get_str("owner_user_id").unwrap(), "user-1");
        assert_eq!(root.get_str("work_item_type").unwrap(), "FULFILLMENT_OPERATION");
        assert_eq!(root.get_str("status").unwrap(), "OPEN");
        assert_eq!(root.get_str("business_object_id").unwrap(), "r-1");
        assert_eq!(stages[1], deny);
    }

    #[test]
    fn only_scoped_read_stages_can_precede_pagination() {
        let facet = doc! {"$facet":{"items":[]}};
        assert!(validate_projection(&[doc! {"$match":{}}, facet.clone()]).is_ok());
        for stage in [doc! {"$unionWith":"other"}, doc! {"$out":"other"}, doc! {"$merge":"other"}] {
            assert!(validate_projection(&[stage, facet.clone()]).is_err());
        }
        assert!(validate_projection(&[doc! {"$facet":{"items":[{"$unionWith":"other"}]}}]).is_err());
        assert!(validate_projection(&[]).is_err());
    }
}
