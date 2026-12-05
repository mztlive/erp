//! 合同命令和模板的客户及签约主体事实装配。

use std::sync::Arc;

use async_trait::async_trait;
use erp_contract::authorization::ContractAccess;
use erp_contract::ports::{SigningCompanyFact, SigningCompanyPort};
use erp_contract::repository::authorization::creation_facts;
use erp_contract::{ContractService, ContractTemplateService, CustomerFactsPort, Result};
use erp_core::ids::CustomerAccountId;
use erp_customer::CustomerExt;
use erp_customer::authorization::CustomerFacts;
use erp_customer::repository::prelude::*;
use erp_identity::AuthorizationService;
use erp_party::{PartyExt, PartyStatus};
use mongodb::Database;
use persistence_core::Executor;

struct MongoContractCustomers(Database);

#[async_trait]
impl CustomerFactsPort for MongoContractCustomers {
    async fn active_customer(
        &self,
        customer_id: &CustomerAccountId,
        executor: &mut dyn Executor,
    ) -> Result<Option<bool>> {
        Ok(self
            .0
            .customer_accounts()
            .find_customer(customer_id.as_ref(), executor)
            .await?
            .map(|account| account.is_active()))
    }
}

struct MongoSigningCompanies(Database);

#[async_trait]
impl SigningCompanyPort for MongoSigningCompanies {
    async fn company(&self, id: &str, executor: &mut dyn Executor) -> Result<Option<SigningCompanyFact>> {
        let Some(party) = self.0.parties().find_by_id(id, executor).await? else {
            return Ok(None);
        };
        Ok(party.company_profile.map(|profile| SigningCompanyFact {
            name: profile.legal_name,
            active: party.stable.status == PartyStatus::Active,
        }))
    }
}

/// 构造复用共享授权服务和真实客户事实的合同访问器。
pub fn contract_access(db: Database, authorization: Arc<AuthorizationService>) -> ContractAccess {
    let customer_facts = CustomerFacts::shared(db.clone());
    ContractAccess::new(db, authorization, creation_facts(customer_facts))
}

/// 装配以客户和签约主体事实校验归档资格的合同服务。
pub fn contract_service(db: Database, authorization: Arc<AuthorizationService>) -> ContractService {
    ContractService::new(
        db.clone(),
        Arc::new(MongoContractCustomers(db.clone())),
        Arc::new(MongoSigningCompanies(db.clone())),
        contract_access(db, authorization),
    )
}

/// 装配签约主体资格与共享授权服务，供合同模板维护和领号。
pub fn contract_template_service(
    db: Database,
    authorization: Arc<AuthorizationService>,
) -> ContractTemplateService {
    ContractTemplateService::new(db.clone(), Arc::new(MongoSigningCompanies(db)), authorization)
}
