//! 审批领域动作由进程入口注入。应用内核只依赖端口，不依赖逆向编排。

use std::sync::Arc;

use erp_identity::{AuthorizationService, SharedRbacService};
use erp_workflow::{ApprovalDomainActionPort, FailClosedApprovalActionPort};
use mongodb::Database;

/// 在共享授权装配完成后构造审批动作端口。
pub trait ApprovalActionSource: Send + Sync {
    fn build(
        &self,
        db: Database,
        rbac: SharedRbacService,
        authorization: Arc<AuthorizationService>,
    ) -> Arc<dyn ApprovalDomainActionPort>;
}

/// 测试和未接线进程使用的失败关闭动作源。
#[derive(Debug, Default)]
pub struct FailClosedApprovalActions;

impl ApprovalActionSource for FailClosedApprovalActions {
    fn build(
        &self,
        _db: Database,
        _rbac: SharedRbacService,
        _authorization: Arc<AuthorizationService>,
    ) -> Arc<dyn ApprovalDomainActionPort> {
        Arc::new(FailClosedApprovalActionPort)
    }
}
