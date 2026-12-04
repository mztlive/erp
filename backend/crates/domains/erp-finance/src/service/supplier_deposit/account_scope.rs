//! 预存款账户的授权事实由本域绑定到账户锁定的付款主体与供应商身份。
use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::entity::authorization::{AccessContext, FactValue, ObjectFacts};
use erp_identity::{AccessFactsPort, ResourceTargets, Result};
use mongodb::Database;
use persistence_core::Executor;

use crate::entity::supplier_deposit::DepositAccountIdentity;
use crate::ports::supplier_deposit_scope::DepositScopeSources;
use crate::repository::SupplierDepositExt;

impl DepositScopeSources {
    /// 为身份域提供财务账户的授权事实读取器。
    pub fn account_facts(self, db: Database) -> Arc<dyn AccessFactsPort> {
        Arc::new(DepositFacts { db, sources: self })
    }

    /// 复用当前执行器，按实际付款主体与供应商构造单账户授权事实。
    pub async fn identity_facts(
        &self,
        db: &Database,
        id: &str,
        identity: &DepositAccountIdentity,
        version: &str,
        executor: &mut dyn Executor,
    ) -> Result<ObjectFacts> {
        let payer = (self.payer_version)(db, &identity.payer_party_id, executor).await?;
        let supplier = (self.supplier_scope)(db, &identity.supplier_id, executor).await?;

        Ok(ObjectFacts {
            resource: "supplier_deposit".into(),
            id: id.into(),
            version: format!("{version}:{payer}:{}", supplier.version),
            owner_id: supplier.owner_id,
            org_unit_id: supplier.org_unit_id,
            collaborators: FactValue::Known(Default::default()),
            settlement_party_id: FactValue::Known(Some(identity.payer_party_id.clone())),
            ..Default::default()
        })
    }
}

struct DepositFacts {
    db: Database,
    sources: DepositScopeSources,
}
#[async_trait]
impl AccessFactsPort for DepositFacts {
    async fn load(
        &self,
        _: &AccessContext,
        ids: &ResourceTargets,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ObjectFacts>> {
        let mut records = Vec::new();
        for id in ids.ids() {
            let Some(account) = self.db.supplier_deposit_accounts().find_by_id(id, executor).await? else {
                continue;
            };
            let version = account.base.version.to_string();
            let facts =
                self.sources.identity_facts(&self.db, id, &account.identity, &version, executor).await?;
            records.push(facts);
        }
        Ok(records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::supplier_deposit::DepositCurrency;

    #[tokio::test]
    async fn deposit_scope_uses_the_account_payer_and_supplier_versions() {
        let sources = DepositScopeSources {
            payer_version: |_, id, _| {
                Box::pin(async move {
                    assert_eq!(id, "payer");
                    Ok(7)
                })
            },
            supplier_scope: |_, id, _| {
                Box::pin(async move {
                    assert_eq!(id, "supplier");
                    Ok(ObjectFacts {
                        version: "9".into(),
                        owner_id: FactValue::Known(Some("owner".into())),
                        org_unit_id: FactValue::Known(Some("org".into())),
                        ..Default::default()
                    })
                })
            },
        };
        let db = mongodb::Client::with_uri_str("mongodb://127.0.0.1:1").await.unwrap().database("scope");
        let identity = DepositAccountIdentity {
            payer_party_id: "payer".into(),
            supplier_id: "supplier".into(),
            external_account_ref: "external".into(),
            currency: DepositCurrency::CNY,
        };
        let facts = sources
            .identity_facts(&db, "account", &identity, "3", &mut persistence_core::NoTransaction)
            .await
            .unwrap();
        assert_eq!(facts.resource, "supplier_deposit");
        assert_eq!(facts.id, "account");
        assert_eq!(facts.version, "3:7:9");
        assert_eq!(facts.owner_id, FactValue::Known(Some("owner".into())));
        assert_eq!(facts.org_unit_id, FactValue::Known(Some("org".into())));
        assert_eq!(facts.settlement_party_id, FactValue::Known(Some("payer".into())));
        assert_eq!(facts.collaborators, FactValue::Known(Default::default()));
    }
}
