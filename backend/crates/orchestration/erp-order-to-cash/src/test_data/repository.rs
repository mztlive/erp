mod plan;

use erp_core::common::time::Instant;
use mongodb::bson::oid::ObjectId;
use mongodb::bson::{Bson, Document, doc};
use mongodb::options::FindOptions;
use mongodb::{Collection, Database};
use persistence_core::{Executor, isolation, mongo_ops};
pub(super) use plan::Plan;
use serde::{Deserialize, Serialize};

use super::{IsolationBatch, IsolationHistory, RECORD_LIMIT};
use crate::Result;
use crate::errors::messages::test_data as messages;

const COLLECTION: &str = "test_data_isolation_batches";
const PAGE_SIZE: u32 = 20;

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct BatchRecord {
    #[serde(rename = "_id")]
    pub(super) key: String,
    #[serde(flatten)]
    pub(super) summary: IsolationBatch,
    pub(super) targets: Vec<TargetGroup>,
    pub(super) token: String,
    pub(super) actor_id: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct TargetGroup {
    collection: String,
    ids: Vec<Bson>,
}

pub(super) fn preview_nonce() -> String {
    ObjectId::new().to_hex()
}

pub(super) fn normalize_nonce(value: &str) -> Option<String> {
    ObjectId::parse_str(value).ok().map(ObjectId::to_hex)
}

fn batches(db: &Database) -> Collection<BatchRecord> {
    db.collection(COLLECTION)
}

pub(super) async fn find_batch(
    db: &Database,
    batch: &str,
    executor: &mut dyn Executor,
) -> Result<Option<BatchRecord>> {
    Ok(mongo_ops::find_one(&batches(db), doc! { "_id": batch }, executor).await?)
}

pub(super) async fn save_batch(
    db: &Database,
    batch: &BatchRecord,
    executor: &mut dyn Executor,
) -> Result<()> {
    for group in &batch.targets {
        let result = mongo_ops::update_many(
            &db.collection::<Document>(&group.collection),
            doc! { "_id": { "$in": &group.ids } },
            doc! { "$set": { isolation::FIELD: &batch.key } },
            executor,
        )
        .await?;
        if result.modified_count != group.ids.len() as u64 {
            return Err(messages::preview_changed());
        }
    }
    mongo_ops::insert_one(&batches(db), batch, executor).await?;
    Ok(())
}

pub(super) async fn restore_batch(
    db: &Database,
    batch: &mut BatchRecord,
    actor: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    for group in &batch.targets {
        if !isolation::supports(&group.collection) {
            return Err(messages::restore_changed());
        }
        let restored =
            mongo_ops::restore_isolated(&db.collection(&group.collection), &group.ids, &batch.key, executor)
                .await?;
        if restored != group.ids.len() as u64 {
            return Err(messages::restore_changed());
        }
    }
    let at = Instant::now();
    let restored = mongo_ops::update_one(
        &batches(db),
        doc! { "_id": &batch.key, "restored_at": Bson::Null },
        doc! { "$set": { "restored_at": at.unix_secs(), "restored_by": actor } },
        false,
        executor,
    )
    .await?;
    if restored.modified_count != 1 {
        return Err(messages::restore_changed());
    }
    batch.summary.restored_at = Some(at);
    batch.summary.restored_by = Some(actor.into());
    Ok(())
}

pub(super) async fn list_batches(
    db: &Database,
    page: u32,
    executor: &mut dyn Executor,
) -> Result<IsolationHistory> {
    let collection = batches(db);
    let options = FindOptions::builder()
        .sort(doc! { "_id": -1 })
        .projection(doc! { "targets": 0, "token": 0, "actor_id": 0 })
        .skip(u64::from(page - 1) * u64::from(PAGE_SIZE))
        .limit(i64::from(PAGE_SIZE))
        .build();
    let items = mongo_ops::find_many(&collection.clone_with_type(), doc! {}, options, executor).await?;
    let total = mongo_ops::count_documents(&collection, doc! {}, executor).await?;
    Ok(IsolationHistory { items, total })
}

pub(super) async fn records(
    db: &Database,
    collection: &str,
    filter: Document,
    executor: &mut dyn Executor,
) -> Result<Vec<Document>> {
    let options = FindOptions::builder()
        .sort(doc! { "_id": 1 })
        .projection(doc! {
            "_id": 1, "id": 1, "version": 1, "updated_at": 1, "deleted_at": 1, "test_data_batch_id": 1,
            "order_no": 1, "inquiry_no": 1, "purchase_no": 1, "delivery_no": 1, "receipt_no": 1, "acceptance_no": 1,
            "fulfillment_no": 1, "document_no": 1, "document_type": 1, "source_identity_id": 1, "origin_system": 1,
            "status": 1, "inquiry_id": 1, "sales_order_id": 1, "purchase_order_id": 1,
            "fulfillment_progress": 1, "collection_progress": 1, "payment_progress": 1, "invoice_progress": 1,
            "sales_order_line_id": 1, "sales_order_revision_line_id": 1, "purchase_order_revision_line_id": 1,
            "entry_type": 1, "source_document_id": 1,
            "from_document_id": 1, "to_document_id": 1, "delivery_status": 1,
            "current_round_no": 1, "business_object_id": 1, "approval_node_execution_id": 1,
        })
        .limit((RECORD_LIMIT + 1) as i64)
        .build();
    let records =
        mongo_ops::find_many_including_isolated(&db.collection(collection), filter, options, executor)
            .await?;
    if records.len() > RECORD_LIMIT {
        return Err(messages::chain_too_large());
    }
    Ok(records)
}

pub(super) async fn exists(
    db: &Database,
    collection: &str,
    filter: Document,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let options = FindOptions::builder().limit(1).projection(doc! { "_id": 1 }).build();
    let records = mongo_ops::find_many_including_isolated(
        &db.collection::<Document>(collection),
        filter,
        options,
        executor,
    )
    .await?;
    Ok(!records.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_storage_preserves_physical_keys_for_restore() {
        let object_id = ObjectId::new();
        let batch = BatchRecord {
            key: "CS-1".into(),
            summary: IsolationBatch {
                id: "CS-1".into(),
                order_numbers: vec!["XS-1".into()],
                items: Vec::new(),
                reason: "演练".into(),
                isolated_by: "操作人".into(),
                isolated_at: Instant::from_unix_secs(3),
                restored_by: None,
                restored_at: None,
            },
            targets: vec![TargetGroup {
                collection: "sales_orders".into(),
                ids: vec![Bson::ObjectId(object_id)],
            }],
            token: "preview".into(),
            actor_id: "user".into(),
        };

        let encoded = persistence_core::persisted_document(&batch).unwrap();
        assert_eq!(encoded.get_str("_id").unwrap(), "CS-1");
        let summary: IsolationBatch = mongodb::bson::deserialize_from_document(encoded.clone()).unwrap();
        assert_eq!(summary.order_numbers, ["XS-1"]);
        let record: BatchRecord = mongodb::bson::deserialize_from_document(encoded).unwrap();
        assert_eq!(record.targets[0].ids, [Bson::ObjectId(object_id)]);
    }
}
