//! 应用装配付款冲正的原申请恢复能力；沿用调用方事务。
use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_finance::entity::payable::{PaymentRequestAllocation, SupplierPayment};
use erp_finance::ports::payment_restoration::PaymentRequestRestorationPort;
use erp_finance_posting::FinancePostingPorts;
use erp_finance_posting::finance_posting::payable::payment_request::restore_reversed_payment;
use erp_finance_posting::wiring::finance_posting_ports;
use erp_flow_wiring::return_finance;
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_reverse_flow::Error as ReverseError;
use mongodb::Database;
use persistence_core::Executor;

/// 原付款申请恢复的应用接线；不拥有业务状态或事务。
pub struct PaymentRequestRestoration {
    db: Database,
    ports: FinancePostingPorts,
}
impl PaymentRequestRestoration {
    // 绑定当前应用数据库，不执行读写。
    // `db` 为冲正命令数据库，`rbac` 为共享身份来源，`authorization` 为完整绑定的共享授权服务。
    // 可注入逆向编排的原申请恢复能力。
    pub fn new(db: Database, rbac: SharedRbacService, authorization: Arc<AuthorizationService>) -> Self {
        Self {
            ports: finance_posting_ports(db.clone(), rbac, authorization.clone(), return_finance(db.clone())),
            db,
        }
    }
}
#[async_trait]
impl PaymentRequestRestorationPort for PaymentRequestRestoration {
    type Error = ReverseError;
    async fn restore(
        &self,
        payment: &SupplierPayment,
        allocations: &[PaymentRequestAllocation],
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<(), Self::Error> {
        restore_reversed_payment(&self.db, &self.ports, payment, allocations, actor, executor).await
    }
}
