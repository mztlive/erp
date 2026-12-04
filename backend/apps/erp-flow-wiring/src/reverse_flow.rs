//! 逆向命令消费共享统一授权、审批运行和正式财务责任提供者。

use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_core::ids::SalesOrderId;
use erp_fulfillment_execution::fulfillment_execution::customer_acceptance::ReshipReturnCompletion;
use erp_fulfillment_execution::{Error as FulfillmentError, Result as FulfillmentResult};
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_reverse_flow::reverse_flow::sync_reship_return_completion;
use erp_reverse_flow::{Error as ReturnError, ReverseFlowPorts};
use mongodb::Database;
use persistence_core::Executor;

use erp_app::wiring::approval_runtime;
use erp_app::wiring::finance_responsibility;
use erp_app::wiring::identity::shared_rbac_service;

/// 从应用已有提供者装配逆向命令的全部外域能力。
/// 返回未执行I/O的本库能力集合；每个业务步骤沿用调用方执行器。
pub fn reverse_flow_ports(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
) -> ReverseFlowPorts {
    ReverseFlowPorts::new(
        authorization.clone(),
        approval_runtime(db.clone(), rbac.clone(), authorization.clone()),
        finance_responsibility(db, rbac, authorization),
    )
}

/// 沿原退货退款入口装配审批设施并复用共享统一授权服务。
/// 返回与采购命令使用相同统一授权服务的逆向能力集合。
pub fn local_reverse_flow_ports(db: Database, authorization: Arc<AuthorizationService>) -> ReverseFlowPorts {
    reverse_flow_ports(db.clone(), shared_rbac_service(db), authorization)
}

pub fn reship_return_completion(db: Database) -> Arc<dyn ReshipReturnCompletion> {
    Arc::new(MongoReshipReturnCompletion { db })
}

struct MongoReshipReturnCompletion {
    db: Database,
}

#[async_trait]
impl ReshipReturnCompletion for MongoReshipReturnCompletion {
    async fn sync_after_acceptance(
        &self,
        sales_order_id: &SalesOrderId,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> FulfillmentResult<()> {
        sync_reship_return_completion(&self.db, sales_order_id, actor, executor).await.map_err(|error| {
            match error {
                ReturnError::Internal(payload) => FulfillmentError::Internal(payload),
                ReturnError::NotFound(payload) => FulfillmentError::NotFound(payload),
                ReturnError::ValidationError(payload) => FulfillmentError::ValidationError(payload),
                ReturnError::InvalidInput(payload) => FulfillmentError::InvalidInput(payload),
                ReturnError::BusinessLogicError(payload) => FulfillmentError::BusinessLogicError(payload),
                ReturnError::ConflictError(payload) => FulfillmentError::ConflictError(payload),
                ReturnError::ReceiptDuplicate(payload) => FulfillmentError::ReceiptDuplicate(payload),
                ReturnError::TransientTransaction(payload) => FulfillmentError::TransientTransaction(payload),
                ReturnError::Forbidden(payload) => FulfillmentError::Forbidden(payload),
                ReturnError::Unauthenticated(payload) => FulfillmentError::Unauthenticated(payload),
                ReturnError::Logic(payload) => FulfillmentError::Logic(payload),
                ReturnError::Rbac(payload) => FulfillmentError::Rbac(payload),
                ReturnError::OutcomeUnknown(payload) => FulfillmentError::OutcomeUnknown(payload),
                ReturnError::RepositoryError(payload) => FulfillmentError::RepositoryError(payload),
                ReturnError::Coded(payload) => FulfillmentError::Coded(payload),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use erp_app::wiring::authorization::build;

    #[tokio::test]
    async fn reverse_commands_reuse_the_injected_shared_authorization() {
        let client = mongodb::Client::with_uri_str("mongodb://localhost:27017").await.unwrap();
        let db = client.database("reverse-construction-unit-test");
        let rbac = shared_rbac_service(db.clone());
        let authorization = build(db.clone(), rbac.clone()).unwrap();
        let explicit = reverse_flow_ports(db.clone(), rbac, authorization.clone());
        let local = local_reverse_flow_ports(db, authorization.clone());
        assert!(Arc::ptr_eq(&authorization, &*explicit));
        assert!(Arc::ptr_eq(&authorization, &*local));
    }
}
