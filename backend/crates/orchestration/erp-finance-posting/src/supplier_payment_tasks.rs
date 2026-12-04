//! 供应商预存款调查和人工付款共用的原付款任务同步。
use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_supplier_orders::supplier_deposits::OrdersPaymentTasks;
use mongodb::Database;
use persistence_core::Executor;

use crate::finance_posting::payable::payment_request::sync_or_reopen_task;
use crate::wiring::finance_posting_ports;
use crate::{FinancePostingPorts, Result, ReturnFinancePort};

struct PaymentTasks(Database, FinancePostingPorts);

#[async_trait]
impl OrdersPaymentTasks for PaymentTasks {
    async fn sync(&self, request_id: &str, executor: &mut dyn Executor) -> Result<()> {
        sync_or_reopen_task(&self.0, &self.1, request_id, executor).await
    }
}

/// 复用付款申请所属事务的执行器，保留诊断及提交恢复分类。
pub fn supplier_payment_tasks(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
    return_finance: Arc<dyn ReturnFinancePort>,
) -> Arc<dyn OrdersPaymentTasks> {
    let ports = finance_posting_ports(db.clone(), rbac, authorization, return_finance);
    Arc::new(PaymentTasks(db, ports))
}
