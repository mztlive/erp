//! 共享审批服务及通知端口的启动装配。

use std::sync::Arc;

use erp_identity::{AuthorizationService, SharedRbacService};
use erp_notification::NotificationService;
use erp_workflow::{ApprovalDomainActionPort, ApprovalNotificationOutboxPort, ApprovalRuntimeService};
use mongodb::Database;

use crate::notifications::ApprovalNotifications;
use crate::upgrade::ApprovalUpgradeSubjects;
use crate::workflow::{WorkflowAuth, workflow_audit};

/// 进程共享的审批执行与通知服务，构造时不执行 I/O。
pub struct ApprovalServices {
    pub runtime: Arc<ApprovalRuntimeService>,
    pub outbox: Arc<ApprovalNotificationOutboxPort>,
    pub notifications: NotificationService,
}

/// 使用同一授权服务装配审批执行入口及其通知 outbox。
pub fn build(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
    actions: Arc<dyn ApprovalDomainActionPort>,
) -> ApprovalServices {
    let runtime = Arc::new(ApprovalRuntimeService::with_ports(
        db.clone(),
        rbac,
        authorization.clone(),
        Arc::new(WorkflowAuth::new(db.clone(), authorization)),
        actions,
        Arc::new(ApprovalUpgradeSubjects::new(db.clone())),
        workflow_audit(db.clone()),
    ));
    let notifications = NotificationService::new(db.clone(), Default::default());
    let outbox = Arc::new(ApprovalNotificationOutboxPort::with_sender(
        db,
        Arc::new(ApprovalNotifications::new(notifications.clone())),
    ));
    ApprovalServices { runtime, outbox, notifications }
}
