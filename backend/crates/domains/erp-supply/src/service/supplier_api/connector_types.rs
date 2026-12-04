//! 新建供应连接的类型目录，在原快照内验证创建功能资格。
use std::sync::Arc;

use application_core::AuditActor;
use erp_identity::{AccessTarget, AuthorizationService, Result};
use erp_permissions::supplier_api;
use persistence_core::{Executor, Transactional};

use super::SupplierApiService;
use crate::dto::supplier_api::SupplierConnectorTypeOption;
use crate::entity::supplier_api::SupplierConnectorType;

impl SupplierApiService {
    /// 处理供应连接类型时，给出当前程序已实现的连接类型。
    ///
    /// # 参数
    /// `actor` 为当前已认证的内部账号。
    ///
    /// # 返回
    /// 稳定类型编码及中文名称；不表示部署已配置对应凭据。
    ///
    /// # 错误
    /// 缺少创建连接资格、身份无效或授权读取失败时拒绝。
    pub async fn connector_types(
        &self,
        authorization: Arc<AuthorizationService>,
        actor: &AuditActor,
    ) -> Result<Vec<SupplierConnectorTypeOption>> {
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(
                    async move { Self::connector_types_snapshot(&authorization, &actor, executor).await },
                )
            })
            .await
    }

    // 处理供应连接类型时，检查创建资格后返回本程序固定支持的协议，不读取外部服务。
    async fn connector_types_snapshot(
        authorization: &AuthorizationService,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SupplierConnectorTypeOption>> {
        authorization
            .require(actor, &supplier_api::CONNECTION_CREATE, AccessTarget::Operation, executor)
            .await?;
        Ok(SupplierConnectorType::all().into_iter().map(SupplierConnectorTypeOption::from).collect())
    }
}

#[cfg(test)]
mod tests {
    use erp_core::AccountKind;
    use erp_identity::Error;
    use erp_identity::entity::access_control::ResolvedScope;
    use erp_identity::testing::fixed_authorization;
    use erp_permissions::Permission;
    use persistence_core::ReadExecutor;
    use persistence_core::testing::SnapshotExecutor;
    use serde_json::to_value;

    use super::*;

    fn authorization(permissions: &[Permission]) -> Arc<AuthorizationService> {
        fixed_authorization(
            permissions,
            ResolvedScope { role_clauses: vec![], user_limit: None },
            vec![],
            vec![],
        )
        .unwrap()
    }

    fn actor() -> AuditActor {
        AuditActor::new("buyer".into(), "采购".into(), AccountKind::Admin)
    }

    #[tokio::test]
    async fn catalog_returns_supported_codes_only_after_creation_qualification() {
        let service = authorization(&[supplier_api::CONNECTION_CREATE]);
        let options = SupplierApiService::connector_types_snapshot(
            &service,
            &actor(),
            &mut SnapshotExecutor::default(),
        )
        .await
        .unwrap();
        let value = to_value(options).unwrap();
        assert_eq!(value[0]["code"], "dangaoshushu");
        assert_eq!(value[0]["label"], "蛋糕叔叔 API");
        assert!(value[0].get("capabilities").is_none());
    }

    #[tokio::test]
    async fn catalog_rejects_missing_creation_qualification_or_snapshot() {
        let denied = authorization(&[supplier_api::CONNECTION_LIST]);
        assert!(matches!(
            SupplierApiService::connector_types_snapshot(&denied, &actor(), &mut SnapshotExecutor::default())
                .await,
            Err(Error::Forbidden(_))
        ));

        let allowed = authorization(&[supplier_api::CONNECTION_CREATE]);
        assert!(matches!(
            SupplierApiService::connector_types_snapshot(&allowed, &actor(), &mut ReadExecutor::default())
                .await,
            Err(Error::ValidationError(_))
        ));
    }
}
