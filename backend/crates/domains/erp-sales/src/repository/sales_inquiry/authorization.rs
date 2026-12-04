//! 询价字段、任务分配及完整根对象事实；不解释或组合权限规则。
use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::ResourceTargets;
use erp_identity::entity::authorization::{
    AccessContext, AccessFact, FactKind, FactValue, ObjectFacts, QueryModel, QueryModelKey, QueryOutput,
    RelationKey,
};
use erp_identity::ports::{AccessFactsPort, AccessMapping, QueryFragment, RelationMapping};
use mongodb::Database;
use mongodb::bson::{Bson, doc};
use persistence_core::Executor;

use crate::entity::sales_inquiry::SalesInquiry;
use crate::repository::SalesInquiryExt;
pub(crate) struct InquiryMapping(pub(crate) QueryModel);

#[async_trait]
impl AccessMapping for InquiryMapping {
    fn model(&self) -> &QueryModel {
        &self.0
    }
    fn key(&self, _: &AccessContext) -> erp_identity::Result<Bson> {
        Ok("$id".into())
    }
    fn records(&self, _: &AccessContext) -> erp_identity::Result<QueryFragment> {
        Ok(QueryFragment::Match(doc! { "deleted_at": 0_i64 }))
    }
    fn predicate(&self, fact: &AccessFact, context: &AccessContext) -> erp_identity::Result<QueryFragment> {
        let condition = match fact {
            AccessFact::Owned => doc! { "sales_owner_user_id": context.actor.id() },
            AccessFact::OrganizationIn(ids) => {
                doc! { "business_org_unit_id": { "$in": ids.iter().collect::<Vec<_>>() } }
            },
            AccessFact::Collaborating => doc! { "id": { "$in": [] } },
            _ => {
                return Err(erp_identity::Error::ValidationError(
                    crate::error::messages::sales_inquiry::QUERY_INQUIRY_UNSUPPORTED.into(),
                ));
            },
        };
        Ok(QueryFragment::Match(condition))
    }
    fn relation(&self, _: &RelationKey, _: &AccessContext) -> erp_identity::Result<RelationMapping> {
        Err(erp_identity::Error::ValidationError(
            crate::error::messages::sales_inquiry::INQUIRY_SOURCE_INVALID.into(),
        ))
    }
}

pub(crate) struct InquiryFacts {
    pub(crate) db: Database,
}
#[async_trait]
impl AccessFactsPort for InquiryFacts {
    async fn load(
        &self,
        _: &AccessContext,
        ids: &ResourceTargets,
        executor: &mut dyn Executor,
    ) -> erp_identity::Result<Vec<ObjectFacts>> {
        let mut rows = Vec::new();
        for id in ids.ids() {
            let inquiry = self.db.sales_inquiries().find_by_id(id, executor).await?;
            if let Some(inquiry) = inquiry {
                rows.push(object(&inquiry));
            }
        }
        Ok(rows)
    }
}
pub(crate) fn object(inquiry: &SalesInquiry) -> ObjectFacts {
    ObjectFacts {
        resource: "sales_inquiry".into(),
        id: inquiry.base.id.clone(),
        version: inquiry.base.version.to_string(),
        owner_id: FactValue::Known(Some(inquiry.sales_owner_user_id.clone())),
        org_unit_id: FactValue::Known(Some(inquiry.business_org_unit_id.clone())),
        collaborators: FactValue::Known(Default::default()),
        ..Default::default()
    }
}

// 新对象候选只提供可信归属，不携带已有记录版本。
pub fn inquiry_candidate(inquiry: &SalesInquiry) -> ObjectFacts {
    let mut candidate = object(inquiry);
    candidate.version.clear();
    candidate
}

/// 供应用注册询价对象授权事实读取器，按请求的执行器读取真实询价，不缓存当前对象。
pub fn inquiry_facts(db: Database) -> Arc<dyn AccessFactsPort> {
    Arc::new(InquiryFacts { db })
}
/// 构造静态销售询价查询映射。当前责任与组织的字段映射。
pub fn inquiry_mapping() -> Arc<dyn AccessMapping> {
    Arc::new(InquiryMapping(model(
        "sales_inquiry",
        "sales_inquiries",
        [FactKind::Owner, FactKind::Organization, FactKind::Collaborators].into(),
    )))
}
type TaskPredicate = fn(&AccessFact, &AccessContext) -> erp_identity::Result<QueryFragment>;

/// 采购询价以本域询价为根，工作流域提供任务存在性查询片段。
pub fn procurement_mapping(task_predicate: TaskPredicate) -> Arc<dyn AccessMapping> {
    Arc::new(TaskInquiryMapping {
        model: model(
            "procurement_inquiry",
            "procurement_inquiries",
            [FactKind::Assignee, FactKind::Participants, FactKind::Completed].into(),
        ),
        task_predicate,
    })
}

struct TaskInquiryMapping {
    model: QueryModel,
    task_predicate: TaskPredicate,
}

impl AccessMapping for TaskInquiryMapping {
    fn model(&self) -> &QueryModel {
        &self.model
    }
    fn key(&self, _: &AccessContext) -> erp_identity::Result<Bson> {
        Ok("$id".into())
    }
    fn records(&self, _: &AccessContext) -> erp_identity::Result<QueryFragment> {
        Ok(QueryFragment::Match(doc! {"deleted_at": 0_i64}))
    }
    fn predicate(&self, fact: &AccessFact, context: &AccessContext) -> erp_identity::Result<QueryFragment> {
        (self.task_predicate)(fact, context)
    }
    fn relation(&self, _: &RelationKey, _: &AccessContext) -> erp_identity::Result<RelationMapping> {
        Err(erp_identity::Error::ValidationError("采购询价没有来源映射".into()))
    }
}

fn model(resource: &str, key: &str, facts: std::collections::BTreeSet<FactKind>) -> QueryModel {
    QueryModel {
        key: QueryModelKey::parse(key).expect("固定询价模型"),
        resource: resource.into(),
        collection: Database::SALES_INQUIRIES.into(),
        id_field: "id".into(),
        output: QueryOutput::Object,
        facts,
    }
}

#[cfg(test)]
mod tests {
    use application_core::AuditActor;
    use erp_core::AccountKind;
    use erp_core::common::time::Instant;
    use erp_identity::entity::authorization::{FactKind, QueryModelKey, QueryOutput};
    use erp_permissions::sales_inquiry as sales_inquiry_permissions;

    use super::*;

    fn context() -> AccessContext {
        AccessContext {
            actor: AuditActor::new("sales".into(), "sales".into(), AccountKind::Admin),
            permission: sales_inquiry_permissions::QUERY_SALES_LIST,
            resource: "sales_inquiry".into(),
            model: None,
            as_of: Instant::from_unix_secs(1),
        }
    }
    fn mapping() -> InquiryMapping {
        InquiryMapping(QueryModel {
            key: QueryModelKey::parse("sales_inquiries").unwrap(),
            resource: "sales_inquiry".into(),
            collection: Database::SALES_INQUIRIES.into(),
            id_field: "id".into(),
            output: QueryOutput::Object,
            facts: [FactKind::Owner, FactKind::Organization, FactKind::Collaborators].into(),
        })
    }
    #[test]
    fn inquiry_mapping_uses_current_responsibility_and_rejects_unavailable_dimensions() {
        let mapping = mapping();
        let context = context();

        let QueryFragment::Match(owner) = mapping.predicate(&AccessFact::Owned, &context).unwrap() else {
            panic!("owner fact must use current sales owner");
        };
        assert_eq!(owner, doc! {"sales_owner_user_id":"sales"});

        let QueryFragment::Match(org) =
            mapping.predicate(&AccessFact::OrganizationIn(["org".into()].into()), &context).unwrap()
        else {
            panic!("organization must use the inquiry business organization");
        };
        assert_eq!(org, doc! {"business_org_unit_id":{"$in":["org"]}});

        assert!(mapping.predicate(&AccessFact::WarehouseIn(["warehouse".into()].into()), &context).is_err());
        assert!(mapping.relation(&RelationKey::parse("other").unwrap(), &context).is_err());
    }
    #[test]
    fn new_inquiry_candidate_keeps_ownership_without_claiming_a_persisted_revision() {
        use crate::entity::sales_inquiry::{InquiryCreateData, InquiryRequirementData};
        let inquiry = SalesInquiry::create(
            "new".into(),
            "INQ-1".into(),
            InquiryCreateData {
                customer_id: "customer".into(),
                customer_name: "客户".into(),
                sales_owner_user_id: "owner".into(),
                business_org_unit_id: "org".into(),
                deadline_at: Instant::from_unix_secs(1_900_000_000),
                copied_from_inquiry_id: None,
                draft: InquiryRequirementData::default(),
            },
        )
        .unwrap();
        assert!(!object(&inquiry).version.is_empty());

        let candidate = inquiry_candidate(&inquiry);
        assert!(candidate.version.is_empty());
        assert_eq!(candidate.owner_id, FactValue::Known(Some("owner".into())));
        assert_eq!(candidate.org_unit_id, FactValue::Known(Some("org".into())));
    }
}
