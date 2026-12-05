//! 财务真实对象事实及共享入口调用；授权组合由 identity 固定。
use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::entity::authorization::{AccessContext, ObjectFacts, RelatedObjects, RelationKey};
use erp_identity::{AccessFactsPort, ResourceTargets, Result as IdentityResult};
use erp_procurement::authorization::PurchaseFacts;
use erp_sales::repository::sales_order::authorization::load_sales_facts;
use erp_workflow::repository::DocumentRegistryExt;
use erp_workflow::repository::document_registry::DocumentParticipantRepositoryExt;
use mongodb::Database;
use persistence_core::Executor;

/// 为固定财务资源读取其根对象与真实来源。
pub fn financial_facts(db: Database, resource: &str) -> Arc<dyn AccessFactsPort> {
    Arc::new(FinancialFacts::new(db, resource))
}

struct FinancialFacts {
    db: Database,
    resource: String,
}
impl FinancialFacts {
    fn new(db: Database, resource: &str) -> Self {
        Self { db, resource: resource.into() }
    }
}
#[async_trait]
impl AccessFactsPort for FinancialFacts {
    async fn load(
        &self,
        context: &AccessContext,
        targets: &ResourceTargets,
        executor: &mut dyn Executor,
    ) -> IdentityResult<Vec<ObjectFacts>> {
        if matches!(
            self.resource.as_str(),
            "customer_refund" | "supplier_refund" | "receipt_reversal" | "payment_reversal"
        ) {
            return self.movements(context, targets, executor).await;
        }
        let rows = erp_finance::repository::authorization::financial_source_facts(
            &self.db,
            &self.resource,
            &context.permission,
            targets,
            executor,
        )
        .await?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let mut root = row.root;
            for (resource, relation, ids) in [
                ("sales_order", "sales_source", row.sales_ids),
                ("purchase_order", "purchase_source", row.purchase_ids),
                ("supplier_settlement_statement", "settlement_source", row.settlement_ids),
            ] {
                let objects = source_objects(&self.db, context, resource, &ids, executor).await?;
                root.relations
                    .insert(RelationKey::parse(relation)?, RelatedObjects { expected_ids: ids, objects });
            }
            result.push(root);
        }
        Ok(result)
    }
}

impl FinancialFacts {
    async fn movements(
        &self,
        context: &AccessContext,
        targets: &ResourceTargets,
        executor: &mut dyn Executor,
    ) -> IdentityResult<Vec<ObjectFacts>> {
        let rows = erp_returns::repository::authorization::movement_facts(
            &self.db,
            &self.resource,
            targets,
            executor,
        )
        .await?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let mut root = row.root;
            for source in row.sources {
                let (relation, resource, id) = self.movement_source(source, executor).await?;
                let ids = id.into_iter().collect::<BTreeSet<_>>();
                let targets = ResourceTargets::new(&ids.iter().map(String::as_str).collect::<Vec<_>>())?;
                let objects = Self::new(self.db.clone(), resource).load(context, &targets, executor).await?;
                root.relations
                    .insert(RelationKey::parse(relation)?, RelatedObjects { expected_ids: ids, objects });
            }
            result.push(root);
        }
        Ok(result)
    }
    async fn movement_source(
        &self,
        source: erp_returns::repository::authorization::MovementSource,
        executor: &mut dyn Executor,
    ) -> IdentityResult<(&'static str, &'static str, Option<String>)> {
        use erp_finance::repository::approval_sources::RefundEntry;
        use erp_returns::repository::authorization::MovementSource::*;
        let (relation, resource, entry, id) = match source {
            Receipt(id) => return Ok(("receipt_source", "customer_receipt", id)),
            Payment(id) => return Ok(("payment_source", "supplier_payment", id)),
            ReceivableEntry(id) => ("receivable_source", "receivable_account", RefundEntry::Receivable, id),
            PayableEntry(id) => ("payable_source", "payable_account", RefundEntry::Payable, id),
        };
        let account = match id {
            Some(id) => Some(entry.account(&self.db, &id, executor).await?),
            None => None,
        };
        Ok((relation, resource, account))
    }
}
async fn source_objects(
    db: &Database,
    context: &AccessContext,
    resource: &str,
    ids: &BTreeSet<String>,
    executor: &mut dyn Executor,
) -> IdentityResult<Vec<ObjectFacts>> {
    let context = AccessContext { resource: resource.into(), model: None, ..context.clone() };
    let targets = ResourceTargets::new(&ids.iter().map(String::as_str).collect::<Vec<_>>())?;
    match resource {
        "sales_order" => {
            let participants = db
                .document_participants()
                .document_ids_in(context.actor.id(), &ids.iter().cloned().collect::<Vec<_>>(), executor)
                .await?;
            load_sales_facts(db, context.actor.id(), &targets, &participants, executor).await
        },
        "purchase_order" => PurchaseFacts::new(db.clone()).load(&context, &targets, executor).await,
        "supplier_settlement_statement" => {
            erp_supply::repository::supplier_settlement::funds_scope::source_facts(db, &targets, executor)
                .await
        },
        _ => Err(errors::actual_finance_source_unknown()),
    }
}

mod errors {
    use erp_identity::Error;

    pub(super) fn actual_finance_source_unknown() -> Error {
        Error::ValidationError("未知财务实际来源".into())
    }
}
