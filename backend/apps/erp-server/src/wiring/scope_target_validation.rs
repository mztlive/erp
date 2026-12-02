//! 范围配置显式目标的身份校验；仓库和结算主体不进入内部组织树。
use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::access_control::ScopeDimension;
use erp_identity::ports::ScopeTargetPort;
use erp_identity::service::access_control::AccessControlService;
use erp_identity::{AuthorizationService, Result, SharedRbacService};
use erp_party::PartyExt;
use erp_warehouse::WarehouseExt;
use mongodb::Database;
use persistence_core::Executor;

use crate::wiring::errors::authorization as authorization_errors;

struct ScopeTargets(Database);

#[async_trait]
impl ScopeTargetPort for ScopeTargets {
    async fn validate_targets(
        &self,
        dimension: ScopeDimension,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let found = match dimension {
            ScopeDimension::Warehouse => self
                .0
                .warehouses()
                .list_active_by_ids(ids, executor)
                .await?
                .into_iter()
                .map(|row| row.base.id)
                .collect::<HashSet<_>>(),
            ScopeDimension::SettlementParty => self
                .0
                .parties()
                .list_active_by_ids(ids, executor)
                .await?
                .into_iter()
                .map(|row| row.base.id)
                .collect::<HashSet<_>>(),
            ScopeDimension::InternalOrg => {
                return Err(authorization_errors::internal_organization_requires_validation());
            },
        };
        if ids.iter().any(|id| !found.contains(id)) {
            return Err(authorization_errors::scope_target_missing());
        }
        Ok(())
    }
}

/// 装配范围配置的公共授权与外部目标校验。
/// `authorization` 为完整绑定的共享授权服务。
/// 返回无嵌套事务的配置服务。
/// 无；目标错误由创建命令在原事务中返回。
pub fn scope_configuration(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
) -> AccessControlService {
    AccessControlService::new(db.clone(), rbac, Arc::new(ScopeTargets(db)), authorization)
}
