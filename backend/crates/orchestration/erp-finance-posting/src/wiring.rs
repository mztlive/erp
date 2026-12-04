//! 财务过账复用进程共享授权及原业务责任分配能力。
use std::sync::Arc;

use crate::{FinancePostingPorts, ReturnFinancePort};
use erp_identity::{AuthorizationService, SharedRbacService};
use mongodb::Database;

use erp_approval_runtime::workflow::approval_runtime;
use erp_approval_runtime::workflow::finance::finance_tasks;
use erp_audit::shared_rbac_service;

pub use crate::funds_data_scope::funds_access;

/// 注入财务命令所需完整共享授权及工作流能力。
/// db、rbac 为共享基础设施，authorization 为启动时完成绑定的授权服务。
/// 不执行 I/O 的财务业务能力集合。
/// 构造不返回错误；业务检查使用原执行器。
pub fn finance_posting_ports(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
    return_finance: Arc<dyn ReturnFinancePort>,
) -> FinancePostingPorts {
    FinancePostingPorts::new(
        rbac.clone(),
        authorization.clone(),
        approval_runtime(db.clone(), rbac.clone(), authorization.clone()),
        funds_access(db.clone(), authorization.clone()),
        finance_tasks(db.clone(), rbac, authorization),
        return_finance,
    )
}

/// 为客户往来命令连接共享授权及身份基础设施。
/// 与其他命令复用授权绑定的财务能力集合。
pub fn receivable_posting_ports(
    db: Database,
    authorization: Arc<AuthorizationService>,
    return_finance: Arc<dyn ReturnFinancePort>,
) -> FinancePostingPorts {
    finance_posting_ports(db.clone(), shared_rbac_service(db), authorization, return_finance)
}
