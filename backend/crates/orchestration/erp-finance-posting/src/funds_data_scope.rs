//! 资金授权辅助 adapter：展开目录条件；资金读取必须经真实来源授权入口。

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use erp_finance::ports::funds_scope::FundsDataScopePort;
use erp_finance::repository::invoice_grants::InvoiceGrantFacts;
use erp_identity::AuthorizationService;
use erp_identity::repository::OrganizationRepository;
use erp_query_error::Result as ReadResult;
use erp_read_finance::finance::funds_scope::FundsAccess;
use erp_read_finance::ports::invoice_grants::InvoiceGrantReadiness;
use erp_workflow::authorization::record_grants::invoice_pending;
use mongodb::Database;
use persistence_core::Executor;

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
        let state = OrganizationRepository::new(&self.db)
            .state(executor)
            .await
            .map_err(erp_finance::Error::RepositoryError)?;
        Ok(erp_identity::entity::organization::OrgTree::new(&state.units)?
            .expand_all(org_unit_ids, include_descendants)?)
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
        Ok(invoice_pending(
            &self.db,
            request_id,
            recipient,
            &InvoiceGrantFacts::new(self.db.clone()),
            executor,
        )
        .await?)
    }
}
