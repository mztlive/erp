//! 正式进程的审批领域动作注册表。
//!
//! 只有服务入口依赖本 crate。退货 HTTP 不经过这里，因此销售退货读模型变化不会把注册表的编译时间加到贸易接口前面。

mod approval_dispatch;

use std::sync::Arc;

use erp_app::wiring::ApprovalActionSource;
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_workflow::ApprovalDomainActionPort;
use mongodb::Database;

use approval_dispatch::ApprovalActionRegistry;

/// 正式进程使用的审批动作源。
#[derive(Debug, Default)]
pub struct LiveApprovalActions;

impl ApprovalActionSource for LiveApprovalActions {
    fn build(
        &self,
        db: Database,
        rbac: SharedRbacService,
        authorization: Arc<AuthorizationService>,
    ) -> Arc<dyn ApprovalDomainActionPort> {
        Arc::new(ApprovalActionRegistry::new(db, rbac, authorization))
    }
}
