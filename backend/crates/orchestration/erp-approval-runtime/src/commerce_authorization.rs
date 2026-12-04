//! 为采购、库存和销售的授权读取跨域来源事实，复用调用方的执行器。
use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::entity::authorization::{
    AccessContext, FactValue, ObjectFacts, RelatedObjects, RelationKey,
};
use erp_identity::{AccessFactsPort, ResourceTargets, Result};
use erp_inventory::authorization::InventoryFacts;
use erp_permissions::internal;
use erp_procurement::authorization::PurchaseFacts;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::sales_order::authorization::load_sales_facts;
use erp_workflow::DocumentRegistryExt;
use erp_workflow::repository::document_registry::DocumentParticipantRepositoryExt;
use mongodb::Database;
use persistence_core::Executor;

/// 读取采购事实，并在允许查询历史时读取流程参与记录。
pub fn purchase_objects(db: Database) -> Arc<dyn AccessFactsPort> {
    Arc::new(PurchaseObjects { db })
}

/// 为库存事实补齐仓库授权关系。
pub fn inventory_objects(db: Database, warehouses: Arc<dyn AccessFactsPort>) -> Arc<dyn AccessFactsPort> {
    Arc::new(InventoryObjects { inner: InventoryFacts::new(db), warehouses })
}

/// 读取销售事实及流程参与记录，并在当前质量入口读取真实客户关系。
pub fn sales_objects(db: Database, customers: Arc<dyn AccessFactsPort>) -> Arc<dyn AccessFactsPort> {
    Arc::new(SalesObjects { db, customers })
}

struct PurchaseObjects {
    db: Database,
}
#[async_trait]
impl AccessFactsPort for PurchaseObjects {
    async fn load(
        &self,
        context: &AccessContext,
        ids: &ResourceTargets,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ObjectFacts>> {
        let mut rows = PurchaseFacts::new(self.db.clone()).load(context, ids, executor).await?;
        if !context.allows_history()? {
            return Ok(rows);
        }
        let targets = ids.ids().iter().cloned().collect::<Vec<_>>();
        let participants = self
            .db
            .document_participants()
            .document_ids_in(context.actor.id(), &targets, executor)
            .await?
            .into_iter()
            .collect::<BTreeSet<_>>();
        for row in &mut rows {
            participants_for(row, context.actor.id(), &participants);
        }
        Ok(rows)
    }
}

fn participants_for(object: &mut ObjectFacts, actor: &str, participants: &BTreeSet<String>) {
    object.collaborators = FactValue::Known(BTreeSet::new());
    object.history_participants = FactValue::Known(if participants.contains(&object.id) {
        [actor.into()].into()
    } else {
        BTreeSet::new()
    });
}

struct InventoryObjects {
    inner: InventoryFacts,
    warehouses: Arc<dyn AccessFactsPort>,
}

#[async_trait]
impl AccessFactsPort for InventoryObjects {
    async fn load(
        &self,
        context: &AccessContext,
        ids: &ResourceTargets,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ObjectFacts>> {
        let mut rows = self.inner.load(context, ids, executor).await?;
        for row in &mut rows {
            let FactValue::Known(Some(warehouse_id)) = &row.warehouse_id else { continue };
            let targets = ResourceTargets::new(&[warehouse_id])?;
            let source_context =
                AccessContext { resource: "warehouse".into(), model: None, ..context.clone() };
            let objects = self.warehouses.load(&source_context, &targets, executor).await?;
            row.relations.insert(
                RelationKey::parse("warehouse")?,
                RelatedObjects { expected_ids: [warehouse_id.clone()].into(), objects },
            );
        }
        Ok(rows)
    }
}

struct SalesObjects {
    db: Database,
    customers: Arc<dyn AccessFactsPort>,
}

#[async_trait]
impl AccessFactsPort for SalesObjects {
    async fn load(
        &self,
        context: &AccessContext,
        ids: &ResourceTargets,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ObjectFacts>> {
        let targets = ids.ids().iter().cloned().collect::<Vec<_>>();
        let participants =
            self.db.document_participants().document_ids_in(context.actor.id(), &targets, executor).await?;
        let mut objects =
            load_sales_facts(&self.db, context.actor.id(), ids, &participants, executor).await?;
        if context.permission != internal::CUSTOMER_QUALITY_CURRENT {
            return Ok(objects);
        }
        for object in &mut objects {
            let order = self
                .db
                .sales_orders()
                .find_by_id(&object.id, executor)
                .await?
                .ok_or_else(errors::sales_order_missing)?;
            if object.version != order.base.version.to_string() {
                return Err(errors::sales_facts_changed());
            }
            let id = order.customer_id.to_string();
            let customer_context =
                AccessContext { resource: "customer".into(), model: None, ..context.clone() };
            let targets = ResourceTargets::new(&[&id])?;
            let customers = self.customers.load(&customer_context, &targets, executor).await?;
            object.relations.insert(
                RelationKey::parse("customer")?,
                RelatedObjects { expected_ids: [id].into(), objects: customers },
            );
        }
        Ok(objects)
    }
}

mod errors {
    use erp_identity::Error;

    pub(super) fn sales_order_missing() -> Error {
        Error::NotFound("销售单不存在".into())
    }

    pub(super) fn sales_facts_changed() -> Error {
        Error::ConflictError("销售事实读取期间发生变化".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn participant_facts_do_not_turn_other_documents_or_empty_relations_into_history() {
        let mut object = ObjectFacts { id: "purchase".into(), ..Default::default() };
        participants_for(&mut object, "buyer", &["other".into()].into());
        assert_eq!(object.history_participants, FactValue::Known(BTreeSet::new()));
        participants_for(&mut object, "buyer", &["purchase".into()].into());
        assert_eq!(object.history_participants, FactValue::Known(["buyer".into()].into()));
    }
}
