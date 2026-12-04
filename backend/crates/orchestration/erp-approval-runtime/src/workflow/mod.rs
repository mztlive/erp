//! 工作流消费方端口的生产实现。

use std::sync::Arc;

use erp_identity::{AuthorizationService, SharedRbacService};
use erp_workflow::WorkItemService;
use mongodb::Database;

mod approval_source;
mod authorization;
mod counterparty_accounts;
mod errors;
pub mod finance;
mod object_facts;
mod purchase_responsibility;
mod task_facts;
mod task_subject;
mod w29_close;
mod w29_reassign;
pub mod work_item_authorization;

pub use crate::workflow_audit::WorkflowAudit;
pub use approval_source::approval_subject_facts;
pub use authorization::WorkflowAuth;
pub use object_facts::WorkflowObjectFacts;
pub use task_facts::work_item_facts;

use crate::{ApprovalRuntime, ApprovalRuntimePort};

/// 装配授权、对象事实与审计端口齐全的工作项命令服务。
pub fn work_item_service(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
) -> WorkItemService {
    let auth = WorkflowAuth::new(db.clone(), authorization.clone());
    let facts = Arc::new(WorkflowObjectFacts::new(db.clone()));
    let audit = Arc::new(WorkflowAudit::new(db.clone()));
    WorkItemService::with_ports(db, rbac, authorization, Arc::new(auth), facts, audit)
}

/// 为业务 Process 注入同一身份策略下的材料、定义绑定、启动与撤回能力。
pub fn approval_runtime(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
) -> Arc<dyn ApprovalRuntimePort> {
    let auth = WorkflowAuth::new(db.clone(), authorization.clone());
    let audit = workflow_audit(db.clone());
    Arc::new(ApprovalRuntime::new(db, authorization, rbac, auth, audit))
}

/// 构造复用调用方执行器的本地工作流审计端口。
pub fn workflow_audit(db: Database) -> Arc<WorkflowAudit> {
    Arc::new(WorkflowAudit::new(db))
}

/// 构造沿业务领域真实对象读取工作项事实的端口。
pub fn workflow_object_facts(db: Database) -> Arc<WorkflowObjectFacts> {
    Arc::new(WorkflowObjectFacts::new(db))
}
