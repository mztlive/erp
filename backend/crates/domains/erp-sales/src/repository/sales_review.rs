//! 域 D14 `sales_review` 仓储：sales_change_order、sales_change_submission(+_line)。
//!
//! 旧采购确认、低毛利确认、卡券审批记录与变更复核集合已删除。

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::{SalesChangeOrderId, SalesChangeSubmissionId, SalesOrderId};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{
    Executor, PageResult, Pagination, QueryFilter, Repository, Result, aggregate, mongo_ops,
};
use serde::{Deserialize, Serialize};

use super::extensions::SalesReviewExt;
use crate::entity::sales_review::{
    SalesChangeOrder, SalesChangeOrderStatus, SalesChangeSubmission, SalesChangeSubmissionLine,
};
use crate::repository::owned::SalesChangeOrderRepository;
use crate::repository::sales_order::scope::SalesReadScope;

/// `sales_change_order` 集合名。
const SALES_CHANGE_ORDERS: &str = <mongodb::Database as SalesReviewExt>::SALES_CHANGE_ORDERS;
/// `sales_change_submission` 集合名。
const SALES_CHANGE_SUBMISSIONS: &str = <mongodb::Database as SalesReviewExt>::SALES_CHANGE_SUBMISSIONS;
/// `sales_change_submission_line` 集合名。
const SALES_CHANGE_SUBMISSION_LINES: &str =
    <mongodb::Database as SalesReviewExt>::SALES_CHANGE_SUBMISSION_LINES;

/// 销售变更单列表投影行。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SalesChangeOrderRow {
    /// 实体主键。
    pub id: String,
    /// 原销售单。
    pub sales_order_id: String,
    /// 发起时当前版本。
    pub base_revision_id: String,
    /// 变更类型。
    pub change_type: crate::entity::sales_review::SalesChangeType,
    /// 变更状态。
    pub status: SalesChangeOrderStatus,
    /// 当前不可变目标提交。
    pub current_submission_id: Option<String>,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
}

/// 销售变更单列表筛选条件。
#[derive(Debug, Clone)]
pub struct SalesChangeOrderFilter {
    /// 原销售单；`None` 表示不筛选。
    pub sales_order_id: Option<SalesOrderId>,
    /// 变更状态；`None` 表示不筛选。
    pub status: Option<SalesChangeOrderStatus>,
    /// 页码（1 起）。
    pub page: u64,
    /// 单页条数。
    pub page_size: u32,
    /// 排序字段（Service 层白名单校验后传入，默认 `created_at`）。
    pub sort_by: Option<String>,
    /// 是否升序；`false` 表示降序（默认）。
    pub sort_ascending: bool,
}

impl Default for SalesChangeOrderFilter {
    fn default() -> Self {
        Self {
            sales_order_id: None,
            status: None,
            page: 1,
            page_size: 20,
            sort_by: None,
            sort_ascending: false,
        }
    }
}

impl QueryFilter for SalesChangeOrderFilter {
    // 转换为 MongoDB 查询条件（自动追加未删除过滤）。
    //
    // 仅编译原销售单和变更状态；来源授权由仓储追加完整 identity 查询阶段。
    // 返回查询条件文档。
    fn to_doc(&self) -> Document {
        change_order_filter(
            self.sales_order_id.as_ref().map(ToString::to_string).as_deref(),
            self.status.map(|status| status.as_str()),
        )
    }
}

impl Pagination for SalesChangeOrderFilter {
    // 向仓储分页器交付筛选中的页码与每页条数。
    fn page_and_size(&self) -> (u64, u64) {
        (self.page, u64::from(self.page_size))
    }
}

/// 销售变更单集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesChangeOrderRepositoryExt {
    /// 分页检索销售变更单（投影查询）。
    /// 返回当前页投影行与满足筛选条件的总数。
    /// 传播数据库查询、游标读取或计数失败。
    ///
    /// 输入约定：
    /// - `filter`：筛选与分页条件
    async fn search_sales_change_orders(
        &self,
        filter: &SalesChangeOrderFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<SalesChangeOrderRow>>;

    /// 按实际来源销售单的完整授权查询变更分页与总数。
    /// 结果：仅包含来源存在且有权的变更单及匹配总数。
    /// 授权复验、查询或解码失败时拒绝。
    ///
    /// 输入约定：filter 为业务筛选，scope 为本次销售来源凭证，executor 为原读取事务。
    async fn search_authorized_sales_change_orders(
        &self,
        filter: &SalesChangeOrderFilter,
        scope: &SalesReadScope,
        executor: &mut dyn Executor,
    ) -> crate::Result<PageResult<SalesChangeOrderRow>>;

    /// 装载变更查询的有界身份与版本集合，用于跨页一致性校验。
    /// 结果：最多 10001 行；调用方必须整体拒绝超限。
    /// 传播数据库读取失败。
    /// 业务边界：版本集合必须与列表同一授权条件和筛选快照。
    ///
    /// 输入约定：
    /// - `filter`：变更业务筛选
    /// - `scope`：本次销售来源完整查询凭证
    async fn query_change_versions(
        &self,
        filter: &SalesChangeOrderFilter,
        scope: &SalesReadScope,
        executor: &mut dyn Executor,
    ) -> crate::Result<Vec<SalesChangeVersion>>;

    /// 按「销售单 + 基准版本」查找进行中变更单。
    /// 返回进行中变更单；无匹配时返回 `None`。
    /// 传播数据库查询失败。
    ///
    /// 输入约定：
    /// - `sales_order_id`：原销售单
    /// - `base_revision_id`：发起时当前版本
    async fn find_in_progress_by_order_and_base(
        &self,
        sales_order_id: &SalesOrderId,
        base_revision_id: &crate::entity::sales_order::SalesOrderRevisionId,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesChangeOrder>>;

    /// 判断同一销售单基准版本是否已有进行中变更。
    /// 结果：存在草稿、审批中或兼容历史进行中状态的变更单时返回 `true`。
    /// 传播数据库查询失败。
    ///
    /// 输入约定：
    /// - `sales_order_id`：原销售单
    /// - `base_revision_id`：发起时当前版本
    async fn has_in_progress_by_order_and_base(
        &self,
        sales_order_id: &SalesOrderId,
        base_revision_id: &crate::entity::sales_order::SalesOrderRevisionId,
        executor: &mut dyn Executor,
    ) -> Result<bool>;

    /// 检查指定销售单在给定时间点（含）之后是否已有已生效（`Effective`）的销售变更单。
    async fn has_effective_updated_since(
        &self,
        sales_order_id: &SalesOrderId,
        since_ts: u64,
        executor: &mut dyn Executor,
    ) -> Result<bool>;

    /// 读取指定销售单在给定时间点（含）之后已生效（`Effective`）的销售变更单，按 `(updated_at, id)` 升序返回。
    async fn list_effective_updated_since(
        &self,
        sales_order_id: &SalesOrderId,
        since_ts: u64,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesChangeOrder>>;
}

impl SalesChangeOrderRepositoryExt for Repository<'_, SalesChangeOrder> {
    async fn search_sales_change_orders(
        &self,
        filter: &SalesChangeOrderFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<SalesChangeOrderRow>> {
        let options = FindOptions::builder()
            .sort(sort_doc(filter.sort_by.as_deref(), filter.sort_ascending))
            .skip(filter.skip())
            .limit(filter.limit())
            .projection(sales_change_order_projection())
            .build();
        let collection = self.collection().clone_with_type::<SalesChangeOrderRow>();
        let items = mongo_ops::find_many(&collection, filter.to_doc(), options, executor).await?;
        let total = mongo_ops::count_documents(&self.collection(), filter.to_doc(), executor).await?;

        Ok(PageResult { items, total: total as i64 })
    }

    async fn search_authorized_sales_change_orders(
        &self,
        filter: &SalesChangeOrderFilter,
        scope: &SalesReadScope,
        executor: &mut dyn Executor,
    ) -> crate::Result<PageResult<SalesChangeOrderRow>> {
        scope.ensure_current(executor)?;

        let stages = authorized_change_stages(filter, scope.related_stages("sales_order_id"));
        let options = FindOptions::builder()
            .sort(sort_doc(filter.sort_by.as_deref(), filter.sort_ascending))
            .skip(filter.skip())
            .limit(filter.limit())
            .projection(sales_change_order_projection())
            .build();
        let items = aggregate::find(
            &self.collection().clone_with_type::<SalesChangeOrderRow>(),
            doc! {},
            options,
            stages.clone(),
            executor,
        )
        .await?;
        let total = aggregate::count(&self.collection(), doc! {}, stages, executor).await?;

        scope.ensure_current(executor)?;
        let total =
            i64::try_from(total).map_err(|_| crate::error::messages::sales_review::record_changed())?;
        Ok(PageResult { items, total })
    }

    async fn query_change_versions(
        &self,
        filter: &SalesChangeOrderFilter,
        scope: &SalesReadScope,
        executor: &mut dyn Executor,
    ) -> crate::Result<Vec<SalesChangeVersion>> {
        scope.ensure_current(executor)?;

        let versions = aggregate::find(
            &self.collection().clone_with_type::<SalesChangeVersion>(),
            doc! {},
            FindOptions::builder()
                .projection(doc! { "id": 1, "version": 1 })
                .sort(doc! { "id": 1 })
                .limit(10001)
                .build(),
            authorized_change_stages(filter, scope.related_stages("sales_order_id")),
            executor,
        )
        .await?;

        scope.ensure_current(executor)?;
        Ok(versions)
    }

    async fn find_in_progress_by_order_and_base(
        &self,
        sales_order_id: &SalesOrderId,
        base_revision_id: &crate::entity::sales_order::SalesOrderRevisionId,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesChangeOrder>> {
        self.find_one(
            doc! {
                "sales_order_id": sales_order_id.to_string(),
                "base_revision_id": base_revision_id.to_string(),
                "status": {
                    "$in": [
                        SalesChangeOrderStatus::Draft.as_str(),
                        SalesChangeOrderStatus::InApproval.as_str(),
                        SalesChangeOrderStatus::PendingImpactConfirmation.as_str(),
                        SalesChangeOrderStatus::PendingFinanceReview.as_str(),
                        SalesChangeOrderStatus::Rejected.as_str(),
                    ]
                },
            },
            executor,
        )
        .await
    }

    async fn has_in_progress_by_order_and_base(
        &self,
        sales_order_id: &SalesOrderId,
        base_revision_id: &crate::entity::sales_order::SalesOrderRevisionId,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        Ok(self
            .find_in_progress_by_order_and_base(sales_order_id, base_revision_id, executor)
            .await?
            .is_some())
    }

    async fn has_effective_updated_since(
        &self,
        sales_order_id: &SalesOrderId,
        since_ts: u64,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let rows = self
            .find_many(
                doc! {
                    "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                    "sales_order_id": sales_order_id.to_string(),
                    "status": SalesChangeOrderStatus::Effective.as_str(),
                },
                executor,
            )
            .await?;
        Ok(rows.into_iter().any(|change| change.base.updated_at >= since_ts))
    }

    async fn list_effective_updated_since(
        &self,
        sales_order_id: &SalesOrderId,
        since_ts: u64,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesChangeOrder>> {
        let mut rows: Vec<SalesChangeOrder> = self
            .find_many(
                doc! {
                    "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                    "sales_order_id": sales_order_id.to_string(),
                    "status": SalesChangeOrderStatus::Effective.as_str(),
                },
                executor,
            )
            .await?
            .into_iter()
            .filter(|change| change.base.updated_at >= since_ts)
            .collect();
        rows.sort_by(|a, b| (a.base.updated_at, &a.base.id).cmp(&(b.base.updated_at, &b.base.id)));
        Ok(rows)
    }
}

/// 销售变更提交集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesChangeSubmissionRepositoryExt {
    /// 批量读取指定变更单的全部有效提交，供审批历史摘要使用。
    /// 返回全部未删除提交；空集合返回空结果，不扫描全表。
    /// 传播数据库查询失败。
    ///
    /// 输入约定：`change_order_ids` 为父变更单身份集合；`executor` 决定事务上下文。
    async fn list_by_change_orders(
        &self,
        change_order_ids: &[SalesChangeOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesChangeSubmission>>;

    /// 列出销售变更单提交历史，新提交在前。
    /// 返回按提交序号倒序排列的全部变更提交。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `sales_change_order_id`：所属销售变更单
    async fn list_by_change_order_newest_first(
        &self,
        sales_change_order_id: &SalesChangeOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesChangeSubmission>>;

    /// 读取销售变更单最新提交序号。
    /// 返回最大的提交序号；尚无提交时返回 `0`。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `sales_change_order_id`：所属销售变更单
    async fn latest_submission_no_by_change_order(
        &self,
        sales_change_order_id: &SalesChangeOrderId,
        executor: &mut dyn Executor,
    ) -> Result<u32>;

    /// 按「变更单 + 提交序号」查找变更提交。
    /// 返回匹配的变更提交；无匹配时返回 `None`。
    /// 传播数据库查询失败。
    ///
    /// 输入约定：
    /// - `sales_change_order_id`：所属销售变更单
    /// - `submission_no`：提交序号
    async fn find_by_order_and_no(
        &self,
        sales_change_order_id: &SalesChangeOrderId,
        submission_no: u32,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesChangeSubmission>>;

    /// 按稳定 ID 读取销售变更岗位分离使用的提交事实。
    ///
    /// 工作项入口的历史名称；纯主键读取，直接委托基类单条查询。
    /// 返回未删除销售变更提交；不存在时返回 `None`。
    /// 传播数据库查询或反序列化失败。
    /// 调用边界：仅查询本仓储拥有的销售变更提交集合，不访问销售变更单集合。
    ///
    /// 输入约定：
    /// - `id`：销售变更提交 ID
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn find_work_item_sales_change_submission(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesChangeSubmission>>;
}

impl SalesChangeSubmissionRepositoryExt for Repository<'_, SalesChangeSubmission> {
    async fn list_by_change_orders(
        &self,
        change_order_ids: &[SalesChangeOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesChangeSubmission>> {
        if change_order_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids = change_order_ids.iter().map(ToString::to_string).collect::<Vec<_>>();
        self.find_many(
            doc! { "sales_change_order_id": { "$in": ids }, "deleted_at": NOT_DELETED_TIMESTAMP_BSON },
            executor,
        )
        .await
    }

    async fn list_by_change_order_newest_first(
        &self,
        sales_change_order_id: &SalesChangeOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesChangeSubmission>> {
        self.find_many_sorted(
            doc! { "sales_change_order_id": sales_change_order_id.to_string() },
            doc! { "submission_no": -1 },
            executor,
        )
        .await
    }

    async fn latest_submission_no_by_change_order(
        &self,
        sales_change_order_id: &SalesChangeOrderId,
        executor: &mut dyn Executor,
    ) -> Result<u32> {
        Ok(self
            .list_by_change_order_newest_first(sales_change_order_id, executor)
            .await?
            .first()
            .map(|submission| submission.submission_no)
            .unwrap_or(0))
    }

    async fn find_by_order_and_no(
        &self,
        sales_change_order_id: &SalesChangeOrderId,
        submission_no: u32,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesChangeSubmission>> {
        self.find_one(
            doc! {
                "sales_change_order_id": sales_change_order_id.to_string(),
                "submission_no": submission_no as i32,
            },
            executor,
        )
        .await
    }

    async fn find_work_item_sales_change_submission(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesChangeSubmission>> {
        self.find_by_id(id, executor).await
    }
}

/// 销售变更提交明细集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesChangeSubmissionLineRepositoryExt {
    /// 批量列出多个变更提交的全部明细。
    /// 返回全部匹配明细；调用方按提交和行号分组排序。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `submission_ids`：所属变更提交集合
    async fn list_lines_by_submissions(
        &self,
        submission_ids: &[SalesChangeSubmissionId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesChangeSubmissionLine>>;

    /// 列出变更提交的全部明细（按行号升序）。
    /// 返回按行号升序的变更提交明细列表。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `submission_id`：所属变更提交
    async fn list_lines_by_submission(
        &self,
        submission_id: &SalesChangeSubmissionId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesChangeSubmissionLine>>;
}

impl SalesChangeSubmissionLineRepositoryExt for Repository<'_, SalesChangeSubmissionLine> {
    async fn list_lines_by_submissions(
        &self,
        submission_ids: &[SalesChangeSubmissionId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesChangeSubmissionLine>> {
        if submission_ids.is_empty() {
            return Ok(Vec::new());
        }
        self.find_many(
            doc! {
                "sales_change_submission_id": {
                    "$in": submission_ids.iter().map(ToString::to_string).collect::<Vec<_>>()
                }
            },
            executor,
        )
        .await
    }

    async fn list_lines_by_submission(
        &self,
        submission_id: &SalesChangeSubmissionId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesChangeSubmissionLine>> {
        self.find_many_sorted(
            doc! { "sales_change_submission_id": submission_id.to_string() },
            doc! { "line_no": 1 },
            executor,
        )
        .await
    }
}

/// D14 域专用仓储：跨集合、多步骤且必须位于事务内的聚合写入。
pub struct SalesReviewRepository<'a> {
    db: &'a Database,
}

impl<'a> SalesReviewRepository<'a> {
    /// 将本领域的集合访问器绑定到当前 MongoDB 数据库，构造时不读写集合。
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// 发起销售变更影响确认：写入不可变变更提交并把变更单推进到待影响确认。
    /// 结果：变更提交、明细写入且变更单更新成功时无返回值。
    /// 当唯一索引冲突、乐观锁冲突或 MongoDB 写入失败时返回错误。
    ///
    /// 输入约定：
    /// - `change_order`：已迁移到待影响确认的变更单
    /// - `submission`：不可变变更提交头
    /// - `lines`：不可变变更提交明细
    /// - `executor`：数据访问执行器，必须位于事务中
    pub async fn submit_sales_change(
        &self,
        change_order: &mut SalesChangeOrder,
        submission: &SalesChangeSubmission,
        lines: &[SalesChangeSubmissionLine],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        mongo_ops::insert_one(
            &self.db.collection::<SalesChangeSubmission>(SALES_CHANGE_SUBMISSIONS),
            submission,
            executor,
        )
        .await?;
        mongo_ops::insert_many(
            &self.db.collection::<SalesChangeSubmissionLine>(SALES_CHANGE_SUBMISSION_LINES),
            lines,
            executor,
        )
        .await?;

        SalesChangeOrderRepository::new(self.db, SALES_CHANGE_ORDERS).update(change_order, executor).await
    }
}

// 构建排序文档。
// 返回排序条件文档。
//
// 输入约定：
// - `sort_by`：排序字段；`None` 时默认 `created_at`
// - `sort_ascending`：升序为 `true`，降序为 `false`
fn sort_doc(sort_by: Option<&str>, sort_ascending: bool) -> Document {
    let direction = if sort_ascending { 1 } else { -1 };
    doc! { sort_by.unwrap_or("created_at"): direction }
}

/// 跨页校验使用的变更单身份和版本，不包含展示字段。
#[derive(Debug, serde::Deserialize, Hash)]
pub struct SalesChangeVersion {
    /// 变更单主键。
    pub id: String,
    /// 乐观锁版本。
    pub version: u64,
}

// 为变更列表构造业务条件；仓储须在计数、分页与版本扫描上限之前按实际来源授权。
fn change_order_filter(sales_order_id: Option<&str>, status: Option<&str>) -> Document {
    let mut filter = doc! { "deleted_at": NOT_DELETED_TIMESTAMP_BSON };
    if let Some(status) = status {
        filter.insert("status", status);
    }
    if let Some(id) = sales_order_id {
        filter.insert("sales_order_id", id);
    }
    filter
}

fn authorized_change_stages(filter: &SalesChangeOrderFilter, authorization: Vec<Document>) -> Vec<Document> {
    let mut stages = vec![doc! {"$match": filter.to_doc()}];
    stages.extend(authorization);
    stages
}

// 限定销售变更单列表查询返回的字段，避免读出列表不需要的完整实体。
// 返回投影条件文档。
fn sales_change_order_projection() -> Document {
    doc! {
        "id": 1,
        "sales_order_id": 1,
        "base_revision_id": 1,
        "change_type": 1,
        "status": 1,
        "current_submission_id": 1,
        "version": 1,
        "created_at": 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sales_change_order_filter_applies_order_and_status() {
        let filter = SalesChangeOrderFilter {
            sales_order_id: Some(SalesOrderId::new("o-1")),
            status: Some(SalesChangeOrderStatus::Draft),
            page: 1,
            page_size: 20,
            sort_by: None,
            sort_ascending: false,
        };

        let document = filter.to_doc();
        assert_eq!(document.get_str("sales_order_id").unwrap(), "o-1");
        assert_eq!(document.get_str("status").unwrap(), "DRAFT");
    }

    #[test]
    fn change_query_filters_actual_sources_before_full_authorization() {
        let filter = SalesChangeOrderFilter {
            sales_order_id: Some(SalesOrderId::new("so-1")),
            status: Some(SalesChangeOrderStatus::Draft),
            ..Default::default()
        };

        let pipeline = authorized_change_stages(&filter, vec![doc! {"$match": {"authorized_source": true}}]);
        assert_eq!(
            pipeline[0],
            doc! {"$match": {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "status": "DRAFT", "sales_order_id": "so-1"
            }}
        );
        assert_eq!(pipeline[1], doc! {"$match": {"authorized_source": true}});
        assert!(pipeline.iter().all(|stage| !stage.contains_key("$limit")));
    }

    #[test]
    fn sort_doc_defaults_to_created_at_descending() {
        assert_eq!(sort_doc(None, false), doc! { "created_at": -1 });
        assert_eq!(sort_doc(Some("status"), true), doc! { "status": 1 });
    }
}
