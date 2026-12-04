//! 仓库履约处理人的身份事实与任职资格。
use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_core::AccountKind;
use erp_identity::entity::authorization::{FactValue, ObjectFacts};
use erp_identity::repository::prelude::*;
use erp_identity::{
    AccessControlExt, AccessTarget, AccountCore, AuthorizationService, Error as IdentityError,
    SharedRbacService,
};
use erp_permissions::internal;
use mongodb::Database;
use persistence_core::Executor;

use crate::{HandlerIdentityFact, IdentityFactPort};

/// 判断入库与出库处理人资格的身份 adapter。
///
/// 入库覆盖 `purchase_receipt:list/detail/update/post`；出库覆盖
/// `delivery:list/detail/update/post`。
#[derive(Clone)]
pub struct MongoWarehouseIdentity {
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
}

impl MongoWarehouseIdentity {
    /// 绑定身份账号数据库与共享 RBAC，构造时不查询权限。
    pub fn new(db: Database, rbac: SharedRbacService, authorization: Arc<AuthorizationService>) -> Self {
        Self { db, rbac, authorization }
    }

    /// 包装为仓库域可注入的身份事实 Port。
    /// 返回共享的身份事实 Port。
    pub fn shared(
        db: Database,
        rbac: SharedRbacService,
        authorization: Arc<AuthorizationService>,
    ) -> Arc<dyn IdentityFactPort> {
        Arc::new(Self::new(db, rbac, authorization))
    }

    async fn identity_fact(
        &self,
        account: &AccountCore,
        executor: &mut dyn Executor,
    ) -> crate::Result<HandlerIdentityFact> {
        let actor =
            AuditActor::new(account.base.id.clone(), account.secret.account().to_string(), account.kind);
        let can_login = self.rbac.qualified_permissions(&actor, &[], executor).await?.is_some();
        let inbound_eligible = self.execution_qualified(&actor, "purchase_receipt", executor).await?;
        let outbound_eligible = self.execution_qualified(&actor, "delivery", executor).await?;
        Ok(HandlerIdentityFact {
            user_id: account.base.id.clone(),
            display_name: account.name.clone(),
            account: account.secret.account().to_string(),
            can_login,
            inbound_eligible,
            outbound_eligible,
        })
    }

    async fn execution_qualified(
        &self,
        actor: &AuditActor,
        source: &str,
        executor: &mut dyn Executor,
    ) -> crate::Result<bool> {
        let target = AccessTarget::Candidate(ObjectFacts {
            resource: "work_item".into(),
            subject_type: FactValue::Known("FULFILLMENT_OPERATION".into()),
            subject_source_resource: FactValue::Known(source.into()),
            ..Default::default()
        });
        match self
            .authorization
            .require(actor, &internal::WORK_ITEM_EXECUTION_QUALIFICATION, target, executor)
            .await
        {
            Ok(()) => Ok(true),
            Err(IdentityError::Forbidden(_)) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

#[async_trait]
impl IdentityFactPort for MongoWarehouseIdentity {
    async fn handler_identity(
        &self,
        account_id: &str,
        executor: &mut dyn Executor,
    ) -> crate::Result<Option<HandlerIdentityFact>> {
        let account = self
            .db
            .accounts()
            .find_work_item_account(account_id, executor)
            .await
            .map_err(crate::Error::from)?;
        match account {
            Some(account) => Ok(Some(self.identity_fact(&account, executor).await?)),
            None => Ok(None),
        }
    }

    async fn admin_handler_identities(
        &self,
        executor: &mut dyn Executor,
    ) -> crate::Result<Vec<HandlerIdentityFact>> {
        let accounts = self
            .db
            .accounts()
            .list_by_kind(AccountKind::Admin, executor)
            .await
            .map_err(crate::Error::from)?;
        let mut facts = Vec::new();
        for account in accounts {
            facts.push(self.identity_fact(&account, executor).await?);
        }
        Ok(facts)
    }
}
