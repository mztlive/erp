//! 单个销售事实翻译；不组合权限规则。

mod quality;
pub use quality::QualitySalesMapping;

use async_trait::async_trait;
use erp_identity::Result;
use erp_identity::entity::authorization::{
    AccessContext, AccessFact, FactKind, FactValue, ObjectFacts, QueryModel, QueryModelKey, QueryOutput,
    RelationKey, ResourceTargets,
};
use erp_identity::ports::{AccessMapping, QueryFragment, RelationMapping};
use mongodb::Database;
use mongodb::bson::{Bson, doc};
use persistence_core::Executor;

use crate::entity::sales_order::SalesOrder;
use crate::repository::SalesOrderExt;

/// 将销售行映射为固定资源模型，供组合层登记复用。
pub struct SalesMapping {
    model: QueryModel,
    history: fn(&AccessContext) -> QueryFragment,
}
impl SalesMapping {
    /// 初始化固定销售行模型，供销售授权事实使用。
    ///
    /// # 参数
    /// history 为工作流提供的历史参与过滤条件，resource 与 key 绑定服务端资源和查询模型。
    ///
    /// # 返回
    /// 不执行查询的 Mapping。
    ///
    /// # 错误
    /// 非法模型标识拒绝。
    pub fn new(history: fn(&AccessContext) -> QueryFragment, resource: &str, key: &str) -> Result<Self> {
        Ok(Self {
            history,
            model: QueryModel {
                key: QueryModelKey::parse(key)?,
                resource: resource.into(),
                collection: Database::SALES_ORDERS.into(),
                id_field: "id".into(),
                output: QueryOutput::Object,
                facts: [
                    FactKind::Owner,
                    FactKind::Collaborators,
                    FactKind::Organization,
                    FactKind::SettlementParty,
                    FactKind::Warehouse,
                    FactKind::HistoryParticipants,
                ]
                .into(),
            },
        })
    }
}
#[async_trait]
impl AccessMapping for SalesMapping {
    fn model(&self) -> &QueryModel {
        &self.model
    }
    fn key(&self, _: &AccessContext) -> Result<Bson> {
        Ok("$id".into())
    }
    fn records(&self, _: &AccessContext) -> Result<QueryFragment> {
        Ok(QueryFragment::Match(doc! {"deleted_at":0}))
    }
    fn predicate(&self, fact: &AccessFact, context: &AccessContext) -> Result<QueryFragment> {
        match fact {
            AccessFact::Owned => Ok(QueryFragment::Match(doc! {"sales_owner_user_id":context.actor.id()})),
            AccessFact::Collaborating => Ok(QueryFragment::Match(doc! {"$expr":false})),
            AccessFact::OrganizationIn(ids) => {
                Ok(QueryFragment::Match(doc! {"business_org_unit_id":{"$in":ids.iter().collect::<Vec<_>>()}}))
            },
            AccessFact::SettlementPartyIn(ids) => {
                Ok(QueryFragment::Match(doc! {"settlement_party_id":{"$in":ids.iter().collect::<Vec<_>>()}}))
            },
            AccessFact::WarehouseIn(_) => Ok(QueryFragment::Match(doc! {"$expr":false})),
            AccessFact::HistoryParticipant => Ok((self.history)(context)),
            _ => Err(crate::error::messages::sales_order::sales_authorization_fact_unsupported()),
        }
    }
    fn relation(&self, _: &RelationKey, _: &AccessContext) -> Result<RelationMapping> {
        Err(crate::error::messages::sales_order::sales_order_source_relation_missing())
    }
}
/// 读取已限定的销售单，并合并执行器内取得的历史参与事实。
pub async fn load_sales_facts(
    db: &Database,
    actor_id: &str,
    ids: &ResourceTargets,
    participants: &[String],
    executor: &mut dyn Executor,
) -> Result<Vec<ObjectFacts>> {
    let mut result = Vec::new();
    for id in ids.ids() {
        if let Some(order) = db.sales_orders().find_by_id(id, executor).await? {
            let mut facts = sales_facts(&order);
            if participants.contains(id) {
                facts.history_participants = FactValue::Known([actor_id.to_owned()].into());
            }
            result.push(facts);
        }
    }
    Ok(result)
}

// 组装销售授权事实时，从业务已校验的完整销售单生成候选归属事实。
//
// 调用参数：
// order 为业务实体，不能直接反序列化为授权凭证。
//
// 同对象读取器采用相同归属字段的候选事实。
pub(crate) fn sales_facts(order: &SalesOrder) -> ObjectFacts {
    ObjectFacts {
        resource: "sales_order".into(),
        id: order.base.id.clone(),
        version: order.base.version.to_string(),
        owner_id: FactValue::Known(Some(order.sales_owner_user_id.to_string())),
        org_unit_id: FactValue::Known(Some(order.business_org_unit_id.to_string())),
        settlement_party_id: FactValue::Known(Some(order.settlement_party_id.to_string())),
        warehouse_id: FactValue::Known(None),
        collaborators: FactValue::Known(Default::default()),
        history_participants: FactValue::Known(Default::default()),
        ..Default::default()
    }
}
