//! 授权后的工作项队列和统计按同一批次补齐往来方并完成筛选。
mod page;
mod stats;
use std::sync::Arc;

use application_core::AuditActor;
use erp_identity::AuthorizationService;
use erp_permissions::work_item;
use erp_workflow::dto::work_item::{WorkItemListParams, WorkItemPageView, read as dto};
use erp_workflow::entity::work_item::WorkItemDueFilter;
use erp_workflow::repository::prelude::*;
use erp_workflow::service::work_item::read::access::QueueAccess;
use erp_workflow::service::work_item::read::context::*;
use erp_workflow::service::work_item::read::search::task_document;
use erp_workflow::service::work_item::read::{
    AUTHORIZED_SCAN_BATCH_SIZE, WorkItemSearchParams, WorkspaceFilters, matches_counterparty, matches_handler,
};
use erp_workflow::{Result, WorkItemExt, WorkItemFilter, WorkItemReadService};
use futures_util::future::BoxFuture;
use mongodb::Database;
use persistence_core::{Executor, NoTransaction, Transactional};
use stats::apply_due_filter;
use validator::Validate;

use super::counterparties::WorkItemCounterpartyLookup;
use crate::errors::queue::focused_fields_task_not_found;

/// 对授权工作项执行列表搜索、焦点定位和同口径统计。
#[derive(Clone)]
pub struct TaskQueue {
    tasks: WorkItemReadService,
    include_counterparties: bool,
}

impl TaskQueue {
    /// 工作台列表与统计同时检索业务往来方。
    pub fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        Self { tasks: WorkItemReadService::new(db, authorization), include_counterparties: true }
    }

    /// 导入和通知查询沿用任务自身的搜索字段。
    pub fn tasks_only(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        Self { tasks: WorkItemReadService::new(db, authorization), include_counterparties: false }
    }
    /// 以正式任务列表相同的授权查询计算待办徽标。
    /// 无列表权限返回 None；有权限时返回本人开放队列总数。
    /// 授权或查询失败原样返回，不回退为零。
    pub async fn todo_count(&self, actor: &AuditActor) -> Result<Option<i64>> {
        let allowed = self
            .tasks
            .authorization
            .service
            .has_permission(actor, &work_item::LIST, &mut NoTransaction)
            .await?;
        if !allowed {
            return Ok(None);
        }
        let params: WorkItemListParams = serde_json::from_value(serde_json::json!({
            "scope": "mine", "page": 1, "page_size": 1, "timezone": "Asia/Shanghai"
        }))
        .map_err(|error| erp_workflow::Error::Internal(error.to_string()))?;
        let page = self
            .work_item_search(
                WorkItemSearchParams { base: params, filters: Some("{\"include_options\":false}".into()) },
                actor.clone(),
            )
            .await?;
        Ok(Some(page.total))
    }

    // 统一为已授权任务批次补齐往来方事实、检索文档与受阻标记。
    pub(super) async fn prepare_search_fields(
        &self,
        fields: &mut [dto::WorkItemFields],
        query: &dto::WorkItemListQuery,
        access: &QueueAccess,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        self.enrich_counterparties(fields, query, executor).await?;
        for field in fields.iter_mut() {
            field.search = task_document(field);
        }
        if query.filters.blocked {
            self.tasks.search_blockers(fields, query.scope, access, executor).await?;
        }
        Ok(())
    }

    // 仅在启用关键词、往来方筛选或候选项收集时，对已授权批次补齐往来方名称与稳定 ID。
    async fn enrich_counterparties(
        &self,
        fields: &mut [dto::WorkItemFields],
        query: &dto::WorkItemListQuery,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        if !self.include_counterparties || fields.is_empty() || !needs_counterparty_enrichment(query) {
            return Ok(());
        }
        let lookups = fields
            .iter()
            .map(|field| WorkItemCounterpartyLookup {
                work_item_id: field.id.clone(),
                work_item_type: field.work_item_type,
                business_object_type: field.business_object_type.clone(),
                business_object_id: field.business_object_id.clone(),
                subject_version: field.subject_version.clone(),
                links: field.links.clone(),
            })
            .collect::<Vec<_>>();
        let loaded = super::counterparties::load_counterparties(&self.tasks.db, &lookups, executor).await?;
        for field in fields.iter_mut() {
            if let Some(fact) = loaded.get(&field.id) {
                field.counterparty_label = fact.counterparty_label.clone();
                field.counterparty_ids = fact.counterparty_ids.clone();
            }
        }
        Ok(())
    }
}

struct FocusedQueueContext<'a> {
    page_size: u32,
    access: &'a QueueAccess,
}

impl TaskQueue {
    /// 从普通责任队列入口查询已授权任务。分页结果带稳定队列上下文、任务版本与动作提示；非法条件、管理范围不足或取证失败时拒绝。
    pub fn work_item_list(
        &self,
        params: WorkItemListParams,
        actor: AuditActor,
    ) -> BoxFuture<'_, Result<WorkItemPageView>> {
        self.work_item_search(WorkItemSearchParams { base: params, filters: None }, actor)
    }

    /// 结构化搜索先规范化责任范围、日期和业务条件，再沿同一快照取得完整授权筛选、总量、分页和候选项。非法条件、授权失败或取证错误不返回结果。
    #[inline(never)]
    pub fn work_item_search(
        &self,
        params: WorkItemSearchParams,
        actor: AuditActor,
    ) -> BoxFuture<'_, Result<WorkItemPageView>> {
        Box::pin(async move {
            params.base.validate()?;
            let mut query = params.base.normalized()?;
            query.filters = WorkspaceFilters::parse(params.filters.as_deref())?;
            query.merge_filters()?;
            query.due = match query.filters.due.as_deref() {
                Some("today") => Some(WorkItemDueFilter::Today),
                Some("overdue") => Some(WorkItemDueFilter::Overdue),
                _ => query.due,
            };

            let this = self.clone();
            self.tasks
                .db
                .client()
                .clone()
                .with_transaction(move |executor| {
                    Box::pin(async move { this.queue_page(query, actor, executor).await })
                })
                .await
        })
    }

    // 以同一快照计算队列授权、对象事实、完整计数和当前页，同时核对队列上下文与范围版本，避免复用范围已经变化的分页请求。
    async fn queue_page(
        &self,
        query: dto::WorkItemListQuery,
        actor: AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<WorkItemPageView> {
        let access = self.tasks.task_access(&actor, &work_item::LIST, executor).await?;
        let identity_version = access.version();
        let queue_context_id = queue_context_id(actor.id(), &query, &access.version());
        ensure_queue_context(&query.queue_context_id, &queue_context_id)?;

        let mut filter = access.scope_filter(&query)?;
        apply_due_filter(&mut filter, query.due)?;
        filter.narrow_current_handlers(&query.handler_user_ids);
        let (authorized_page, result_version, filter_options) =
            self.authorized_page_fields(&filter, &query, &access, executor).await?;

        let scope_version = queue_scope_version(&identity_version, &queue_context_id, &result_version);
        ensure_scope_version(query.page, query.scope_version.as_deref(), &scope_version)?;

        let fields = self
            .focused_fields(
                authorized_page.items,
                query.current_work_item_id.as_deref(),
                &filter,
                &query,
                FocusedQueueContext { page_size: query.page_size, access: &access },
                executor,
            )
            .await?;
        let items =
            self.tasks.project_fields(fields, query.scope, &access, &queue_context_id, executor).await?;

        self.tasks.validate_access(&access, executor).await?;
        Ok(WorkItemPageView {
            filter_options,
            items,
            total: authorized_page.total,
            page: query.page,
            page_size: query.page_size,
            queue_context_id,
            scope_version,
        })
    }

    // 在既有授权结果内定位焦点任务，并移至当前页首；不因请求焦点 ID 扩大对象访问范围。
    async fn focused_fields(
        &self,
        mut fields: Vec<dto::WorkItemFields>,
        current_work_item_id: Option<&str>,
        filter: &WorkItemFilter,
        query: &dto::WorkItemListQuery,
        context: FocusedQueueContext<'_>,
        executor: &mut dyn Executor,
    ) -> Result<Vec<dto::WorkItemFields>> {
        let Some(current_id) = current_work_item_id else {
            return Ok(fields);
        };
        if let Some(index) = fields.iter().position(|item| item.id == current_id) {
            let current = fields.remove(index);
            fields.insert(0, current);
            return Ok(fields);
        }

        let mut candidates = filter.clone();
        candidates.query = None;
        let current = self
            .tasks
            .db
            .work_items()
            .find_visible_by_id(current_id, &candidates, executor)
            .await?
            .ok_or_else(focused_fields_task_not_found)?;

        let mut current = vec![dto::WorkItemFields::from(current)];
        self.prepare_search_fields(&mut current, query, context.access, executor).await?;
        let Some(current) = current.into_iter().find(|fields| {
            fields.search.matches(filter.query.as_deref()).is_some()
                && query.filters.matches(&fields.search)
                && matches_handler(fields, &query.handler_user_ids)
                && matches_counterparty(fields, &query.counterparty_ids)
        }) else {
            return Err(focused_fields_task_not_found());
        };

        fields.insert(0, current);
        fields.truncate(context.page_size as usize);
        Ok(fields)
    }
}

fn needs_counterparty_enrichment(query: &dto::WorkItemListQuery) -> bool {
    query.query.is_some()
        || !query.counterparty_ids.is_empty()
        || !query.filters.counterparties.is_empty()
        || query.filters.include_options
}
