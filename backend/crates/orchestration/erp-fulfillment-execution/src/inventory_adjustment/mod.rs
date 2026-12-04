//! 库存调整流程：创建、提交、撤回与过账。

use std::sync::Arc;

use erp_approval_runtime::workflow::{approval_runtime, work_item_service};
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_inventory::InventoryService;
use erp_read_inventory::inventory_center::InventoryAdjustmentReadService;
use mongodb::Database;

use crate::workflow::{FulfillmentWorkflow, FulfillmentWorkflowServices};

mod adapter;
pub(crate) mod approval_prepare;
pub mod cancel_approval;
pub(crate) mod cancel_authorization;
mod cancel_facts;
pub(super) mod cancel_persist;
pub(super) mod cancel_runtime;
mod create;
mod mapping;
mod persist;
mod post;
mod reject;
mod submit;

#[cfg(test)]
mod start_tests;

/// Cross-domain inventory adjustment process service.
///
/// Holds the root transaction for submit/cancel/create and reuses the caller
/// Executor for approval-runtime post and cancel actions.
#[derive(Clone)]
pub struct InventoryAdjustmentProcess {
    identity: Arc<AuthorizationService>,
    inventory_service: Arc<InventoryService>,
    workflow: Arc<dyn FulfillmentWorkflow>,
    db: Database,
}

impl InventoryAdjustmentProcess {
    /// 复用流程、库存权限和审批的同一进程授权。
    pub fn scoped(db: Database, rbac: SharedRbacService, authorization: Arc<AuthorizationService>) -> Self {
        let workflow = Arc::new(FulfillmentWorkflowServices::new(
            work_item_service(db.clone(), rbac.clone(), authorization.clone()),
            approval_runtime(db.clone(), rbac, authorization.clone()),
        ));
        Self::new(db, authorization, workflow)
    }

    /// 创建绑定到 `db` 的库存调整流程服务。
    ///
    /// `db` 为各领域仓储共用的 MongoDB 数据库；`identity` 为与工作流、库存能力同源的共享身份服务；`workflow` 为应用装配的工作流绑定、材料和正式任务能力；
    /// 返回按命令复用执行器的流程服务。
    pub fn new(
        db: Database,
        identity: Arc<AuthorizationService>,
        workflow: Arc<dyn FulfillmentWorkflow>,
    ) -> Self {
        let inventory_service = Arc::new(InventoryService::new(db.clone(), identity.clone()));
        Self { identity, workflow, inventory_service, db }
    }

    /// 装配库存调整跨域读取与正式命令共用的动作政策。返回未执行 I/O 的读取模型。
    pub fn read_model(&self) -> InventoryAdjustmentReadService {
        InventoryAdjustmentReadService::new(self.db.clone(), self.identity.clone())
    }

    // 库存领域服务，供流程读取调整单表头、明细与过账流水。返回绑定当前数据库及权威授权能力的库存领域服务。
    pub(super) fn inventory(&self) -> &InventoryService {
        &self.inventory_service
    }
}

/// 流程模块名称。返回固定名称 `inventory_adjustment`。
pub fn process_name() -> &'static str {
    "inventory_adjustment"
}
