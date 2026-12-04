//! 供应商订单消费的付款任务与目录消息 Port 的应用装配。

use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_app::Application;
use erp_finance_posting::FinancePostingPorts;
use erp_finance_posting::finance_posting::payable::payment_request::sync_or_reopen_task;
use erp_supplier_catalog::supplier_connection_execution::CatalogMessageWriter;
use erp_supplier_orders::Result;
use erp_supplier_orders::supplier_deposits::OrdersPaymentTasks;
use erp_supplier_orders::supplier_messages::SupplierMessageCatalog;
use erp_supply::entity::supplier_api::SupplierApiConnection;
use erp_supply::entity::supplier_catalog::SupplierCatalogItem;
use mongodb::Database;
use persistence_core::Executor;

use super::SupplierServices;
use crate::errors::payment_task_error;
use erp_approval_runtime::supplier_catalog::scoped_catalog_service;
use erp_finance_posting::wiring::finance_posting_ports;

struct PaymentTasks(Database, FinancePostingPorts);
struct CatalogMessages(CatalogMessageWriter);

#[async_trait]
impl OrdersPaymentTasks for PaymentTasks {
    async fn sync(&self, request_id: &str, executor: &mut dyn Executor) -> Result<()> {
        sync_or_reopen_task(&self.0, &self.1, request_id, executor).await.map_err(payment_task_error)
    }
}

#[async_trait]
impl SupplierMessageCatalog for CatalogMessages {
    async fn actor(&self, connection: &str) -> Result<AuditActor> {
        self.0.actor(connection).await
    }

    async fn save(
        &self,
        connection: &SupplierApiConnection,
        item: SupplierCatalogItem,
        actor: &AuditActor,
    ) -> Result<()> {
        self.0.save(connection, item, actor).await
    }
}

/// 装配复用原执行器和共享授权的付款请求任务同步端口。
pub fn supplier_payment_tasks(application: &Application) -> Arc<dyn OrdersPaymentTasks> {
    let db = application.db();
    let ports = finance_posting_ports(
        db.clone(),
        application.rbac(),
        application.authorization(),
        application.return_finance(),
    );
    Arc::new(PaymentTasks(db, ports))
}

impl SupplierServices<'_> {
    // 装配消息补查后的目录写入提供者。
    // 返回消息接收方消费的目录 Port。
    pub(super) fn supplier_message_catalog(&self) -> Arc<dyn SupplierMessageCatalog> {
        Arc::new(CatalogMessages(CatalogMessageWriter::new(
            self.application.db(),
            scoped_catalog_service(self.application.db(), self.application.authorization()),
            self.application.authorization(),
        )))
    }
}

#[cfg(test)]
mod tests {
    use erp_finance_posting::Error;
    use mongodb::error::Error as MongoError;
    use persistence_core::Error as PersistenceError;

    use super::*;

    #[test]
    fn payment_task_bridge_keeps_unknown_commit_source() {
        let error = payment_task_error(Error::OutcomeUnknown(PersistenceError::CommitOutcomeUnknown(
            MongoError::custom("original commit"),
        )));
        let Error::OutcomeUnknown(PersistenceError::CommitOutcomeUnknown(source)) = error else {
            panic!("付款任务桥接必须保留未知提交类型");
        };
        assert_eq!(source.get_custom::<&str>(), Some(&"original commit"));
    }

    #[test]
    fn payment_task_port_rejects_impossible_committed_response() {
        let error =
            payment_task_error(Error::CommittedResultUnavailable("unreadable invoice contents".into()));
        assert!(matches!(
            error,
            Error::Internal(message) if message == "PAYMENT_TASK_PORT_UNEXPECTED_COMMITTED_RESPONSE"
        ));
    }
}
