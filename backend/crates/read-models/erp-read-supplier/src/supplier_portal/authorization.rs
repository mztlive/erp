//! 内部供应商门户读模型使用的正式对象授权适配器。

use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::internal::{PortalMaterialAction, PortalMaterialKind};
use erp_permissions::{supplier, supplier_offering};
use erp_query_error::Result as ReadResult;
use erp_supplier::Error as SupplierError;
use erp_supply::Error as SupplyError;
use mongodb::Database;
use persistence_core::Executor;

use super::PortalReadAuthorizationPort;
use super::repository::applications::{Application, PortalApplicationRepository};

/// 内部申请读取的对象范围适配器，不给外部账号授予内部范围。
pub(super) struct PortalReadAuthorization {
    db: Database,
    authorization: Arc<AuthorizationService>,
    suppliers: erp_supplier::SupplierAccess,
    offerings: erp_supply::OfferingAccess,
}
impl PortalReadAuthorization {
    /// 装配内部门户申请读权限。
    ///
    /// 当前数据库与RBAC快照。
    ///
    /// 返回未缓存对象授权的适配器。
    pub(super) fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        Self {
            suppliers: erp_supplier::SupplierAccess::new(db.clone(), authorization.clone()),
            offerings: erp_supply::OfferingAccess::new(db.clone(), authorization.clone()),
            db,
            authorization,
        }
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
        match self.offerings.require_offering(actor, &supplier_offering::LIST, offering_id, executor).await {
            Ok(_) => Ok(true),
            Err(SupplyError::NotFound(_) | SupplyError::Forbidden(_)) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
    async fn request_readable(
        &self,
        actor: &AuditActor,
        request_id: &str,
        executor: &mut dyn Executor,
    ) -> ReadResult<bool> {
        let Some(application) =
            PortalApplicationRepository::new(&self.db).any_application(request_id, executor).await?
        else {
            return Ok(false);
        };
        let (kind, id) = match application {
            Application::Offering(app) => {
                let kind = if app.snapshot.target().is_some() {
                    PortalMaterialKind::OfferingUpdate
                } else {
                    PortalMaterialKind::OfferingCreate
                };
                (kind, app.base.id)
            },
            Application::NewProduct(app) => (PortalMaterialKind::NewProduct, app.base.id),
            Application::Cooperation(app) => (PortalMaterialKind::Cooperation, app.base.id),
        };
        let permission = PortalMaterialAction::Read.permission(kind);
        match self.authorization.require(actor, &permission, AccessTarget::record(&id)?, executor).await {
            Ok(()) => Ok(true),
            Err(erp_identity::Error::NotFound(_) | erp_identity::Error::Forbidden(_)) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
    async fn supplier_readable(
        &self,
        actor: &AuditActor,
        supplier_id: &str,
        executor: &mut dyn Executor,
    ) -> ReadResult<bool> {
        match self.suppliers.require_with(actor, &supplier::DETAIL, supplier_id, executor).await {
            Ok(_) => Ok(true),
            Err(SupplierError::NotFound(_) | SupplierError::Forbidden(_)) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}
