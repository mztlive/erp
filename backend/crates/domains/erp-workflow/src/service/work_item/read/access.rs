//! 责任队列授权快照、范围过滤与允许动作。

use std::sync::Arc;

use application_core::AuditActor;
use erp_identity::CompiledAccess;
use erp_permissions::{Permission, work_item};
use persistence_core::Executor;

use super::{WorkItemFilter, WorkItemReadService, WorkItemScope, dto};
use crate::entity::work_item::TaskAccess;
use crate::error::Result;

/// 队列读取凭证与当前展示批次的动作事实；不能代替业务办理资格。
#[derive(Clone)]
pub struct QueueAccess {
    pub task: TaskAccess,
    read: Arc<CompiledAccess>,
}

impl QueueAccess {
    // 把列表查询和授权快照收成仓储过滤条件。
    // 所有视图先应用 list 授权；Mine 和 History 只追加本人及历史筛选。
    //
    // 缺少列表权限时返回 `Error::Forbidden`。
    pub(super) fn scope_filter(&self, query: &dto::WorkItemListQuery) -> Result<WorkItemFilter> {
        if self.read.permission() != &work_item::LIST.clone() {
            return Err(crate::error::messages::work_item::work_item_permission_forbidden());
        }
        let mut filter = WorkItemFilter {
            sales_order_ids: query.sales_order_ids.clone(),
            purchase_order_ids: query.purchase_order_ids.clone(),
            work_item_types: query.work_item_types.clone(),
            statuses: query.statuses.clone(),
            priorities: query.priorities.clone(),
            query: query.query.clone(),
            authorization: Some(self.read.clone()),
            page: query.page,
            page_size: query.page_size,
            sort_by: Some(query.sort_by.to_string()),
            sort_ascending: query.sort_ascending,
            ..WorkItemFilter::default()
        };
        match query.scope {
            WorkItemScope::Mine => filter.owner_user_id = Some(self.read.actor().id().to_owned()),
            WorkItemScope::Managed => {},
            WorkItemScope::History => filter.history_actor_id = Some(self.read.actor().id().to_owned()),
        }
        Ok(filter)
    }

    // 从已编译读取凭证构造队列上下文，不接受缺少授权的中间状态。
    // 返回绑定凭证身份与入口权限的队列上下文。
    //
    // read 为本服务已核验的任务读取凭证。
    pub(super) fn new(read: Arc<CompiledAccess>) -> Self {
        let task = TaskAccess::new(read.actor().id().to_owned());
        Self { task, read }
    }

    /// 取得已编译的任务读取约束。
    /// 当前读取动作绑定的完整授权结果。
    ///
    /// 构造时必须提供读取凭证。
    pub fn read_access(&self) -> &Arc<CompiledAccess> {
        &self.read
    }

    /// 读取包含管理动作依赖的队列版本。
    /// 当前读取和可用管理授权的完整版本。
    pub fn version(&self) -> String {
        self.read.version()
    }
}

impl WorkItemReadService {
    /// 一次编译读取及固定管理动作条件，操作权限缺失不影响读取。
    /// 返回相互独立的读取范围和管理范围。
    ///
    /// 当前读取动作拒绝或基础设施故障时失败关闭。
    ///
    /// `actor` 为真实账号，`permission` 为固定读取权限，`executor` 为同一执行器。
    pub async fn task_access(
        &self,
        actor: &AuditActor,
        permission: &Permission,
        executor: &mut dyn Executor,
    ) -> Result<QueueAccess> {
        Ok(QueueAccess::new(self.authorization.query(actor, permission, executor).await?))
    }
}
