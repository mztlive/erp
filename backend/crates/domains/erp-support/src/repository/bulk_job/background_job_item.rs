//! `background_job_items` 列表投影行与仓储查询。

use std::collections::HashMap;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::bson::{Bson, Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, PageResult, Result, aggregate, mongo_ops};
use serde::{Deserialize, Serialize};

use crate::entity::bulk_job::{BackgroundJobId, BackgroundJobItem, ItemStatus, ItemStatusFilter};

/// 后台任务逐项结果投影行（列表接口只取必要字段，禁止返回整文档）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackgroundJobItemRow {
    /// 实体主键。
    pub id: String,
    /// 所属后台任务 ID（与查询过滤一致，投影已覆盖）。
    pub background_job_id: String,
    /// 稳定逐项序号。
    pub item_no: u32,
    /// 已有对象类型代码。
    pub object_type: Option<String>,
    /// 已有对象 ID。
    pub object_id: Option<String>,
    /// 导入工作表名。
    pub worksheet_name: Option<String>,
    /// 导入源行号。
    pub source_row_no: Option<u32>,
    /// 逐项执行结果（未执行为 `None`）。
    pub status: Option<ItemStatus>,
    /// 脱敏原因代码。
    pub result_code: Option<String>,
    /// 脱敏结果摘要。
    pub result_summary: Option<String>,
    /// 成功形成的对象类型代码。
    pub result_object_type: Option<String>,
    /// 成功形成的对象 ID。
    pub result_object_id: Option<String>,
}

/// 后台任务逐项集合仓储的域查询。
#[allow(async_fn_in_trait)]
pub trait BackgroundJobItemRepositoryExt {
    /// 分页检索任务逐项结果（投影查询）。
    /// 只返回 [`BackgroundJobItemRow`] 所需的逐项字段，不加载整文档；`status` 过滤覆盖 `idx_background_job_items_status`。
    /// 返回当前页逐项结果行与总数。
    /// `job_id` 为后台任务 ID；`status` 为逐项执行结果；`None` 表示不筛选。
    /// 沿用调用方执行器 `executor`。
    /// 传播 MongoDB 查询、游标读取或计数错误。
    async fn search_job_items(
        &self,
        job_id: &BackgroundJobId,
        status: Option<ItemStatusFilter>,
        page: u64,
        page_size: u32,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<BackgroundJobItemRow>>;

    /// 批量统计指定任务中结果待确认项（`status == "failed"` 且 `result_code == "outcome_unknown"`）数量。
    async fn count_unknown_by_jobs(
        &self,
        job_ids: &[BackgroundJobId],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, u64>>;

    /// 批量读取指定任务第 1 项（`item_no == 1`）的 `worksheet_name`，用于部分导入任务的文件名摘要。
    async fn first_worksheets_by_jobs(
        &self,
        job_ids: &[BackgroundJobId],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, String>>;
}

impl BackgroundJobItemRepositoryExt for persistence_core::Repository<'_, BackgroundJobItem> {
    async fn search_job_items(
        &self,
        job_id: &BackgroundJobId,
        status: Option<ItemStatusFilter>,
        page: u64,
        page_size: u32,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<BackgroundJobItemRow>> {
        let mut filter = doc! { "background_job_id": job_id.to_string() };
        if let Some(status) = status {
            let value = status.status().map_or(Bson::Null, |status| Bson::from(status.as_str()));
            filter.insert("status", value);
        }

        let options = FindOptions::builder()
            .sort(doc! { "item_no": 1 })
            .skip(job_items_skip(page, page_size))
            .limit(i64::from(page_size))
            .projection(job_item_projection())
            .build();
        let collection = self.collection().clone_with_type::<BackgroundJobItemRow>();

        let items = mongo_ops::find_many(&collection, filter.clone(), options, executor).await?;
        let total = mongo_ops::count_documents(&self.collection(), filter, executor).await?;
        Ok(PageResult { items, total: total as i64 })
    }

    async fn count_unknown_by_jobs(
        &self,
        job_ids: &[BackgroundJobId],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, u64>> {
        if job_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let pipeline = unknown_count_pipeline(job_ids);
        let collection = self.collection().clone_with_type::<UnknownCountRow>();
        let rows = aggregate::rows(&collection, pipeline, executor).await?;
        Ok(rows.into_iter().map(|row| (row.job_id, row.count)).collect())
    }

    async fn first_worksheets_by_jobs(
        &self,
        job_ids: &[BackgroundJobId],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, String>> {
        if job_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let filter = first_worksheet_filter(job_ids);
        let options =
            FindOptions::builder().projection(doc! { "background_job_id": 1, "worksheet_name": 1 }).build();
        let collection = self.collection().clone_with_type::<FirstWorksheetRow>();
        let rows = mongo_ops::find_many(&collection, filter, options, executor).await?;
        Ok(rows.into_iter().map(|row| (row.background_job_id, row.worksheet_name)).collect())
    }
}

#[derive(Debug, Deserialize)]
struct UnknownCountRow {
    #[serde(rename = "_id")]
    job_id: String,
    count: u64,
}

#[derive(Debug, Deserialize)]
struct FirstWorksheetRow {
    background_job_id: String,
    worksheet_name: String,
}

fn unknown_count_pipeline(job_ids: &[BackgroundJobId]) -> Vec<Document> {
    let ids = job_ids.iter().map(BackgroundJobId::as_ref).collect::<Vec<_>>();
    vec![
        doc! {
            "$match": {
                "background_job_id": { "$in": ids },
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "status": ItemStatus::Failed.as_str(),
                "result_code": "outcome_unknown",
            }
        },
        doc! {
            "$group": {
                "_id": "$background_job_id",
                "count": { "$sum": 1_i64 },
            }
        },
    ]
}

fn first_worksheet_filter(job_ids: &[BackgroundJobId]) -> Document {
    let ids = job_ids.iter().map(BackgroundJobId::as_ref).collect::<Vec<_>>();
    doc! {
        "background_job_id": { "$in": ids },
        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        "item_no": 1_i64,
        "worksheet_name": { "$type": "string" },
    }
}

// 后台任务逐项结果投影字段。
fn job_item_projection() -> Document {
    doc! {
        "id": 1,
        "background_job_id": 1,
        "item_no": 1,
        "object_type": 1,
        "object_id": 1,
        "worksheet_name": 1,
        "source_row_no": 1,
        "status": 1,
        "result_code": 1,
        "result_summary": 1,
        "result_object_type": 1,
        "result_object_id": 1,
    }
}

fn job_items_skip(page: u64, page_size: u32) -> u64 {
    page.saturating_sub(1).saturating_mul(u64::from(page_size))
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{Bson, doc};

    use super::{first_worksheet_filter, job_items_skip, unknown_count_pipeline};
    use crate::entity::bulk_job::BackgroundJobId;

    #[test]
    fn unknown_count_pipeline_matches_failed_outcome_unknown_and_groups_by_job() {
        let ids = [BackgroundJobId::new("job-1"), BackgroundJobId::new("job-2")];
        let pipeline = unknown_count_pipeline(&ids);
        assert_eq!(pipeline.len(), 2);
        let stage0 = pipeline[0].get_document("$match").unwrap();
        assert_eq!(stage0.get_str("status").unwrap(), "failed");
        assert_eq!(stage0.get_str("result_code").unwrap(), "outcome_unknown");
        assert_eq!(
            stage0.get_document("background_job_id").unwrap().get_array("$in").unwrap(),
            &vec![Bson::from("job-1"), Bson::from("job-2")]
        );
        assert_eq!(
            pipeline[1],
            doc! { "$group": { "_id": "$background_job_id", "count": { "$sum": 1_i64 } } }
        );
    }

    #[test]
    fn first_worksheet_filter_targets_item_no_one_with_string_worksheet() {
        let ids = [BackgroundJobId::new("job-9")];
        let filter = first_worksheet_filter(&ids);
        assert_eq!(filter.get_i64("item_no").unwrap(), 1);
        assert_eq!(filter.get_document("worksheet_name").unwrap().get_str("$type").unwrap(), "string");
    }

    #[test]
    fn job_items_skip_saturates_without_overflow_panic() {
        assert_eq!(job_items_skip(0, 20), 0);
        assert_eq!(job_items_skip(1, 20), 0);
        assert_eq!(job_items_skip(3, 20), 40);
        assert_eq!(job_items_skip(u64::MAX, 20), u64::MAX);
    }
}
