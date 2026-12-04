//! 内部供应商门户读模型使用的正式对象授权适配器。

use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_identity::AuthorizationService;
use erp_permissions::{supplier, supplier_offering};
use erp_query_error::{Error as ReadError, Result as ReadResult};
use erp_read_supplier::supplier_portal::PortalReadAuthorizationPort;
use erp_supplier::Error as SupplierError;
use erp_supplier_catalog::Error;
use erp_supplier_catalog::supplier_portal::authorization::request_readable;
use erp_supplier_catalog::wiring::CatalogServices;
use erp_supply::Error as SupplyError;
use mongodb::Database;
use persistence_core::Executor;

/// 内部申请读取的对象范围适配器，不给外部账号授予内部范围。
pub(super) struct PortalReadAuthorization {
    services: Arc<CatalogServices>,
    db: Database,
    authorization: Arc<AuthorizationService>,
}
impl PortalReadAuthorization {
    /// 装配内部门户申请读权限。
    ///
    /// 当前数据库与RBAC快照。
    ///
    /// 返回未缓存对象授权的适配器。
    pub(super) fn new(
        db: Database,
        authorization: Arc<AuthorizationService>,
        services: Arc<CatalogServices>,
    ) -> Self {
        Self { db, authorization, services }
    }
}
#[async_trait]
impl PortalReadAuthorizationPort for PortalReadAuthorization {
    async fn offering_readable(
        &self,
        actor: &AuditActor,
        offering_id: &str,
        executor: &mut dyn Executor,
    ) -> ReadResult<bool> {
        match self
            .services
            .offering_access
            .require_offering(actor, &supplier_offering::LIST, offering_id, executor)
            .await
        {
            Ok(_) => Ok(true),
            Err(SupplyError::NotFound(_) | SupplyError::Forbidden(_)) => Ok(false),
            Err(error) => Err(map_read_error(error.into())),
        }
    }
    async fn request_readable(
        &self,
        actor: &AuditActor,
        request_id: &str,
        executor: &mut dyn Executor,
    ) -> ReadResult<bool> {
        request_readable(&self.db, &self.authorization, actor, request_id, executor)
            .await
            .map_err(map_read_error)
    }
    async fn supplier_readable(
        &self,
        actor: &AuditActor,
        supplier_id: &str,
        executor: &mut dyn Executor,
    ) -> ReadResult<bool> {
        match self.services.suppliers.require_with(actor, &supplier::DETAIL, supplier_id, executor).await {
            Ok(_) => Ok(true),
            Err(SupplierError::NotFound(_) | SupplierError::Forbidden(_)) => Ok(false),
            Err(error) => Err(map_read_error(error.into())),
        }
    }
}

fn map_read_error(error: Error) -> ReadError {
    match error {
        Error::Internal(v) => ReadError::Internal(v),
        Error::NotFound(v) => ReadError::NotFound(v),
        Error::ValidationError(v) => ReadError::ValidationError(v),
        Error::InvalidInput(v) => ReadError::InvalidInput(v),
        Error::BusinessLogicError(v) => ReadError::BusinessLogicError(v),
        Error::ConflictError(v) => ReadError::ConflictError(v),
        Error::Forbidden(v) => ReadError::Forbidden(v),
        Error::Unauthenticated(v) => ReadError::Unauthenticated(v),
        Error::Logic(v) => ReadError::Logic(v),
        Error::Rbac(v) => ReadError::Rbac(v),
        Error::OutcomeUnknown(v) => ReadError::OutcomeUnknown(v),
        Error::RepositoryError(v) => ReadError::RepositoryError(v),
        Error::ReceiptDuplicate(v) => ReadError::ReceiptDuplicate(v),
        Error::TransientTransaction(v) => ReadError::TransientTransaction(v),
        Error::Coded(v) => ReadError::Coded(v),
    }
}
