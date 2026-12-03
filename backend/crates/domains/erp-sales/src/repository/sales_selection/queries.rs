//! 选品集合仓储的域查询扩展。

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::options::FindOptions;
use persistence_core::{Repository, mongo_ops};

use crate::entity::sales_selection::{
    SalesSelectionBooklet, SalesSelectionDisplayItem, SalesSelectionIdempotency, SalesSelectionPoolMember,
    SalesSelectionPrepareTask, SalesSelectionProposal, SalesSelectionProposalDisplayLine,
    SalesSelectionProposalSkuLine, SalesSelectionSession,
};

/// 选品册集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesSelectionBookletRepositoryExt {
    /// 按令牌哈希查找选品册。
    /// 结果：存在时返回选品册。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `token_hash`：令牌哈希
    async fn find_by_token_hash(
        &self,
        token_hash: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionBooklet>>;

    /// 按客户、形态、状态列表查询。
    /// 返回匹配选品册。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `customer_id`：客户
    /// - `form`：形态代码
    /// - `status`：状态代码
    async fn list_filtered(
        &self,
        customer_id: Option<&str>,
        form: Option<&str>,
        status: Option<&str>,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionBooklet>>;

    /// 批量按选品册 ID 读取未删除选品册。
    async fn find_by_ids(
        &self,
        ids: &[&str],
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionBooklet>>;
}

impl SalesSelectionBookletRepositoryExt for Repository<'_, SalesSelectionBooklet> {
    async fn find_by_token_hash(
        &self,
        token_hash: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionBooklet>> {
        self.find_one(mongodb::bson::doc! { "link_token_hash": token_hash }, executor).await
    }

    async fn list_filtered(
        &self,
        customer_id: Option<&str>,
        form: Option<&str>,
        status: Option<&str>,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionBooklet>> {
        let mut filter = mongodb::bson::Document::new();
        if let Some(customer_id) = customer_id {
            filter.insert("customer_id", customer_id);
        }
        if let Some(form) = form {
            filter.insert("form", form);
        }
        if let Some(status) = status {
            filter.insert("status", status);
        }
        self.find_many(filter, executor).await
    }

    async fn find_by_ids(
        &self,
        ids: &[&str],
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionBooklet>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        self.find_many(mongodb::bson::doc! { "id": { "$in": ids } }, executor).await
    }
}

/// 陈列项集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesSelectionDisplayItemRepositoryExt {
    /// 读取本册历史陈列，供已经过客户权限检查的图片查询使用。
    /// 返回该册历史陈列；不包含其他册资产。
    /// 查询失败时返回仓储错误。
    ///
    /// 输入约定：booklet_id 为所属册，executor 为当前读取边界。
    async fn list_by_booklet(
        &self,
        booklet_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionDisplayItem>>;

    /// 读取一册一批次陈列。
    /// 返回陈列项。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `booklet_id`：选品册
    /// - `batch_id`：批次
    async fn list_by_batch(
        &self,
        booklet_id: &str,
        batch_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionDisplayItem>>;
}

impl SalesSelectionDisplayItemRepositoryExt for Repository<'_, SalesSelectionDisplayItem> {
    async fn list_by_booklet(
        &self,
        booklet_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionDisplayItem>> {
        self.find_many(mongodb::bson::doc! { "booklet_id": booklet_id }, executor).await
    }

    async fn list_by_batch(
        &self,
        booklet_id: &str,
        batch_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionDisplayItem>> {
        self.find_many(mongodb::bson::doc! { "booklet_id": booklet_id, "batch_id": batch_id }, executor).await
    }
}

/// 商品池成员集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesSelectionPoolMemberRepositoryExt {
    /// 读取批次商品池。
    /// 返回成员。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `booklet_id`：选品册
    /// - `batch_id`：批次
    async fn list_by_batch(
        &self,
        booklet_id: &str,
        batch_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionPoolMember>>;
}

impl SalesSelectionPoolMemberRepositoryExt for Repository<'_, SalesSelectionPoolMember> {
    async fn list_by_batch(
        &self,
        booklet_id: &str,
        batch_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionPoolMember>> {
        self.find_many(mongodb::bson::doc! { "booklet_id": booklet_id, "batch_id": batch_id }, executor).await
    }
}

/// 准备任务集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesSelectionPrepareTaskRepositoryExt {
    /// 按成功批次读取报告，未成功的任务不混入有效结果。
    /// 返回匹配任务，排序和逐档报告合并由服务完成。
    /// 查询失败时返回仓储错误。
    ///
    /// 输入约定：booklet_id 和 batch_id 为所属册与结果批次，executor 为读取边界。
    async fn list_by_result_batch(
        &self,
        booklet_id: &str,
        batch_id: Option<&str>,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionPrepareTask>>;

    /// 按身份读取任务。
    /// 结果：存在时返回任务。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `id`：任务身份
    async fn find_task(
        &self,
        id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionPrepareTask>>;

    /// 读取可领取或已到期的活动任务。
    /// 返回排队或运行中的任务。
    /// 查询失败。
    async fn list_active(
        &self,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionPrepareTask>>;

    /// 按发起人列出未删除的选品准备任务（按创建时间倒序、主键倒序）。
    async fn list_by_actor(
        &self,
        actor_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionPrepareTask>>;

    /// 按发起人与任务 ID 读取单条选品准备任务。
    async fn find_by_actor(
        &self,
        actor_id: &str,
        id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionPrepareTask>>;
}

impl SalesSelectionPrepareTaskRepositoryExt for Repository<'_, SalesSelectionPrepareTask> {
    async fn list_by_result_batch(
        &self,
        booklet_id: &str,
        batch_id: Option<&str>,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionPrepareTask>> {
        self.find_many(
            mongodb::bson::doc! { "booklet_id": booklet_id, "result_batch_id": batch_id },
            executor,
        )
        .await
    }

    async fn find_task(
        &self,
        id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionPrepareTask>> {
        self.find_by_id(id, executor).await
    }

    async fn list_active(
        &self,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionPrepareTask>> {
        self.find_many(mongodb::bson::doc! { "status": { "$in": ["QUEUED", "RUNNING"] } }, executor).await
    }

    async fn list_by_actor(
        &self,
        actor_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionPrepareTask>> {
        let options = FindOptions::builder().sort(mongodb::bson::doc! { "created_at": -1, "id": -1 }).build();
        mongo_ops::find_many(&self.collection(), actor_prepare_task_filter(actor_id), options, executor).await
    }

    async fn find_by_actor(
        &self,
        actor_id: &str,
        id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionPrepareTask>> {
        self.find_one(mongodb::bson::doc! { "id": id, "actor_id": actor_id }, executor).await
    }
}

fn actor_prepare_task_filter(actor_id: &str) -> mongodb::bson::Document {
    mongodb::bson::doc! { "actor_id": actor_id, "deleted_at": NOT_DELETED_TIMESTAMP_BSON }
}

/// 选品会话集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesSelectionSessionRepositoryExt {
    /// 按选品册读取会话。
    /// 结果：存在时返回会话。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `booklet_id`：选品册
    async fn find_by_booklet(
        &self,
        booklet_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionSession>>;
}

impl SalesSelectionSessionRepositoryExt for Repository<'_, SalesSelectionSession> {
    async fn find_by_booklet(
        &self,
        booklet_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionSession>> {
        self.find_one(mongodb::bson::doc! { "booklet_id": booklet_id }, executor).await
    }
}

/// 销售方案集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesSelectionProposalRepositoryExt {
    /// 客户授权与显式筛选取交集，禁止用客户筛选覆盖授权范围。
    /// 返回范围内的方案，服务层随后分页。
    /// 查询失败时返回仓储错误。
    ///
    /// 输入约定：authorized 为服务端解析的客户范围；空集合代表无任何客户权限。
    /// customer_id 与 booklet_id 为可选筛选，executor 为读取边界。
    async fn list_authorized(
        &self,
        customer_id: Option<&str>,
        booklet_id: Option<&str>,
        authorized: Option<&[String]>,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionProposal>>;

    /// 按选品册读取方案。
    /// 结果：存在时返回方案。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `booklet_id`：选品册
    async fn find_by_booklet(
        &self,
        booklet_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionProposal>>;

    /// 按客户列出方案。
    /// 返回方案。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `customer_id`：客户
    async fn list_by_customer(
        &self,
        customer_id: Option<&str>,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionProposal>>;
}

impl SalesSelectionProposalRepositoryExt for Repository<'_, SalesSelectionProposal> {
    async fn list_authorized(
        &self,
        customer_id: Option<&str>,
        booklet_id: Option<&str>,
        authorized: Option<&[String]>,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionProposal>> {
        let mut filter = mongodb::bson::Document::new();
        if let Some(ids) = authorized {
            filter.insert("$and", vec![mongodb::bson::doc! { "customer_id": { "$in": ids } }]);
        }
        if let Some(id) = customer_id {
            filter.insert("customer_id", id);
        }
        if let Some(id) = booklet_id {
            filter.insert("booklet_id", id);
        }
        self.find_many(filter, executor).await
    }

    async fn find_by_booklet(
        &self,
        booklet_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionProposal>> {
        self.find_one(mongodb::bson::doc! { "booklet_id": booklet_id }, executor).await
    }

    async fn list_by_customer(
        &self,
        customer_id: Option<&str>,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionProposal>> {
        let mut filter = mongodb::bson::Document::new();
        if let Some(customer_id) = customer_id {
            filter.insert("customer_id", customer_id);
        }
        self.find_many(filter, executor).await
    }
}

/// 方案陈列行集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesSelectionProposalDisplayLineRepositoryExt {
    /// 读取方案陈列行。
    /// 返回陈列行。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `proposal_id`：方案
    async fn list_by_proposal(
        &self,
        proposal_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionProposalDisplayLine>>;
}

impl SalesSelectionProposalDisplayLineRepositoryExt for Repository<'_, SalesSelectionProposalDisplayLine> {
    async fn list_by_proposal(
        &self,
        proposal_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionProposalDisplayLine>> {
        self.find_many(mongodb::bson::doc! { "proposal_id": proposal_id }, executor).await
    }
}

/// 方案 SKU 行集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesSelectionProposalSkuLineRepositoryExt {
    /// 读取方案 SKU 行。
    /// 返回 SKU 行。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `proposal_id`：方案
    async fn list_by_proposal(
        &self,
        proposal_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionProposalSkuLine>>;
}

impl SalesSelectionProposalSkuLineRepositoryExt for Repository<'_, SalesSelectionProposalSkuLine> {
    async fn list_by_proposal(
        &self,
        proposal_id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Vec<SalesSelectionProposalSkuLine>> {
        self.find_many(mongodb::bson::doc! { "proposal_id": proposal_id }, executor).await
    }
}

/// 选品幂等记录集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesSelectionIdempotencyRepositoryExt {
    /// 按操作、作用域和键读取幂等记录。
    /// 结果：存在时返回记录。
    /// 查询失败。
    ///
    /// 输入约定：
    /// - `operation`：操作代码
    /// - `scope_id`：作用域
    /// - `key`：幂等键
    async fn find_by_key(
        &self,
        operation: &str,
        scope_id: &str,
        key: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionIdempotency>>;
}

impl SalesSelectionIdempotencyRepositoryExt for Repository<'_, SalesSelectionIdempotency> {
    async fn find_by_key(
        &self,
        operation: &str,
        scope_id: &str,
        key: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<Option<SalesSelectionIdempotency>> {
        self.find_one(
            mongodb::bson::doc! {
                "operation": operation,
                "scope_id": scope_id,
                "idempotency_key": key,
            },
            executor,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::doc;

    use super::actor_prepare_task_filter;

    #[test]
    fn actor_prepare_task_filter_scopes_actor_and_non_deleted() {
        assert_eq!(
            actor_prepare_task_filter("sales-1"),
            doc! { "actor_id": "sales-1", "deleted_at": entity_core::NOT_DELETED_TIMESTAMP_BSON }
        );
    }
}
