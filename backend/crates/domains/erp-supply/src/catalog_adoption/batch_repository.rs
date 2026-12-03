//! 批次及逐项草稿使用独立集合，分页调度不依赖浏览器存活。

use std::collections::HashMap;

use mongodb::Database;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::indexes::{named_index, unique_index};
use persistence_core::{Executor, Repository, Result, aggregate, mongo_ops};
use serde::Deserialize;

use super::{
    BatchCounts, BatchItemStatus, CatalogAdoptionBatch, CatalogAdoptionBatchItem, ensure_preparation_indexes,
    ensure_work_indexes,
};

const BATCHES: &str = "supplier_catalog_adoption_batches";
const ITEMS: &str = "supplier_catalog_adoption_batch_items";

/// 作业批次仓储；更新统一使用 Repository 的实体版本 CAS。
pub trait BatchAdoptionExt {
    /// 取得批次仓储。
    /// 当前数据库的批次仓储。
    fn catalog_adoption_batches(&self) -> Repository<'_, CatalogAdoptionBatch>;

    /// 取得逐项草稿及冻结执行记录仓储。
    /// 当前数据库的批次行仓储。
    fn catalog_adoption_batch_items(&self) -> Repository<'_, CatalogAdoptionBatchItem>;
}

impl BatchAdoptionExt for Database {
    fn catalog_adoption_batches(&self) -> Repository<'_, CatalogAdoptionBatch> {
        Repository::new(self, BATCHES)
    }

    fn catalog_adoption_batch_items(&self) -> Repository<'_, CatalogAdoptionBatchItem> {
        Repository::new(self, ITEMS)
    }
}

/// 按稳定游标读取同一批次冻结成员，不截断或混入其他批次。
/// 按主键升序的至多一千行；调用方继续读取直到空页。
/// 数据库读取失败时向上传播错误。
/// `batch` 为已授权批次，`after` 为上一页最后行主键，`limit` 为页大小。
pub async fn batch_items(
    db: &Database,
    batch: &str,
    after: &str,
    limit: u32,
    executor: &mut dyn Executor,
) -> Result<Vec<CatalogAdoptionBatchItem>> {
    mongo_ops::find_many(
        &db.collection::<CatalogAdoptionBatchItem>(ITEMS),
        doc! {"batch_id":batch,"id":{"$gt":after},"deleted_at":0_i64},
        FindOptions::builder().sort(doc! {"id":1}).limit(i64::from(limit.clamp(1, 1000))).build(),
        executor,
    )
    .await
}

/// 按当前已授权连接读取可重开的批次摘要。
/// 最近二十个批次，不包含其他连接。
/// 数据库查询失败时向上传播错误。
/// `connection` 必须由流程重新验证权限和数据范围，`before` 为稳定主键游标。
pub async fn recent_batches(
    db: &Database,
    connection: &str,
    before: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<Vec<CatalogAdoptionBatch>> {
    let mut filter = doc! {"connection_id":connection,"$or":[{"selection_complete":true},{"preparation":{"$type":"object"}}],"deleted_at":0_i64};
    if let Some(before) = before {
        filter.insert("id", doc! {"$lt":before});
    }
    mongo_ops::find_many(
        &db.collection::<CatalogAdoptionBatch>(BATCHES),
        filter,
        FindOptions::builder().sort(doc! {"id":-1}).limit(20).build(),
        executor,
    )
    .await
}

/// 有界读取需要准备草稿或执行已确认入库的批次。
/// 稳定顺序的最多二十个准备任务或已确认执行任务。
/// 数据库查询失败时向上传播错误。
pub async fn runnable_batches(
    db: &Database,
    after: &str,
    executor: &mut dyn Executor,
) -> Result<Vec<CatalogAdoptionBatch>> {
    mongo_ops::find_many(
        &db.collection::<CatalogAdoptionBatch>(BATCHES),
        doc! {"$or":[{"submitted":true,"selection_complete":true,"execution_pending":true},{"preparation.status":{"$in":["QUEUED","PREPARING"]}},{"work.status":"RUNNING"}],"id":{"$gt":after},"deleted_at":0_i64},
        FindOptions::builder().sort(doc! {"id":1}).limit(20).build(),
        executor,
    )
    .await
}

/// 取得本批已明确确认且尚未领取的行。
/// 最多五十项；执行前须调用实体 begin 并 CAS 保存。
/// 数据库查询失败时向上传播错误。
/// `batch` 为调度流程已读取的批次；读取不代表领取成功。
pub async fn due_batch_items(
    db: &Database,
    batch: &str,
    executor: &mut dyn Executor,
) -> Result<Vec<CatalogAdoptionBatchItem>> {
    mongo_ops::find_many(
        &db.collection::<CatalogAdoptionBatchItem>(ITEMS),
        doc! {"batch_id":batch,"status":"READY","operation_id":{"$type":"string","$ne":""},"deleted_at":0_i64},
        FindOptions::builder().sort(doc! {"id":1}).limit(50).build(),
        executor,
    )
    .await
}

/// 判断本批是否存在正在执行或已经明确排队的行。
/// 命中处理中或带有效原操作号的就绪行时返回真；未知结果不计入。
/// 数据库查询失败时向上传播错误。
/// `batch` 为已授权批次，`executor` 沿用草稿操作的短事务。
pub async fn has_inflight_batch_items(
    db: &Database,
    batch: &str,
    executor: &mut dyn Executor,
) -> Result<bool> {
    db.catalog_adoption_batch_items()
        .exists(
            doc! {"batch_id":batch,"deleted_at":0_i64,"$or":[{"status":"PROCESSING"},{"status":"READY","operation_id":{"$type":"string","$ne":""}}]},
            executor,
        )
        .await
}

/// 读取需要查证原结果的行，禁止将中断操作重新当作待执行行。
/// 最多五十项未知结果或处理超时的原操作。
/// 数据库查询失败时向上传播错误。
/// `stale_before` 为超过允许处理时间的服务器时间，`batch` 为已授权批次，`after` 为上页最后行主键。
pub async fn uncertain_batch_items(
    db: &Database,
    batch: &str,
    after: &str,
    stale_before: i64,
    executor: &mut dyn Executor,
) -> Result<Vec<CatalogAdoptionBatchItem>> {
    mongo_ops::find_many(
        &db.collection::<CatalogAdoptionBatchItem>(ITEMS),
        doc! {"batch_id":batch,"id":{"$gt":after},"deleted_at":0_i64,"$or":[{"status":"UNKNOWN"},{"status":"PROCESSING","processing_started_at":{"$lte":stale_before}}]},
        FindOptions::builder().sort(doc! {"id":1}).limit(50).build(),
        executor,
    )
    .await
}

/// 登记独立批次、来源成员身份及后台任务扫描索引。
/// 全部增量索引创建成功。
/// 存量唯一冲突或数据库失败时返回错误。
pub async fn ensure_batch_indexes(db: &Database) -> Result<()> {
    db.collection::<Document>(BATCHES)
        .create_indexes([
            unique_index("uk_catalog_adoption_batch_id", doc! {"id":1}),
            unique_index("uk_catalog_adoption_batch_no", doc! {"batch_no":1}),
            named_index(
                "idx_catalog_adoption_batch_connection",
                doc! {"connection_id":1,"selection_complete":1,"id":-1},
            ),
            named_index("idx_catalog_adoption_batch_actor", doc! {"connection_id":1,"actor_id":1,"id":-1}),
            named_index(
                "idx_catalog_adoption_batch_actor_created",
                doc! {"actor_id":1,"created_at":-1,"id":-1},
            ),
            named_index(
                "idx_catalog_adoption_batch_runnable",
                doc! {"execution_pending":1,"selection_complete":1,"submitted":1,"id":1},
            ),
        ])
        .await?;

    db.collection::<Document>(ITEMS)
        .create_indexes([
            unique_index("uk_catalog_adoption_batch_item_id", doc! {"id":1}),
            unique_index("uk_catalog_adoption_batch_source", doc! {"batch_id":1,"source.id":1}),
            named_index("idx_catalog_adoption_batch_item_page", doc! {"batch_id":1,"id":1}),
            named_index("idx_catalog_adoption_batch_item_due", doc! {"batch_id":1,"status":1,"id":1}),
            named_index(
                "idx_catalog_adoption_batch_item_stale",
                doc! {"batch_id":1,"status":1,"processing_started_at":1},
            ),
        ])
        .await?;

    ensure_preparation_indexes(db).await?;
    ensure_work_indexes(db).await?;
    Ok(())
}

/// 在已授权批次中读取唯一来源 SKU 的草稿与冻结载荷。
/// 返回该批次唯一来源行；不存在时为空。
/// 数据库读取失败时向上传播错误。
/// `batch` 为流程已授权的批次，`source_item` 为冻结来源身份，`executor` 为当前事务。
pub async fn batch_item_by_source(
    db: &Database,
    batch: &str,
    source_item: &str,
    executor: &mut dyn Executor,
) -> Result<Option<CatalogAdoptionBatchItem>> {
    db.catalog_adoption_batch_items()
        .find_one(doc! {"batch_id":batch,"source.id":source_item}, executor)
        .await
}

/// 按发起人跨连接查询未删除的目录入库批次（按创建时间倒序、主键倒序）。
pub async fn list_batches_by_actor(
    db: &Database,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<Vec<CatalogAdoptionBatch>> {
    mongo_ops::find_many(
        &db.collection::<CatalogAdoptionBatch>(BATCHES),
        actor_batches_filter(actor_id),
        FindOptions::builder().sort(doc! { "created_at": -1, "id": -1 }).build(),
        executor,
    )
    .await
}

/// 按发起人与批次 ID 查询单条未删除的目录入库批次。
pub async fn find_batch_by_actor(
    db: &Database,
    actor_id: &str,
    batch_id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<CatalogAdoptionBatch>> {
    db.catalog_adoption_batches().find_one(doc! { "id": batch_id, "actor_id": actor_id }, executor).await
}

/// 按批次 ID 集合一次性聚合各批成员的互斥状态计数。
pub async fn batch_counts_by_batches(
    db: &Database,
    batch_ids: &[&str],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, BatchCounts>> {
    if batch_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let collection = db.collection::<BatchStatusCountRow>(ITEMS);
    let rows = aggregate::rows(&collection, batch_counts_pipeline(batch_ids), executor).await?;
    Ok(fold_batch_counts(rows))
}

#[derive(Debug, Deserialize)]
struct BatchStatusCountGroupId {
    batch_id: String,
    status: BatchItemStatus,
}

#[derive(Debug, Deserialize)]
struct BatchStatusCountRow {
    #[serde(rename = "_id")]
    key: BatchStatusCountGroupId,
    count: u64,
}

fn actor_batches_filter(actor_id: &str) -> Document {
    doc! { "actor_id": actor_id, "deleted_at": 0_i64 }
}

fn batch_counts_pipeline(batch_ids: &[&str]) -> Vec<Document> {
    vec![
        doc! { "$match": { "batch_id": { "$in": batch_ids }, "deleted_at": 0_i64 } },
        doc! {
            "$group": {
                "_id": { "batch_id": "$batch_id", "status": "$status" },
                "count": { "$sum": 1_i64 },
            }
        },
    ]
}

fn fold_batch_counts(rows: Vec<BatchStatusCountRow>) -> HashMap<String, BatchCounts> {
    let mut map: HashMap<String, BatchCounts> = HashMap::new();
    for row in rows {
        let count = usize::try_from(row.count).unwrap_or(usize::MAX);
        let entry = map.entry(row.key.batch_id).or_default();
        entry.total = entry.total.saturating_add(count);
        match row.key.status {
            BatchItemStatus::Draft => entry.draft = entry.draft.saturating_add(count),
            BatchItemStatus::Ready => entry.ready = entry.ready.saturating_add(count),
            BatchItemStatus::Processing => entry.processing = entry.processing.saturating_add(count),
            BatchItemStatus::Succeeded => entry.succeeded = entry.succeeded.saturating_add(count),
            BatchItemStatus::Failed => entry.failed = entry.failed.saturating_add(count),
            BatchItemStatus::Unknown => entry.unknown = entry.unknown.saturating_add(count),
            BatchItemStatus::Skipped => entry.skipped = entry.skipped.saturating_add(count),
            BatchItemStatus::Excluded => entry.excluded = entry.excluded.saturating_add(count),
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{Bson, doc};

    use super::{
        BatchStatusCountGroupId, BatchStatusCountRow, actor_batches_filter, batch_counts_pipeline,
        fold_batch_counts,
    };
    use crate::catalog_adoption::BatchItemStatus;

    #[test]
    fn batch_counts_pipeline_and_fold_accumulate_mutually_exclusive_statuses() {
        let pipeline = batch_counts_pipeline(&["b1", "b2"]);
        assert_eq!(pipeline.len(), 2);
        let stage0 = pipeline[0].get_document("$match").unwrap();
        assert_eq!(stage0.get_i64("deleted_at").unwrap(), 0);
        assert_eq!(
            stage0.get_document("batch_id").unwrap().get_array("$in").unwrap(),
            &vec![Bson::from("b1"), Bson::from("b2")]
        );
        assert_eq!(actor_batches_filter("actor-1"), doc! { "actor_id": "actor-1", "deleted_at": 0_i64 });

        let folded = fold_batch_counts(vec![
            BatchStatusCountRow {
                key: BatchStatusCountGroupId { batch_id: "b1".into(), status: BatchItemStatus::Succeeded },
                count: 4,
            },
            BatchStatusCountRow {
                key: BatchStatusCountGroupId { batch_id: "b1".into(), status: BatchItemStatus::Unknown },
                count: 2,
            },
            BatchStatusCountRow {
                key: BatchStatusCountGroupId { batch_id: "b1".into(), status: BatchItemStatus::Excluded },
                count: 1,
            },
        ]);
        let counts = &folded["b1"];
        assert_eq!(counts.total, 7);
        assert_eq!(counts.succeeded, 4);
        assert_eq!(counts.unknown, 2);
        assert_eq!(counts.excluded, 1);
    }
}
