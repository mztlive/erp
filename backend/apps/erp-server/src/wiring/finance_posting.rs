//! 财务过账复用进程共享授权及原业务责任分配能力。
use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_core::ids::{PurchaseOrderId, SalesOrderId};
use erp_finance_posting::{Error as PostingError, FinancePostingPorts, ReturnFinancePort};
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_reverse_flow::Error as ReverseError;
use erp_reverse_flow::reverse_flow::{sync_purchase_return_completion, sync_sales_return_finance};
use mongodb::Database;
use persistence_core::Executor;

use super::finance_responsibility::finance_tasks;
use super::identity::shared_rbac_service;
use super::{approval_runtime, funds_access};

/// 注入财务命令所需完整共享授权及工作流能力。
/// db、rbac 为共享基础设施，authorization 为启动时完成绑定的授权服务。
/// 不执行 I/O 的财务业务能力集合。
/// 构造不返回错误；业务检查使用原执行器。
pub fn finance_posting_ports(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
) -> FinancePostingPorts {
    FinancePostingPorts::new(
        rbac.clone(),
        authorization.clone(),
        approval_runtime(db.clone(), rbac.clone(), authorization.clone()),
        funds_access(db.clone(), authorization.clone()),
        finance_tasks(db.clone(), rbac, authorization),
        Arc::new(ReturnFinance(db)),
    )
}

struct ReturnFinance(Database);

#[async_trait]
impl ReturnFinancePort for ReturnFinance {
    async fn sync_sales_return_finance(
        &self,
        order_id: &SalesOrderId,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> erp_finance_posting::Result<()> {
        sync_sales_return_finance(&self.0, order_id, actor, executor).await.map_err(posting_error)
    }

    async fn sync_purchase_return_completion(
        &self,
        order_id: &PurchaseOrderId,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> erp_finance_posting::Result<()> {
        sync_purchase_return_completion(&self.0, order_id, actor, executor).await.map_err(posting_error)
    }
}

fn posting_error(error: ReverseError) -> PostingError {
    match error {
        ReverseError::Internal(value) => PostingError::Internal(value),
        ReverseError::NotFound(value) => PostingError::NotFound(value),
        ReverseError::ValidationError(value) => PostingError::ValidationError(value),
        ReverseError::InvalidInput(value) => PostingError::InvalidInput(value),
        ReverseError::BusinessLogicError(value) => PostingError::BusinessLogicError(value),
        ReverseError::ConflictError(value) => PostingError::ConflictError(value),
        ReverseError::ReceiptDuplicate(value) => PostingError::ReceiptDuplicate(value),
        ReverseError::TransientTransaction(value) => PostingError::TransientTransaction(value),
        ReverseError::Forbidden(value) => PostingError::Forbidden(value),
        ReverseError::Unauthenticated(value) => PostingError::Unauthenticated(value),
        ReverseError::Logic(value) => PostingError::Logic(value),
        ReverseError::Rbac(value) => PostingError::Rbac(value),
        ReverseError::OutcomeUnknown(value) => PostingError::OutcomeUnknown(value),
        ReverseError::RepositoryError(value) => PostingError::RepositoryError(value),
        ReverseError::Coded(value) => PostingError::Coded(value),
    }
}

/// 为客户往来命令连接共享授权及身份基础设施。
/// 与其他命令复用授权绑定的财务能力集合。
pub fn receivable_posting_ports(
    db: Database,
    authorization: Arc<AuthorizationService>,
) -> FinancePostingPorts {
    finance_posting_ports(db.clone(), shared_rbac_service(db), authorization)
}
