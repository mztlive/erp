//! 资金授权辅助 adapter：展开目录条件；资金读取必须经真实来源授权入口。

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use erp_finance::ports::funds_scope::FundsDataScopePort;
use erp_identity::AuthorizationService;
use erp_identity::entity::organization::OrgTree;
use erp_identity::entity::organization_change::OrganizationState;
use erp_identity::repository::OrganizationRepository;
use erp_query_error::Result as ReadResult;
use erp_read_finance::finance::funds_scope::FundsAccess;
use erp_read_finance::ports::invoice_grants::InvoiceGrantReadiness;
use mongodb::Database;
use persistence_core::Executor;

use super::authorization::resource_grants::invoice_pending;

/// 生成将身份域错误映射为 `$domain::Error` 的 `map_identity_error`。
///
/// # 关键业务约束
/// `Rbac` 必须映射为 `Internal`；不得把 Forbidden 改写成空集。
macro_rules! map_identity_error {
    ($domain:ident) => {
        // 外域授权读取失败时原样传递身份错误载荷；消费域没有 RBAC 变体时归为内部错误。拒绝访问不能改写成查询通过后的空集。
        fn map_identity_error(error: erp_identity::Error) -> $domain::Error {
            match error {
                erp_identity::Error::Internal(payload) => $domain::Error::Internal(payload),
                erp_identity::Error::NotFound(payload) => $domain::Error::NotFound(payload),
                erp_identity::Error::ValidationError(payload) => $domain::Error::ValidationError(payload),
                erp_identity::Error::InvalidInput(payload) => $domain::Error::InvalidInput(payload),
                erp_identity::Error::BusinessLogicError(payload) => {
                    $domain::Error::BusinessLogicError(payload)
                },
                erp_identity::Error::ConflictError(payload) => $domain::Error::ConflictError(payload),
                erp_identity::Error::ReceiptDuplicate(payload) => $domain::Error::ReceiptDuplicate(payload),
                erp_identity::Error::TransientTransaction(payload) => {
                    $domain::Error::TransientTransaction(payload)
                },
                erp_identity::Error::Forbidden(payload) => $domain::Error::Forbidden(payload),
                erp_identity::Error::Unauthenticated(payload) => $domain::Error::Unauthenticated(payload),
                erp_identity::Error::Logic(payload) => $domain::Error::Logic(payload),
                erp_identity::Error::Rbac(payload) => $domain::Error::Internal(payload),
                erp_identity::Error::OutcomeUnknown(payload) => $domain::Error::OutcomeUnknown(payload),
                erp_identity::Error::RepositoryError(payload) => $domain::Error::RepositoryError(payload),
            }
        }
    };
}

map_identity_error!(erp_finance);

/// 组合层资金范围 adapter，持有身份域解析所需依赖。
#[derive(Clone)]
pub struct MongoFundsDataScope {
    db: Database,
}

impl MongoFundsDataScope {
    /// 绑定组织事实所用数据库。
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// 包装为资金域可注入的共享 Port。
    /// 返回只读取组织事实的 Port。
    pub fn shared(db: Database) -> Arc<dyn FundsDataScopePort> {
        Arc::new(Self::new(db))
    }
}

#[async_trait]
impl FundsDataScopePort for MongoFundsDataScope {
    async fn expand_org_units(
        &self,
        org_unit_ids: &[String],
        include_descendants: bool,
        executor: &mut dyn Executor,
    ) -> erp_finance::Result<BTreeSet<String>> {
        expand_org_units(
            &self.db,
            org_unit_ids,
            include_descendants,
            executor,
            erp_finance::Error::RepositoryError,
            map_identity_error,
        )
        .await
    }
}

/// 构造复用统一授权服务和真实开票授权状态的资金访问器。
/// 返回已注入本 adapter 的资金访问器。
pub fn funds_access(db: Database, authorization: Arc<AuthorizationService>) -> FundsAccess {
    let scope = MongoFundsDataScope::shared(db.clone());
    FundsAccess::new(db.clone(), authorization, scope).with_grant_readiness(Arc::new(InvoiceReadiness { db }))
}

struct InvoiceReadiness {
    db: Database,
}
#[async_trait]
impl InvoiceGrantReadiness for InvoiceReadiness {
    async fn pending(
        &self,
        request_id: &str,
        recipient: &str,
        executor: &mut dyn Executor,
    ) -> ReadResult<bool> {
        Ok(invoice_pending(&self.db, request_id, recipient, executor).await?)
    }
}

// 在调用方事务内读取组织快照，不得另开事务或换成 `NoTransaction`。
async fn load_organization_state(
    db: &Database,
    executor: &mut dyn Executor,
) -> persistence_core::Result<OrganizationState> {
    OrganizationRepository::new(db).state(executor).await
}

// 展开启用组织及其可选下级；未知组织或组织树非法时返回身份域错误，不得忽略未知组织。
fn expand_org_ids(
    state: &OrganizationState,
    org_ids: &[String],
    include_descendants: bool,
) -> erp_identity::Result<BTreeSet<String>> {
    let tree = OrgTree::new(&state.units)?;
    let mut expanded = BTreeSet::new();
    for id in org_ids {
        expanded.extend(tree.expand(id, include_descendants)?);
    }
    Ok(expanded)
}

// 展开启用组织及其可选下级；快照错误由调用方映射。
async fn expand_org_units<E>(
    db: &Database,
    org_unit_ids: &[String],
    include_descendants: bool,
    executor: &mut dyn Executor,
    map_load: impl FnOnce(persistence_core::Error) -> E,
    map_identity: impl FnOnce(erp_identity::Error) -> E,
) -> Result<BTreeSet<String>, E> {
    let state = load_organization_state(db, executor).await.map_err(map_load)?;
    expand_org_ids(&state, org_unit_ids, include_descendants).map_err(map_identity)
}

#[cfg(test)]
mod tests {
    use entity_core::BaseModel;
    use erp_identity::entity::organization::{OrgUnit, OrgUnitKind};

    use super::*;

    mod identity_error_tests {
        map_identity_error!(erp_customer);

        #[test]
        fn identity_forbidden_stays_forbidden() {
            match map_identity_error(erp_identity::Error::Forbidden("没有该资源动作权限".into())) {
                erp_customer::Error::Forbidden(message) => {
                    assert_eq!(message, "没有该资源动作权限");
                },
                other => panic!("expected forbidden, got {other:?}"),
            }
        }

        #[test]
        fn identity_rbac_maps_to_internal() {
            match map_identity_error(erp_identity::Error::Rbac("策略快照失败".into())) {
                erp_customer::Error::Internal(message) => assert_eq!(message, "策略快照失败"),
                other => panic!("expected internal, got {other:?}"),
            }
        }
    }

    fn unit(id: &str, parent: Option<&str>, enabled: bool) -> OrgUnit {
        OrgUnit {
            base: BaseModel { id: id.to_string(), version: 1, created_at: 1, updated_at: 1, deleted_at: 0 },
            name: id.to_string(),
            parent_id: parent.map(str::to_string),
            kind: OrgUnitKind::Department,
            leader: None,
            enabled,
            changed_by: "admin".to_string(),
            reason: "test".to_string(),
        }
    }

    // 覆盖组织范围展开的两类例外：未知组织必须报错，停用节点不得贡献权限范围。
    #[test]
    fn expand_rejects_unknown_and_skips_disabled() {
        let state = OrganizationState {
            version: 1,
            units: vec![unit("org-a", None, true), unit("org-b", None, false)],
            memberships: vec![],
        };
        assert!(expand_org_ids(&state, &["missing".to_string()], false).is_err());
        assert_eq!(
            expand_org_ids(&state, &["org-a".to_string()], false).unwrap(),
            BTreeSet::from(["org-a".to_string()])
        );
        assert!(expand_org_ids(&state, &["org-b".to_string()], false).unwrap().is_empty());
    }
}
