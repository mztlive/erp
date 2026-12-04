//! 询价列表及来源反查，所有查询使用调用方提供的 Executor。
pub mod authorization;
mod scope;
use erp_core::common::time::Instant;
use mongodb::Database;
use mongodb::bson::{Document, doc, serialize_to_vec};
use mongodb::options::FindOptions;
use persistence_core::{Executor, PageResult, Result, aggregate, insert_literal_regex_filter, mongo_ops};
pub use scope::InquiryReadScope;
use serde::{Deserialize, Serialize};

use crate::Result as SalesResult;
use crate::entity::sales_inquiry::{InquiryStatus, SalesInquiry};
use crate::repository::SalesInquiryExt;

/// 询价列表排序方式。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InquiryListSort {
    #[default]
    CreatedDesc,
    DeadlineAsc,
    DeadlineDesc,
    UpdatedDesc,
}

/// 询价截止时间分桶筛选。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InquiryDeadlineBucket {
    Overdue,
    DueSoon,
    Unset,
}

/// 询价业务筛选；授权凭证由仓储入口独立接收。
#[derive(Debug, Clone)]
pub struct InquiryListFilter {
    pub owner_user_ids: Option<Vec<String>>,
    pub business_org_unit_ids: Option<Vec<String>>,
    pub inquiry_ids: Option<Vec<String>>,
    pub customer_id: Option<String>,
    pub status: Option<InquiryStatus>,
    pub q: Option<String>,
    pub sort: InquiryListSort,
    pub deadline_bucket: Option<InquiryDeadlineBucket>,
    pub as_of_secs: Option<i64>,
    pub page: u64,
    pub page_size: u32,
}

impl Default for InquiryListFilter {
    fn default() -> Self {
        Self {
            owner_user_ids: None,
            business_org_unit_ids: None,
            inquiry_ids: None,
            customer_id: None,
            status: None,
            q: None,
            sort: InquiryListSort::CreatedDesc,
            deadline_bucket: None,
            as_of_secs: None,
            page: 1,
            page_size: 20,
        }
    }
}

impl InquiryListFilter {
    /// 组装授权与业务筛选的交集，禁止关键字覆盖责任范围。
    /// 返回未删除、授权及查询条件交集。
    pub fn document(&self) -> Document {
        self.document_at(self.as_of_secs.unwrap_or_else(|| Instant::now().unix_secs()))
    }

    /// 按指定业务时间戳组装未删除、授权及查询条件交集。
    pub fn document_at(&self, now_secs: i64) -> Document {
        let mut parts = vec![doc! { "deleted_at": 0_i64 }];
        if let Some(ids) = &self.owner_user_ids {
            parts.push(doc! { "sales_owner_user_id": { "$in": ids } });
        }
        if let Some(ids) = &self.business_org_unit_ids {
            parts.push(doc! { "business_org_unit_id": { "$in": ids } });
        }
        if let Some(ids) = &self.inquiry_ids {
            parts.push(doc! { "id": { "$in": ids } });
        }
        if let Some(id) = &self.customer_id {
            parts.push(doc! { "customer_id": id });
        }
        if let Some(status) = self.status {
            if matches!(status, InquiryStatus::AwaitingProcurement | InquiryStatus::ProcurementProcessing) {
                parts.push(doc! { "status": { "$in": ["awaiting_procurement", "procurement_processing"] } });
            } else {
                parts.push(doc! { "status": status_string(status) });
            }
        }
        if let Some(bucket) = self.deadline_bucket {
            parts.push(deadline_bucket_filter(bucket, now_secs));
        }

        if let Some(q) = self.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            let mut no = Document::new();
            let mut customer = Document::new();
            insert_literal_regex_filter(&mut no, "inquiry_no", Some(q));
            insert_literal_regex_filter(&mut customer, "customer_name", Some(q));
            parts.push(doc! { "$or": [no, customer] });
        }
        doc! { "$and": parts }
    }
}

fn deadline_bucket_filter(bucket: InquiryDeadlineBucket, now_secs: i64) -> Document {
    match bucket {
        InquiryDeadlineBucket::Overdue => doc! {
            "deadline_at": { "$gt": 0_i64, "$lt": now_secs },
            "status": { "$nin": ["confirmed", "closed"] },
        },
        InquiryDeadlineBucket::DueSoon => doc! {
            "deadline_at": { "$gte": now_secs, "$lte": now_secs.saturating_add(3_i64 * 86_400) },
            "status": { "$nin": ["confirmed", "closed"] },
        },
        InquiryDeadlineBucket::Unset => doc! { "deadline_at": 0_i64 },
    }
}

fn sort_document(sort: InquiryListSort) -> Document {
    match sort {
        InquiryListSort::CreatedDesc => doc! { "created_at": -1_i32, "id": -1_i32 },
        InquiryListSort::UpdatedDesc => doc! { "updated_at": -1_i32, "id": -1_i32 },
        InquiryListSort::DeadlineDesc => doc! { "deadline_at": -1_i32, "created_at": -1_i32, "id": -1_i32 },
        InquiryListSort::DeadlineAsc => {
            doc! { "__deadline_missing": 1_i32, "deadline_at": 1_i32, "created_at": -1_i32, "id": -1_i32 }
        },
    }
}

fn deadline_asc_pipeline(prefix: Vec<Document>, filter: Document, skip: u64, limit: i64) -> Vec<Document> {
    let mut pipeline = prefix;
    pipeline.push(doc! { "$match": filter });
    pipeline.push(doc! {
        "$addFields": {
            "__deadline_missing": {
                "$cond": [{ "$lte": ["$deadline_at", 0_i64] }, 1_i32, 0_i32]
            }
        }
    });
    pipeline.push(doc! { "$sort": sort_document(InquiryListSort::DeadlineAsc) });
    if skip > 0 {
        pipeline.push(doc! { "$skip": i64::try_from(skip).unwrap_or(i64::MAX) });
    }
    if limit > 0 {
        pipeline.push(doc! { "$limit": limit });
    }
    pipeline.push(doc! { "$unset": "__deadline_missing" });
    pipeline
}

// 生成询价仓储条件前取与领域序列化一致的 `snake_case` 状态值，避免条件使用错误的字符串。
fn status_string(status: InquiryStatus) -> &'static str {
    match status {
        InquiryStatus::Draft => "draft",
        InquiryStatus::AwaitingProcurement => "awaiting_procurement",
        InquiryStatus::ProcurementProcessing => "procurement_processing",
        InquiryStatus::AwaitingSalesSupplement => "awaiting_sales_supplement",
        InquiryStatus::AwaitingSales => "awaiting_sales",
        InquiryStatus::Confirmed => "confirmed",
        InquiryStatus::Closed => "closed",
    }
}

/// 本域分页仓储不推断任何访问资格。
pub struct SalesInquiryRepository<'a> {
    db: &'a Database,
}

impl<'a> SalesInquiryRepository<'a> {
    /// 绑定本域数据库。
    /// 返回仓储。
    ///
    /// 输入约定：`db` 为目标数据库。
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// 创建有界询价聚合，不截断冻结历史。
    /// 结果：创建成功时返回空结果。
    /// 序列化后超过 14 MiB 或数据库写入失败时拒绝。
    ///
    /// 输入约定：`inquiry` 为已验证聚合；`executor` 为同一事务。
    pub async fn create(&self, inquiry: &SalesInquiry, executor: &mut dyn Executor) -> SalesResult<()> {
        ensure_document_size(inquiry)?;
        self.db.sales_inquiries().create(inquiry, executor).await?;
        Ok(())
    }

    /// 按版本条件更新有界询价聚合。
    /// 结果：更新成功时同步内存中的版本。
    /// 版本过期、聚合超过 14 MiB 或数据库失败时拒绝。
    ///
    /// 输入约定：`inquiry` 为同执行器内读取后修改的聚合。
    pub async fn update(&self, inquiry: &mut SalesInquiry, executor: &mut dyn Executor) -> SalesResult<()> {
        ensure_document_size(inquiry)?;
        self.db.sales_inquiries().update(inquiry, executor).await?;
        Ok(())
    }

    /// 按已授权范围稳定分页。
    /// 返回当前页和使用同一条件的总数。
    /// 失败条件：查询失败时返回存储错误。
    ///
    /// 输入约定：`filter` 包含授权文档及分页；`executor` 为事务执行器。
    pub async fn inquiry_list(
        &self,
        filter: &InquiryListFilter,
        access_scope: &InquiryReadScope,
        executor: &mut dyn Executor,
    ) -> SalesResult<PageResult<SalesInquiry>> {
        access_scope.ensure_current(executor)?;

        let document = filter.document();
        let size = u64::from(filter.page_size.clamp(1, 100));
        let skip = filter.page.max(1).saturating_sub(1).saturating_mul(size);
        let limit = i64::try_from(size).unwrap_or(100);
        let collection = self.db.sales_inquiries().collection();
        let items = match filter.sort {
            InquiryListSort::DeadlineAsc => {
                let pipeline =
                    deadline_asc_pipeline(access_scope.lookup_after(doc! {}), document.clone(), skip, limit);
                aggregate::rows(&collection, pipeline, executor).await?
            },
            sort => {
                aggregate::find(
                    &collection,
                    document.clone(),
                    FindOptions::builder().sort(sort_document(sort)).skip(skip).limit(limit).build(),
                    access_scope.lookup_after(doc! {}),
                    executor,
                )
                .await?
            },
        };
        let total =
            aggregate::count(&collection, document, access_scope.lookup_after(doc! {}), executor).await?;

        access_scope.ensure_current(executor)?;
        Ok(PageResult { items, total: i64::try_from(total).unwrap_or(i64::MAX) })
    }

    /// 按有界稳定身份集合读取询价，不从历史任务推断访问权。
    /// 返回全部匹配的未删除聚合，空输入不查库。
    /// 超过 10000 个身份或数据库读取失败时拒绝。
    ///
    /// 输入约定：`ids` 为调用方当前任务或来源证明的身份；`executor` 为同一执行器。
    pub async fn by_ids(
        &self,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> SalesResult<Vec<SalesInquiry>> {
        if ids.len() > 10_000 {
            return Err(crate::error::messages::sales_inquiry::inquiry_read_invalid());
        }
        Ok(self.db.sales_inquiries().list_active_by_ids(ids, executor).await?)
    }

    /// 查询同一费用单据关联的所有询价；单据费用最多 50 行。
    /// 返回关联聚合，含已释放来源供幂等核对。
    /// 失败条件：查询失败时返回存储错误。
    ///
    /// 输入约定：`source_document_id` 是采购或财务事实身份；`executor` 为同一事务。
    pub async fn fee_sources(
        &self,
        source_document_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesInquiry>> {
        mongo_ops::find_many(
            &self.db.sales_inquiries().collection(),
            doc! { "fee_ledger.source_document_id": source_document_id, "deleted_at": 0_i64 },
            FindOptions::builder().sort(doc! { "id": 1 }).limit(50).build(),
            executor,
        )
        .await
    }
}

// 写入询价聚合前检查 BSON 大小，给 MongoDB 元数据留出空间，不能通过截断已发布历史完成保存。
fn ensure_document_size(inquiry: &SalesInquiry) -> SalesResult<()> {
    let bytes = serialize_to_vec(inquiry)
        .map_err(|_| crate::error::messages::sales_inquiry::inquiry_unavailable())?;
    if bytes.len() > 14 * 1024 * 1024 {
        return Err(crate::error::messages::sales_inquiry::inquiry_blocked());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn processing_filter_includes_legacy_assignments_without_expanding_scope() {
        for status in [InquiryStatus::AwaitingProcurement, InquiryStatus::ProcurementProcessing] {
            let filter = InquiryListFilter { status: Some(status), ..Default::default() };
            let query = filter.document();
            let parts = query.get_array("$and").unwrap();
            assert_eq!(
                parts.last().unwrap().as_document().unwrap(),
                &doc! { "status": { "$in": ["awaiting_procurement", "procurement_processing"] } }
            );
        }

        let filter = InquiryListFilter { status: Some(InquiryStatus::AwaitingSales), ..Default::default() };
        let query = filter.document();
        assert_eq!(
            query.get_array("$and").unwrap().last().unwrap().as_document().unwrap(),
            &doc! { "status": "awaiting_sales" }
        );
    }

    #[test]
    fn search_stays_in_business_intersection() {
        let filter = InquiryListFilter {
            q: Some("SO.[1]".into()),
            customer_id: Some("c".into()),
            ..Default::default()
        };
        let query = filter.document();
        let parts = query.get_array("$and").unwrap();
        assert_eq!(parts[1].as_document().unwrap().get_str("customer_id").unwrap(), "c");
        let search = parts[2].as_document().unwrap().get_array("$or").unwrap();
        assert_eq!(
            search[0].as_document().unwrap().get_document("inquiry_no").unwrap().get_str("$regex").unwrap(),
            r"SO\.\[1\]"
        );
    }

    #[test]
    fn deadline_bucket_builds_expected_filter_documents() {
        let now = 1_700_000_000_i64;

        let overdue =
            InquiryListFilter { deadline_bucket: Some(InquiryDeadlineBucket::Overdue), ..Default::default() }
                .document_at(now);
        let overdue_parts = overdue.get_array("$and").unwrap();
        assert_eq!(
            overdue_parts.last().unwrap().as_document().unwrap(),
            &doc! {
                "deadline_at": { "$gt": 0_i64, "$lt": now },
                "status": { "$nin": ["confirmed", "closed"] },
            }
        );

        let due_soon =
            InquiryListFilter { deadline_bucket: Some(InquiryDeadlineBucket::DueSoon), ..Default::default() }
                .document_at(now);
        let due_soon_parts = due_soon.get_array("$and").unwrap();
        assert_eq!(
            due_soon_parts.last().unwrap().as_document().unwrap(),
            &doc! {
                "deadline_at": { "$gte": now, "$lte": now + 3 * 86_400 },
                "status": { "$nin": ["confirmed", "closed"] },
            }
        );

        let unset =
            InquiryListFilter { deadline_bucket: Some(InquiryDeadlineBucket::Unset), ..Default::default() }
                .document_at(now);
        let unset_parts = unset.get_array("$and").unwrap();
        assert_eq!(unset_parts.last().unwrap().as_document().unwrap(), &doc! { "deadline_at": 0_i64 });
    }

    #[test]
    fn sort_and_deadline_asc_pipeline_preserve_authorization_prefix() {
        assert_eq!(sort_document(InquiryListSort::CreatedDesc), doc! { "created_at": -1_i32, "id": -1_i32 });
        assert_eq!(sort_document(InquiryListSort::UpdatedDesc), doc! { "updated_at": -1_i32, "id": -1_i32 });
        assert_eq!(
            sort_document(InquiryListSort::DeadlineDesc),
            doc! { "deadline_at": -1_i32, "created_at": -1_i32, "id": -1_i32 }
        );

        let auth_stage = doc! { "$match": { "sales_owner_user_id": "u1" } };
        let filter_doc = doc! { "$and": [{ "deleted_at": 0_i64 }] };
        let pipeline = deadline_asc_pipeline(vec![auth_stage.clone()], filter_doc.clone(), 20, 50);

        assert_eq!(pipeline[0], auth_stage);
        assert_eq!(pipeline[1], doc! { "$match": filter_doc });
        assert_eq!(
            pipeline[2],
            doc! {
                "$addFields": {
                    "__deadline_missing": {
                        "$cond": [{ "$lte": ["$deadline_at", 0_i64] }, 1_i32, 0_i32]
                    }
                }
            }
        );
        assert_eq!(
            pipeline[3],
            doc! {
                "$sort": {
                    "__deadline_missing": 1_i32,
                    "deadline_at": 1_i32,
                    "created_at": -1_i32,
                    "id": -1_i32
                }
            }
        );
        assert_eq!(pipeline[4], doc! { "$skip": 20_i64 });
        assert_eq!(pipeline[5], doc! { "$limit": 50_i64 });
        assert_eq!(pipeline[6], doc! { "$unset": "__deadline_missing" });
    }
}
