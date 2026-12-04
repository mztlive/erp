//! 将身份域权限与 policy 事务装配到工作流授权端口。

use std::sync::Arc;

use application_core::AuditActor;
use erp_approval_runtime::resource_grants::append_assignments;
use erp_identity::{AccessTarget, AuthorizationService, SharedRbacService};
use erp_permissions::contract;
use erp_supplier_catalog::supplier_portal::authorization::request_readable as portal_request_readable;
use erp_supplier_catalog::supplier_portal::request_reviewable as portal_request_reviewable;
use erp_workflow::Result as WorkflowResult;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::ports::{ApprovalBindingFacts, OrderTaskSource, WorkflowAuthorizationPort};
use erp_workflow::service::approval::execution::PlannedWrites;
use mongodb::Database;
use persistence_core::Executor;

use super::map_service;
use crate::wiring::catalog_services;
use crate::wiring::errors::{Error, Result};

/// 工作流跨域业务来源授权 adapter。
#[derive(Clone)]
pub struct WorkflowAuth {
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
}

impl WorkflowAuth {
    /// 以业务数据库和共享身份服务装配来源授权，构造时不查询。
    /// `authorization` 为启动时完整绑定的共享授权服务。
    /// 返回未执行 I/O 的授权 adapter。
    pub fn new(db: Database, rbac: SharedRbacService, authorization: Arc<AuthorizationService>) -> Self {
        Self { db, rbac, authorization }
    }
}

impl WorkflowAuthorizationPort for WorkflowAuth {
    async fn approval_source_readiness(
        &self,
        actor: &AuditActor,
        source: &OrderTaskSource,
        instance: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<()> {
        erp_workflow::authorization::record_grants::approval_readiness(
            &self.db,
            actor.id(),
            source,
            instance,
            &crate::wiring::authorization::resource_grants::InvoiceGrantFacts,
            executor,
        )
        .await
        .map_err(|error| map_service(error.into()))
    }

    async fn append_assignment_grants(
        &self,
        writes: &PlannedWrites,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<()> {
        append_assignments(&self.db, writes, executor).await.map_err(|error| map_service(error.into()))
    }

    async fn supplier_portal_request_reviewable(
        &self,
        actor: &AuditActor,
        request_id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<bool> {
        portal_request_reviewable(
            &self.db,
            &self.authorization,
            catalog_services(self.db.clone(), self.rbac.clone(), self.authorization.clone()),
            actor,
            request_id,
            executor,
        )
        .await
        .map_err(|error| map_service(error.into()))
    }
    async fn supplier_portal_request_readable(
        &self,
        actor: &AuditActor,
        request_id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<bool> {
        portal_request_readable(&self.db, &self.authorization, actor, request_id, executor)
            .await
            .map_err(|error| map_service(error.into()))
    }
    async fn approval_source_readable(
        &self,
        actor: &AuditActor,
        document_type: DocumentType,
        document_id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<bool> {
        super::approval_source::readable(
            &self.db,
            &self.authorization,
            actor,
            document_type,
            document_id,
            executor,
        )
        .await
        .map_err(map_service)
    }

    // 在提交原执行器中复用合同详情授权，来源客户责任由合同领域解释。
    // `executor` 为原业务提交执行器。
    // 当前合同动作及来源边界已证明时返回 true；不可见时返回 false。
    // 配置、授权版本及基础设施错误保持失败关闭。
    async fn approval_contract_readable(
        &self,
        actor: &AuditActor,
        contract_id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<bool> {
        let result = self
            .authorization
            .require(actor, &contract::DETAIL, AccessTarget::record(contract_id)?, executor)
            .await
            .map(|_| ())
            .map_err(Error::from);
        contract_readable_result(result)
    }

    async fn approval_binding_facts(
        &self,
        document_type: DocumentType,
        document_id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<ApprovalBindingFacts> {
        use erp_approval_runtime::upgrade::{document_binding_facts, order_binding_facts};
        let facts = if let Some(kind) = OrderTaskSource::approval_kind(document_type) {
            let Some(source) = super::order_source::load(&self.db, kind, document_id, executor)
                .await
                .map_err(|error| map_service(error.into()))?
            else {
                return Err(crate::wiring::errors::workflow::approval_business_object_missing());
            };
            order_binding_facts(&self.db, kind, source, executor).await
        } else {
            document_binding_facts(&self.db, document_type, document_id, executor).await
        };
        facts
            .map_err(|error| map_service(error.into()))?
            .ok_or_else(crate::wiring::errors::workflow::approval_business_object_missing)
    }
}

// 把合同对象不可见映射成材料转授拒绝；配置或版本异常继续传播，不降级为普通无权。
fn contract_readable_result(result: Result<()>) -> WorkflowResult<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(Error::Forbidden(_) | Error::NotFound(_)) => Ok(false),
        Err(error) => Err(map_service(error)),
    }
}

#[cfg(test)]
mod tests {
    use erp_workflow::{Error as WorkflowError, ErrorCode};

    use super::*;

    #[test]
    fn contract_material_authorization_preserves_denial_and_operational_errors() {
        assert!(contract_readable_result(Ok(())).unwrap());
        assert!(!contract_readable_result(Err(Error::Forbidden("revoked".into()))).unwrap());
        assert!(!contract_readable_result(Err(Error::NotFound("outside scope".into()))).unwrap());
        assert!(matches!(
            contract_readable_result(Err(Error::ConflictError("DATA_SCOPE_CHANGED".into()))),
            Err(WorkflowError::ConflictError(message)) if message == "DATA_SCOPE_CHANGED"
        ));
        assert!(matches!(
            contract_readable_result(Err(Error::Internal("unwired source".into()))),
            Err(WorkflowError::Internal(message)) if message == "unwired source"
        ));
    }

    #[test]
    fn workflow_error_mapping_preserves_source_variants_and_repository_reclassification() {
        let repository = map_service(Error::RepositoryError(persistence_core::Error::OptimisticLockingError));
        assert!(
            matches!(repository, WorkflowError::ConflictError(message) if message == "当前资料已有更新版本，请刷新核对后再试")
        );
        assert!(matches!(
            map_service(Error::ReceiptDuplicate(persistence_core::Error::OptimisticLockingError)),
            WorkflowError::ReceiptDuplicate(persistence_core::Error::OptimisticLockingError)
        ));
        assert!(matches!(
            map_service(Error::TransientTransaction(persistence_core::Error::OptimisticLockingError)),
            WorkflowError::TransientTransaction(persistence_core::Error::OptimisticLockingError)
        ));
        assert!(matches!(
            map_service(Error::OutcomeUnknown(persistence_core::Error::OptimisticLockingError)),
            WorkflowError::OutcomeUnknown(persistence_core::Error::OptimisticLockingError)
        ));
        macro_rules! preserves_message {
            ($variant:ident) => {
                let mapped = map_service(Error::$variant("original".into()));
                assert!(matches!(mapped, WorkflowError::$variant(message) if message == "original"));
            };
        }
        preserves_message!(Internal);
        preserves_message!(NotFound);
        preserves_message!(ValidationError);
        preserves_message!(BusinessLogicError);
        preserves_message!(ConflictError);
        preserves_message!(Forbidden);
        preserves_message!(Unauthenticated);
        preserves_message!(Rbac);
        assert!(
            matches!(map_service(Error::Logic(erp_core::Error::from("original"))), WorkflowError::Logic(error) if error.to_string() == "original")
        );
        for code in ErrorCode::ALL {
            let mapped = map_service(Error::Coded(code));
            assert_eq!(mapped.to_string(), code.to_string());
            assert_eq!(mapped.class(), code.class());
            assert!(mapped.code().is_some());
        }
    }
}
