//! 销售事实在质量入口按需展开真实客户关系。
use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::entity::authorization::{AccessContext, ObjectFacts, RelatedObjects, RelationKey};
use erp_identity::{AccessFactsPort, AccessMapping, ResourceTargets, Result};
use erp_permissions::{internal, sales_order};
use erp_read_reporting::customer_quality::QualitySalesMapping;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::sales_order::authorization::{SalesMapping, load_sales_facts};
use erp_workflow::repository::DocumentRegistryExt;
use erp_workflow::repository::document_registry::DocumentParticipantRepositoryExt;
use mongodb::Database;
use persistence_core::Executor;

use crate::wiring::errors::authorization as authorization_errors;

pub(super) struct SalesObjects {
    pub db: Database,
    pub customers: Arc<dyn AccessFactsPort>,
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
                .ok_or_else(authorization_errors::sales_order_missing)?;
            if object.version != order.base.version.to_string() {
                return Err(authorization_errors::sales_facts_changed());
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

// 复用销售与客户实现绑定固定销售查询入口。
// 根事实、固定查询绑定及供资金来源复用的销售 Mapping。
// 查询模型或真实来源描述不匹配时拒绝。
pub(super) fn bindings(
    db: Database,
    customers: Arc<dyn AccessFactsPort>,
    customer_mapping: Arc<dyn AccessMapping>,
) -> Result<(super::FactsBindings, super::MappingBindings, Arc<dyn AccessMapping>)> {
    let sales: Arc<dyn AccessMapping> = Arc::new(SalesMapping::new(
        erp_workflow::repository::document_registry::history_participant_filter,
        "sales_order",
        "sales_orders",
    )?);
    let facts: super::FactsBindings = vec![("sales_order".into(), Arc::new(SalesObjects { db, customers }))];
    let mut mappings: super::MappingBindings = [
        sales_order::LIST,
        sales_order::DETAIL,
        internal::PURCHASE_EXPENSE_SOURCE,
        internal::SALES_ORDER_PROFIT_LOSS_READ,
        internal::SALES_ORDER_EXTRA_COST_READ,
        internal::SALES_CHANGE_DRAFT_READ,
        internal::CUSTOMER_QUALITY_HISTORY,
    ]
    .into_iter()
    .map(|p| (p, sales.clone()))
    .collect();
    mappings.push((internal::CUSTOMER_QUALITY_CUSTOMERS, customer_mapping.clone()));
    mappings.push((
        internal::CUSTOMER_QUALITY_CURRENT,
        Arc::new(QualitySalesMapping::new(sales.clone(), customer_mapping)?),
    ));
    Ok((facts, mappings, sales))
}
