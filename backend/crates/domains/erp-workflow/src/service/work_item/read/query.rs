//! 责任队列列表与单条详情查询。

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;

use application_core::AuditActor;
use bpm::model::types::{ApprovalBlockerCode, ApprovalNodeExecutionStatus, ApprovalProcessInstanceStatus};
use erp_core::AccountKind;
use erp_identity::{AuthorizationService, ResourceTargets};
use erp_permissions::{Permission, work_item};
use futures_util::future::BoxFuture;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::access::QueueAccess;
use super::context::*;
use super::stats::apply_due_filter;
use super::{
    ProcessingBlockerView, ProcessingState, WorkItemAllowedAction, WorkItemDueFilter, WorkItemFilter,
    WorkItemListParams, WorkItemPageView, WorkItemScope, WorkItemSearchParams, WorkItemView,
    WorkspaceFilters, dto,
};
use crate::dto::work_item::ViewAccess;
use crate::entity::approval_qualification::ApprovalQualification;
use crate::entity::work_item::{AssignmentSource, WorkItemStatus, WorkItemType};
use crate::error::{Error, Result};
use crate::ports::{WorkItemCounterpartyLookup, WorkItemCounterpartyPort};
use crate::repository::prelude::*;
use crate::repository::work_item::WorkItemScan;
use crate::service::approval::approver_qualification;
use crate::service::work_item::WorkItemAuthorization;
use crate::{BpmExt, WorkItemExt};

pub(super) const AUTHORIZED_SCAN_BATCH_SIZE: NonZeroU32 = NonZeroU32::new(100).expect("批次大小必须非零");

struct FocusedQueueContext<'a> {
    page_size: u32,
    access: &'a QueueAccess,
}

/// 工作项领域查询服务。
///
/// 查询入口使用固定 Future 类型，授权实现和内部查询状态机不进入调用方的类型。
#[derive(Clone)]
pub struct WorkItemReadService {
    /// MongoDB handle used for work-item reads.
    pub db: mongodb::Database,
    /// Identity 共享权限服务。
    pub authorization: WorkItemAuthorization,
    /// 可选往来方读模型端口；仅在检索/往来方筛选时按已授权批次解析。
    counterparty_port: Option<Arc<dyn WorkItemCounterpartyPort>>,
}

impl WorkItemReadService {
    /// 在应用装配时将任务库与共享 `AuthorizationService` 接到固定的工作项读取授权，用于队列、详情和统计。
    pub fn new(db: mongodb::Database, service: Arc<AuthorizationService>) -> Self {
        let authorization = WorkItemAuthorization::new(db.clone(), service);
        Self { db, authorization, counterparty_port: None }
    }

    /// 绑定跨域往来方查询端口，供任务列表与统计执行往来方名称检索和 `counterparty_ids` 筛选。
    pub fn with_counterparty_port(mut self, port: Arc<dyn WorkItemCounterpartyPort>) -> Self {
        self.counterparty_port = Some(port);
        self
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
            field.search = super::search::task_document(field);
        }
        if query.filters.blocked {
            self.search_blockers(fields, query.scope, access, executor).await?;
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
        let Some(port) = self.counterparty_port.as_ref() else {
            return Ok(());
        };
        if fields.is_empty() || !needs_counterparty_enrichment(query) {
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
        let loaded = port.load_counterparties(&lookups, executor).await?;
        for field in fields.iter_mut() {
            if let Some(fact) = loaded.get(&field.id) {
                field.counterparty_label = fact.counterparty_label.clone();
                field.counterparty_ids = fact.counterparty_ids.clone();
            }
        }
        Ok(())
    }
}

impl WorkItemReadService {
    /// 供给影响读取引用具体履约任务时，沿原执行器执行该任务的详情授权，不开启新事务或返回展示内容。
    /// 不存在或禁止访问返回 `false`；授权接入和事实读取故障原样传播。
    #[inline(never)]
    pub fn work_item_readable_with_executor<'a>(
        &'a self,
        actor: &'a AuditActor,
        id: &'a str,
        executor: &'a mut dyn Executor,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move {
            let result =
                self.authorization.require(actor, &work_item::DETAIL, id, executor).await.map(|()| true);
            match result {
                Err(Error::NotFound(_) | Error::Forbidden(_)) => Ok(false),
                other => other,
            }
        })
    }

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
            self.db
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
        let access = self.task_access(&actor, &work_item::LIST, executor).await?;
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
        let items = self.project_fields(fields, query.scope, &access, &queue_context_id, executor).await?;

        self.validate_access(&access, executor).await?;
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
            .db
            .work_items()
            .find_visible_by_id(current_id, &candidates, executor)
            .await?
            .ok_or_else(crate::error::messages::work_item::focused_fields_task_not_found)?;

        let mut current = vec![dto::WorkItemFields::from(current)];
        self.prepare_search_fields(&mut current, query, context.access, executor).await?;
        let Some(current) = current.into_iter().find(|fields| {
            fields.search.matches(filter.query.as_deref()).is_some()
                && query.filters.matches(&fields.search)
                && matches_handler(fields, &query.handler_user_ids)
                && matches_counterparty(fields, &query.counterparty_ids)
        }) else {
            return Err(crate::error::messages::work_item::focused_fields_task_not_found());
        };

        fields.insert(0, current);
        fields.truncate(context.page_size as usize);
        Ok(fields)
    }

    // 打开一次候选游标，排序和完整授权计数仍沿用队列合同。
    // 返回可逐批消费的排序游标，授权、计数和分页由调用方执行。
    //
    // 仓储查询失败时返回原领域错误。
    //
    // `filter` 为候选筛选；`executor` 在整个扫描及授权过程中保持不变。
    pub(super) async fn candidate_scan(
        &self,
        filter: &WorkItemFilter,
        executor: &mut dyn Executor,
    ) -> Result<WorkItemScan> {
        self.db
            .work_items()
            .open_work_item_scan(filter, AUTHORIZED_SCAN_BATCH_SIZE, executor)
            .await
            .map_err(Error::from)
    }

    // 为已授权任务逐条计算审批阻断与允许动作。
    // 返回补齐姓名、审批上下文和负责人资格后的任务投影。
    //
    // 供给预警、视图访问、路由投影、姓名、审批上下文或负责人资格读取失败时返回对应错误。
    //
    // `fields`：已授权任务字段；`scope`：责任范围。
    // `queue_context_id`：当前队列上下文。
    pub(super) async fn project_fields(
        &self,
        fields: Vec<dto::WorkItemFields>,
        scope: WorkItemScope,
        actor_access: &QueueAccess,
        queue_context_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<WorkItemView>> {
        let projected = self.projected_access(actor_access, &fields, executor).await?;
        let mut items = Vec::with_capacity(fields.len());
        for fields in fields {
            let access = ViewAccess::from_fields(&fields, scope, &projected.task);
            items.push(WorkItemView::from_fields(fields, queue_context_id.to_string())?.with_access(
                access.processing_state,
                access.processing_blocker,
                access.allowed_actions,
                access.action_blockers,
            ));
        }

        self.apply_party_names_with(executor, &mut items).await?;
        self.apply_approval_contexts(&mut items, executor).await?;
        Ok(items)
    }

    // 批量补齐审批上下文，按开放任务的实际负责人投影办理资格。
    // 节点和实例摘要各查询一次，同批次内同一负责人只读取一次资格。
    //
    // BPM 或负责人资格取证失败时返回错误。
    //
    // `items`：已通过工作项和业务对象授权的安全投影；`executor`：审批节点与实例读取沿用的执行器。
    pub(super) async fn apply_approval_contexts(
        &self,
        items: &mut [WorkItemView],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let mut execution_ids = Vec::new();
        for item in items.iter_mut() {
            if let Some(id) = item.approval_node_execution_id.as_deref() {
                execution_ids.push(bpm::ids::ApprovalNodeExecutionId::new(id));
            } else {
                fail_closed_missing_approval_context(item);
            }
        }
        if execution_ids.is_empty() {
            return Ok(());
        }

        let executions = self.db.bpm_workflow().list_executions_by_ids(&execution_ids, executor).await?;
        let instance_ids =
            executions.iter().map(|execution| execution.process_instance_id.clone()).collect::<Vec<_>>();
        let summaries =
            self.db.bpm_workflow().list_instance_summaries_by_ids(&instance_ids, executor).await?;
        let executions = executions
            .into_iter()
            .map(|execution| (execution.base.id.clone(), execution))
            .collect::<HashMap<_, _>>();
        let summaries =
            summaries.into_iter().map(|summary| (summary.id.clone(), summary)).collect::<HashMap<_, _>>();

        let mut qualifications = HashMap::new();
        for item in items {
            let Some(execution_id) = item.approval_node_execution_id.as_deref() else {
                continue;
            };
            let Some(execution) = executions.get(execution_id) else {
                fail_closed_missing_approval_context(item);
                continue;
            };
            let Some(summary) = summaries.get(execution.process_instance_id.as_ref()) else {
                fail_closed_missing_approval_context(item);
                continue;
            };
            if summary.subject.subject_kind() != item.business_object_type
                || summary.subject.subject_id() != item.business_object_id
                || summary.subject_version.to_string() != item.subject_version
            {
                fail_closed_missing_approval_context(item);
                continue;
            }
            item.set_approval_context(approval_context_view(execution, summary));
            if !is_open_approval_task(item) {
                continue;
            }

            let is_current =
                summary.current_node_execution_id.as_ref().is_some_and(|id| id.as_ref() == execution.base.id)
                    && summary.current_round_no == execution.round_no;
            if is_current && summary.status == ApprovalProcessInstanceStatus::Blocked {
                set_approval_blocker(
                    item,
                    ProcessingState::ApprovalBlocked,
                    "APPROVAL_INSTANCE_BLOCKED",
                    "审批流程已受阻，请联系有权限的管理员处理",
                );
                continue;
            }
            let Some(owner) = item.owner_user_id.as_deref().filter(|owner| execution.has_participant(owner))
            else {
                fail_closed_missing_approval_context(item);
                continue;
            };
            if !is_current
                || summary.status != ApprovalProcessInstanceStatus::Running
                || execution.status != ApprovalNodeExecutionStatus::Active
                || item.assignment_source != AssignmentSource::ApprovalRuntime
            {
                fail_closed_missing_approval_context(item);
                continue;
            }

            let qualification = match qualifications.entry(owner.to_string()) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let actor = AuditActor::new(owner.to_string(), owner.to_string(), AccountKind::Admin);
                    let qualification =
                        approver_qualification(&self.authorization.service, &actor, executor).await?;
                    entry.insert(qualification)
                },
            };
            apply_approver_qualification(item, qualification);
        }
        Ok(())
    }

    /// 按稳定任务 ID 查询当前账号有权查看的详情。沿同一事务检查对象可见性并补齐展示事实；不存在、不可见、业务来源不允许或取证失败时拒绝。
    #[inline(never)]
    pub fn work_item_detail(self, id: String, actor: AuditActor) -> BoxFuture<'static, Result<WorkItemView>> {
        Box::pin(async move {
            let this = self.clone();
            self.db
                .client()
                .clone()
                .with_transaction(move |executor| {
                    Box::pin(async move { this.detail_page(&id, &actor, executor).await })
                })
                .await
        })
    }

    /// 命令完成后按当前 `manage` 对象范围返回任务身份和状态，不要求另一份 `detail` 权限。任务缺失、管理范围撤销或读取失败时拒绝。
    pub fn work_item_action_view(
        self,
        id: String,
        actor: AuditActor,
    ) -> BoxFuture<'static, Result<WorkItemView>> {
        Box::pin(async move {
            let this = self.clone();
            self.db
                .client()
                .clone()
                .with_transaction(move |executor| {
                    Box::pin(
                        async move { this.detail_page_for(&id, &actor, &work_item::MANAGE, executor).await },
                    )
                })
                .await
        })
    }

    /// 在原快照内校验精确任务详情授权、读取对象事实并补齐展示字段。缺失、不可见或取证失败时拒绝；整个读取阶段不得换成 `NoTransaction`。
    #[inline(never)]
    pub fn detail_page<'a>(
        &'a self,
        id: &'a str,
        actor: &'a AuditActor,
        executor: &'a mut dyn Executor,
    ) -> BoxFuture<'a, Result<WorkItemView>> {
        self.detail_page_for(id, actor, &work_item::DETAIL, executor)
    }

    // 任务详情与命令结果按各自固定动作进行对象授权与投影，不返回业务材料正文。
    fn detail_page_for<'a>(
        &'a self,
        id: &'a str,
        actor: &'a AuditActor,
        permission: &Permission,
        executor: &'a mut dyn Executor,
    ) -> BoxFuture<'a, Result<WorkItemView>> {
        let permission = permission.clone();
        Box::pin(async move {
            ResourceTargets::new(&[id])?;
            let access = self.task_access(actor, &permission, executor).await?;
            let filter =
                WorkItemFilter { authorization: Some(access.read_access().clone()), ..Default::default() };
            let Some(item) = self.db.work_items().find_visible_by_id(id, &filter, executor).await? else {
                // 仅拒绝分支复用点查错误分类；成功读取只执行一次授权查询。
                self.authorization.require(actor, &permission, id, executor).await?;
                return Err(crate::error::messages::work_item::task_not_found());
            };

            let item_id = item.base.id.clone();
            let scope = WorkItemScope::for_task(&item, actor.id());
            let fields = dto::WorkItemFields::from(item);
            let queue_context_id = single_item_context_id(actor.id(), &item_id);
            let projected = self.projected_access(&access, std::slice::from_ref(&fields), executor).await?;
            let view_access = ViewAccess::from_fields(&fields, scope, &projected.task);
            let mut view = WorkItemView::from_fields(fields, queue_context_id)?.with_access(
                view_access.processing_state,
                view_access.processing_blocker,
                view_access.allowed_actions,
                view_access.action_blockers,
            );

            self.apply_party_names_with(executor, std::slice::from_mut(&mut view)).await?;
            self.apply_approval_contexts(std::slice::from_mut(&mut view), executor).await?;

            self.validate_access(&access, executor).await?;
            Ok(view)
        })
    }
}

fn approval_context_view(
    execution: &bpm::model::ApprovalNodeExecution,
    summary: &crate::repository::bpm::ApprovalInstanceSummary,
) -> dto::WorkItemApprovalContextView {
    dto::WorkItemApprovalContextView {
        instance_id: summary.id.clone(),
        status: summary.status.as_str().to_string(),
        current_round_no: execution.round_no,
        current_node_label: execution.node_name.clone(),
        current_assignee_label: non_empty_text(&execution.assignee_name_snapshot),
        latest_rejection_reason: summary.latest_rejection_summary.as_deref().and_then(non_empty_text),
        process_version: Some(summary.definition_version),
    }
}

fn is_open_approval_task(item: &WorkItemView) -> bool {
    item.work_item_type == WorkItemType::DocumentApproval && item.status == WorkItemStatus::Open
}

fn fail_closed_missing_approval_context(item: &mut WorkItemView) {
    if is_open_approval_task(item) {
        set_approval_blocker(
            item,
            ProcessingState::ApprovalBlocked,
            "APPROVAL_CONTEXT_MISSING",
            "审批运行信息暂不可用，请刷新；仍未恢复时联系管理员修复审批数据",
        );
    }
}

fn apply_approver_qualification(item: &mut WorkItemView, qualification: &ApprovalQualification) {
    let (code, message) = match qualification {
        ApprovalQualification::Eligible(_) => return,
        ApprovalQualification::Inactive => {
            (ApprovalBlockerCode::ApproverAccountInactive, "审批人账号当前不可用")
        },
        ApprovalQualification::MissingPermissions => {
            (ApprovalBlockerCode::ApproverNotEligible, "当前负责人已失去审批办理资格")
        },
    };
    set_approval_blocker(item, ProcessingState::ExecutionBlocked, code.as_str(), message);
}

fn set_approval_blocker(item: &mut WorkItemView, state: ProcessingState, code: &str, message: &str) {
    item.processing_state = state;
    item.processing_blocker = Some(ProcessingBlockerView { code: code.into(), message: message.into() });
    remove_approval_decision_actions(&mut item.allowed_actions);
}

// 从动作集合中移除审批决定并返回是否发生移除。
// 移除了 `Approve` 或 `Reject` 时返回 `true`。
//
// `actions`：待就地过滤的允许动作。
pub(super) fn remove_approval_decision_actions(actions: &mut Vec<WorkItemAllowedAction>) -> bool {
    let before = actions.len();
    actions
        .retain(|action| !matches!(action, WorkItemAllowedAction::Approve | WorkItemAllowedAction::Reject));
    actions.len() != before
}

// 生成任务展示文本时先去首尾空白；无内容的字段按缺失处理。
fn non_empty_text(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

#[cfg(test)]
pub(super) fn matches_keyword(fields: &dto::WorkItemFields, q: Option<&str>) -> bool {
    super::search::task_document(fields).matches(q).is_some()
}

// 当前处理人筛选只收窄授权结果；空集表示不过滤。
// 不筛选，或 `owner_user_id` 落在 `handler_ids` 中时返回 `true`。
//
// `fields`：已授权任务字段；`handler_ids`：处理人稳定 ID；空切片表示不筛选。
pub(super) fn matches_handler(fields: &dto::WorkItemFields, handler_ids: &[String]) -> bool {
    if handler_ids.is_empty() {
        return true;
    }
    fields.owner_user_id.as_deref().is_some_and(|owner| handler_ids.iter().any(|id| id == owner))
}

// 往来单位稳定 ID 筛选只收窄授权结果；空集表示不过滤。
pub(super) fn matches_counterparty(fields: &dto::WorkItemFields, counterparty_ids: &[String]) -> bool {
    if counterparty_ids.is_empty() {
        return true;
    }
    fields.counterparty_ids.iter().any(|id| counterparty_ids.iter().any(|target| target == id))
}

fn needs_counterparty_enrichment(query: &dto::WorkItemListQuery) -> bool {
    query.query.is_some()
        || !query.counterparty_ids.is_empty()
        || !query.filters.counterparties.is_empty()
        || query.filters.include_options
}

#[cfg(test)]
mod tests {
    use super::{
        AUTHORIZED_SCAN_BATCH_SIZE, AuthorizedPage, AuthorizedPageCollector, WorkItemAllowedAction,
        ensure_queue_context, remove_approval_decision_actions,
    };
    use crate::dto::work_item::WorkItemScope;

    #[test]
    fn keyword_filters_task_identity_without_searching_business_materials() {
        use erp_core::ids::WorkItemId;

        use crate::entity::work_item::{
            AssignmentSource, WorkItem, WorkItemData, WorkItemPriority, WorkItemType,
        };

        let mut fields: super::dto::WorkItemFields = WorkItem::new(
            WorkItemId::new("task"),
            WorkItemData {
                work_item_type: WorkItemType::CardFundsReview,
                business_object_type: "receivable_account".into(),
                business_object_id: "object".into(),
                subject_version: "submission".into(),
                owner_role: "finance".into(),
                owner_organization_id: "company".into(),
                owner_user_id: "actor".into(),
                assignment_source: AssignmentSource::SystemRule,
                priority: WorkItemPriority::Normal,
                due_at: None,
                reason_code: None,
                impact_summary: None,
            },
        )
        .unwrap()
        .into();
        fields.business_object_label = "销售单 SO.[1]".into();
        fields.counterparty_label = Some("Acme 客户".into());
        fields.counterparty_ids = vec!["cust-1".into()];
        assert!(super::matches_keyword(&fields, Some(" acME ")));
        assert!(super::matches_keyword(&fields, Some("客户")));
        assert!(!super::matches_keyword(&fields, Some("SO.[1]")));
        assert!(super::matches_keyword(&fields, Some(" object ")));
        assert!(!super::matches_keyword(&fields, Some(".*")));
        assert!(super::matches_keyword(&fields, Some("  ")));
        assert!(super::matches_counterparty(&fields, &[]));
        assert!(super::matches_counterparty(&fields, &["cust-1".into(), "cust-2".into()]));
        assert!(!super::matches_counterparty(&fields, &["cust-2".into()]));
        let doc = super::super::search::task_document(&fields);
        assert!(
            super::WorkspaceFilters { counterparties: vec!["cust-1".into()], ..Default::default() }
                .matches(&doc)
        );
        assert!(
            super::WorkspaceFilters { counterparties: vec!["Acme 客户".into()], ..Default::default() }
                .matches(&doc)
        );

        let mut other = fields.clone();
        other.business_object_id = "other-object-id".into();
        other.id = "different".into();
        let mut collector = AuthorizedPageCollector::new(1, 1).unwrap();
        collector.extend(
            [other, fields.clone(), fields]
                .into_iter()
                .filter(|item| super::matches_keyword(item, Some("task"))),
        );
        let page = collector.finish();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.total, 2);
    }

    #[test]
    fn authorized_pagination_slices_after_authorization() {
        let mut collector = AuthorizedPageCollector::new(2, 2).unwrap();

        collector.extend(["authorized-1"]);
        collector.extend(["authorized-2", "authorized-3", "authorized-4"]);

        assert_eq!(
            collector.finish(),
            AuthorizedPage { items: vec!["authorized-3", "authorized-4"], total: 4 }
        );
    }

    #[test]
    fn authorized_pagination_reaches_later_batch_and_counts_full_total() {
        let mut collector = AuthorizedPageCollector::new(1, 2).unwrap();
        collector.extend(Vec::<&str>::new());
        collector.extend(["allowed-0", "allowed-1", "allowed-2"]);
        let page = collector.finish();
        assert_eq!(page.items, vec!["allowed-0", "allowed-1"]);
        assert_eq!(page.total, 3);
        assert_eq!(AUTHORIZED_SCAN_BATCH_SIZE.get(), 100);
    }

    #[test]
    fn scope_version_requires_anchor_and_detects_permission_or_result_changes() {
        let first = super::queue_scope_version("policy-1", "query", "result-1");
        assert!(super::ensure_scope_version(1, None, &first).is_ok());
        assert!(super::ensure_scope_version(2, None, &first).is_err());
        assert!(super::ensure_scope_version(2, Some(&first), &first).is_ok());
        for changed in [
            super::queue_scope_version("policy-2", "query", "result-1"),
            super::queue_scope_version("policy-1", "query", "result-2"),
            super::queue_scope_version("policy-1", "other-query", "result-1"),
        ] {
            let error = super::ensure_scope_version(2, Some(&first), &changed).unwrap_err();
            assert!(
                matches!(error, crate::error::Error::ConflictError(message) if message.starts_with("DATA_SCOPE_CHANGED"))
            );
        }
    }

    #[test]
    fn queue_context_mismatch_fails_closed() {
        assert!(ensure_queue_context(&None, "ctx-1").is_ok());
        assert!(ensure_queue_context(&Some("ctx-1".to_string()), "ctx-1").is_ok());
        assert!(ensure_queue_context(&Some("ctx-2".to_string()), "ctx-1").is_err());
    }

    #[test]
    fn approval_decision_actions_are_removed_fail_closed() {
        let mut actions = vec![
            WorkItemAllowedAction::View,
            WorkItemAllowedAction::Approve,
            WorkItemAllowedAction::Reject,
            WorkItemAllowedAction::Process,
        ];
        assert!(remove_approval_decision_actions(&mut actions));
        assert_eq!(actions, vec![WorkItemAllowedAction::View, WorkItemAllowedAction::Process]);
        assert!(!remove_approval_decision_actions(&mut actions));
    }

    #[test]
    fn approval_qualification_changes_display_without_changing_task_responsibility() {
        use bpm::ids::ApprovalNodeExecutionId;
        use erp_core::AccountKind;
        use erp_core::common::time::Instant;
        use erp_core::ids::WorkItemId;
        use erp_identity::AccountSummary;

        use super::{
            ApprovalQualification, ProcessingState, WorkItemStatus, WorkItemView,
            apply_approver_qualification, fail_closed_missing_approval_context,
        };
        use crate::entity::work_item::{DocumentApprovalWorkItemData, WorkItem, WorkItemPriority};

        let task = WorkItem::new_document_approval(
            WorkItemId::new("task"),
            DocumentApprovalWorkItemData {
                approval_node_execution_id: ApprovalNodeExecutionId::new("execution"),
                business_object_type: "stock_adjustment".into(),
                business_object_id: "adjustment".into(),
                subject_version: "1".into(),
                owner_role: "approver".into(),
                owner_organization_id: "warehouse".into(),
                owner_user_id: "finance".into(),
                priority: WorkItemPriority::Normal,
                due_at: None,
            },
            Instant::from_unix_secs(120),
        )
        .unwrap();
        let mut ready = WorkItemView::from_fields(task.into(), "queue".into()).unwrap();
        ready.allowed_actions =
            vec![WorkItemAllowedAction::View, WorkItemAllowedAction::Approve, WorkItemAllowedAction::Reject];
        let qualification =
            ApprovalQualification::Eligible(AccountSummary::new("finance", AccountKind::Admin, true));
        let mut restored = ready.clone();
        apply_approver_qualification(&mut restored, &qualification);
        assert_eq!(restored, ready);

        for (qualification, code) in [
            (ApprovalQualification::MissingPermissions, "APPROVER_NOT_ELIGIBLE"),
            (ApprovalQualification::Inactive, "APPROVER_ACCOUNT_INACTIVE"),
        ] {
            let mut blocked = ready.clone();
            apply_approver_qualification(&mut blocked, &qualification);
            assert_eq!(blocked.processing_state, ProcessingState::ExecutionBlocked);
            assert_eq!(blocked.processing_blocker.unwrap().code, code);
            assert_eq!(blocked.allowed_actions, vec![WorkItemAllowedAction::View]);
            assert_eq!(blocked.status, WorkItemStatus::Open);
            assert_eq!(blocked.task_version, ready.task_version);
            assert_eq!(blocked.owner_user_id, ready.owner_user_id);
            assert_eq!(blocked.owner_organization_id, ready.owner_organization_id);
        }

        let mut invalid = ready;
        invalid.allowed_actions = vec![WorkItemAllowedAction::View];
        fail_closed_missing_approval_context(&mut invalid);
        assert_eq!(invalid.processing_state, ProcessingState::ApprovalBlocked);
        assert_eq!(invalid.processing_blocker.unwrap().code, "APPROVAL_CONTEXT_MISSING");
    }

    #[test]
    fn id_list_params_deduplicate_sort_and_reject_overflow() {
        let normalized = crate::dto::work_item::read::WorkItemListParams::normalized(
            &work_item_params_with_ids(Some("handler-2, handler-1,handler-2")),
        )
        .unwrap();
        assert_eq!(normalized.handler_user_ids, vec!["handler-1".to_string(), "handler-2".to_string()]);
        assert!(
            crate::dto::work_item::read::WorkItemListParams::normalized(&work_item_params_with_ids(Some(
                "handler-1,,handler-2"
            )))
            .is_err()
        );
        let overflow = (0..101).map(|index| format!("user-{index}")).collect::<Vec<_>>().join(",");
        assert!(
            crate::dto::work_item::read::WorkItemListParams::normalized(&work_item_params_with_ids(Some(
                &overflow
            )))
            .is_err()
        );
    }

    #[test]
    fn queue_context_binds_handler_and_order_filters_for_cross_page_version() {
        fn query_with(
            handler: &[&str],
            sales: &[&str],
            purchase: &[&str],
            counterparty: &[&str],
        ) -> crate::dto::work_item::read::WorkItemListQuery {
            crate::dto::work_item::read::WorkItemListQuery {
                filters: Default::default(),
                scope: WorkItemScope::Mine,
                work_item_types: Vec::new(),
                statuses: Vec::new(),
                due: None,
                priorities: Vec::new(),
                query: None,
                handler_user_ids: handler.iter().map(|value| value.to_string()).collect(),
                sales_order_ids: sales.iter().map(|value| value.to_string()).collect(),
                purchase_order_ids: purchase.iter().map(|value| value.to_string()).collect(),
                counterparty_ids: counterparty.iter().map(|value| value.to_string()).collect(),
                current_work_item_id: None,
                sort_by: "created_at",
                sort_ascending: false,
                page: 1,
                page_size: 20,
                queue_context_id: None,
                scope_version: None,
            }
        }

        let access = "authorization-version";
        let base = query_with(&[], &[], &[], &[]);
        let base_context = super::queue_context_id("actor", &base, access);
        assert_eq!(base_context, super::queue_context_id("actor", &query_with(&[], &[], &[], &[]), access));
        for varied in [
            query_with(&["handler-1"], &[], &[], &[]),
            query_with(&[], &["so-1"], &[], &[]),
            query_with(&[], &[], &["po-1"], &[]),
            query_with(&[], &[], &[], &["cust-1"]),
        ] {
            let varied_context = super::queue_context_id("actor", &varied, access);
            assert_ne!(base_context, varied_context);
            assert!(super::ensure_queue_context(&Some(base_context.clone()), &varied_context).is_err());
            let base_version = super::queue_scope_version("identity", &base_context, "result");
            let varied_version = super::queue_scope_version("identity", &varied_context, "result");
            assert_ne!(base_version, varied_version);
            assert!(super::ensure_scope_version(2, Some(&base_version), &varied_version).is_err());
        }
    }

    fn work_item_params_with_ids(
        handler_user_ids: Option<&str>,
    ) -> crate::dto::work_item::read::WorkItemListParams {
        crate::dto::work_item::read::WorkItemListParams {
            scope: WorkItemScope::Mine,
            family: None,
            work_item_type: None,
            status: None,
            due: None,
            priorities: None,
            q: None,
            handler_user_ids: handler_user_ids.map(str::to_string),
            sales_order_ids: None,
            purchase_order_ids: None,
            counterparty_ids: None,
            sort: None,
            queue_context_id: None,
            scope_version: None,
            current_work_item_id: None,
            timezone: Some("Asia/Shanghai".to_string()),
            page: None,
            page_size: None,
        }
    }
}
