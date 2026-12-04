//! 合同详情在同一读取阶段授权并补齐版本时间线和负责销售姓名。
use application_core::AuditActor;
use async_trait::async_trait;
use erp_contract::authorization::{CompiledScope, ContractAccess};
use erp_contract::dto::contract::{ContractDetailView, ContractRevisionView, ContractView};
use erp_contract::entity::contract::Contract;
use erp_contract::ports::ContractDetailProjection;
use erp_contract::repository::ContractExt;
use erp_contract::repository::prelude::*;
use erp_core::ids::ContractId;
use erp_identity::AccountDirectoryService;
use erp_permissions::contract;
use mongodb::Database;
use persistence_core::{Executor, Transactional};

use crate::{Result, errors};

/// 查询合同详情并投影已经授权的命令结果。
#[derive(Clone)]
pub struct ContractDetailReadService {
    db: Database,
    access: ContractAccess,
    accounts: AccountDirectoryService,
}

impl ContractDetailReadService {
    /// 绑定合同数据库和共享授权服务。
    pub fn new(db: Database, access: ContractAccess) -> Self {
        Self { accounts: AccountDirectoryService::new(db.clone()), db, access }
    }

    /// 在读取事务中查询合同和不可变版本，补齐负责销售姓名后复核原授权凭证。
    pub async fn contract_detail(&self, id: &str, actor: &AuditActor) -> Result<ContractDetailView> {
        let service = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { read(&service, &id, &actor, executor).await })
            })
            .await
    }
}

#[async_trait]
impl ContractDetailProjection for ContractDetailReadService {
    async fn project(
        &self,
        contract: Contract,
        executor: &mut dyn Executor,
    ) -> erp_contract::Result<ContractDetailView> {
        let revisions = self
            .db
            .contract_revisions()
            .list_by_contract(&ContractId::new(contract.base.id.clone()), executor)
            .await?;
        let shared_sales_user_ids = contract.shared_sales_user_ids.clone();
        let view: ContractView = contract.into();
        let names = match &view.owner_user_id {
            Some(id) => self.accounts.names(std::slice::from_ref(id), executor).await?,
            None => Default::default(),
        };
        Ok(ContractDetailView {
            shared_sales_user_ids,
            owner_user_name: view.owner_user_id.as_ref().and_then(|id| names.get(id).cloned()),
            owner_user_id: view.owner_user_id,
            id: view.id,
            contract_no: view.contract_no,
            customer_id: view.customer_id,
            settlement_party_id: view.settlement_party_id,
            status: view.status,
            current_revision_id: view.current_revision_id,
            created_at: view.created_at,
            version: view.version,
            revisions: revisions.into_iter().map(ContractRevisionView::from).collect(),
        })
    }
}

/// 详情读取所需的三个阶段；不对业务调用方开放授权凭证。
#[async_trait]
trait DetailRead: Sync {
    type Scope: Send + Sync;

    // 在原执行器生成固定合同详情查询。
    async fn query(&self, actor: &AuditActor, executor: &mut dyn Executor) -> Result<Self::Scope>;
    // 授权过滤根合同后，补齐完整详情。
    async fn load(
        &self,
        id: &str,
        scope: &Self::Scope,
        executor: &mut dyn Executor,
    ) -> Result<ContractDetailView>;
    // 在全部异步补齐之后核验原凭证，失败时丢弃详情。
    async fn validate(&self, scope: &Self::Scope, executor: &mut dyn Executor) -> Result<()>;
}

#[async_trait]
impl DetailRead for ContractDetailReadService {
    type Scope = CompiledScope;

    async fn query(&self, actor: &AuditActor, executor: &mut dyn Executor) -> Result<Self::Scope> {
        self.access.resolve(actor, &contract::DETAIL, executor).await
    }

    async fn load(
        &self,
        id: &str,
        scope: &Self::Scope,
        executor: &mut dyn Executor,
    ) -> Result<ContractDetailView> {
        let contract = self
            .db
            .contracts()
            .find_authorized(id, scope, executor)
            .await?
            .ok_or_else(errors::contract_detail_not_visible)?;
        self.project(contract, executor).await
    }

    async fn validate(&self, scope: &Self::Scope, executor: &mut dyn Executor) -> Result<()> {
        scope.validate(executor).await
    }
}

// 业务详情只能在原查询凭证完成交付检查之后返回。
async fn read(
    port: &impl DetailRead,
    id: &str,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<ContractDetailView> {
    let scope = port.query(actor, executor).await?;
    let view = port.load(id, &scope, executor).await?;
    port.validate(&scope, executor).await?;
    Ok(view)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use erp_core::AccountKind;
    use persistence_core::NoTransaction;

    use super::*;
    use crate::Error;
    use erp_contract::entity::contract::ContractStatus;

    struct Reads {
        denied: bool,
        expires_during_load: bool,
        calls: Mutex<Vec<(&'static str, usize)>>,
    }

    impl Reads {
        fn record(&self, step: &'static str, executor: &mut dyn Executor) {
            self.calls.lock().unwrap().push((step, executor as *mut dyn Executor as *mut () as usize));
        }
    }

    #[async_trait]
    impl DetailRead for Reads {
        type Scope = &'static str;

        async fn query(&self, _: &AuditActor, executor: &mut dyn Executor) -> Result<Self::Scope> {
            self.record("query", executor);
            if self.denied {
                return Err(Error::Forbidden("无合同详情权限".into()));
            }
            Ok("original-proof")
        }

        async fn load(
            &self,
            id: &str,
            scope: &Self::Scope,
            executor: &mut dyn Executor,
        ) -> Result<ContractDetailView> {
            assert_eq!(*scope, "original-proof");
            self.record("complete-detail", executor);
            Ok(ContractDetailView {
                shared_sales_user_ids: vec![],
                owner_user_id: Some("sales".into()),
                owner_user_name: Some("销售".into()),
                id: id.into(),
                contract_no: "HT-1".into(),
                customer_id: "customer".into(),
                settlement_party_id: "company".into(),
                status: ContractStatus::Effective,
                current_revision_id: None,
                created_at: 1,
                version: 1,
                revisions: vec![],
            })
        }

        async fn validate(&self, scope: &Self::Scope, executor: &mut dyn Executor) -> Result<()> {
            assert_eq!(*scope, "original-proof");
            self.record("validate", executor);
            if self.expires_during_load {
                return Err(Error::ConflictError("DATA_SCOPE_CHANGED：授权关系已到期".into()));
            }
            Ok(())
        }
    }

    // 验证允许结果仅在完整补齐后的交付检查成功时返回，三个阶段复用执行器。
    #[tokio::test]
    async fn complete_detail_is_delivered_only_after_original_proof_validation() {
        let port = Reads { denied: false, expires_during_load: false, calls: Mutex::new(vec![]) };
        let actor = AuditActor::new("sales".into(), "sales".into(), AccountKind::Admin);
        let mut executor = NoTransaction;
        let pointer = &mut executor as *mut NoTransaction as usize;
        let result = read(&port, "contract", &actor, &mut executor).await.unwrap();
        assert_eq!(result.id, "contract");
        assert_eq!(result.owner_user_name.as_deref(), Some("销售"));
        assert_eq!(
            *port.calls.lock().unwrap(),
            [("query", pointer), ("complete-detail", pointer), ("validate", pointer)]
        );
    }

    // 验证首次拒绝不读取业务数据，补齐中到期不交付已经读取的详情。
    #[tokio::test]
    async fn denial_stops_loading_and_expiry_discards_the_complete_detail() {
        let actor = AuditActor::new("sales".into(), "sales".into(), AccountKind::Admin);
        for (denied, expires) in [(true, false), (false, true)] {
            let port = Reads { denied, expires_during_load: expires, calls: Mutex::new(vec![]) };
            let result = read(&port, "contract", &actor, &mut NoTransaction).await;
            if denied {
                assert!(matches!(result, Err(Error::Forbidden(_))));
            } else {
                assert!(
                    matches!(result, Err(Error::ConflictError(message)) if message.starts_with("DATA_SCOPE_CHANGED"))
                );
            }
            let steps = port.calls.lock().unwrap().iter().map(|(step, _)| *step).collect::<Vec<_>>();
            assert_eq!(
                steps,
                if denied { vec!["query"] } else { vec!["query", "complete-detail", "validate"] }
            );
        }
    }
}
