//! 询价字段、任务分配及完整根对象事实；不解释或组合权限规则。
use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::ResourceTargets;
use erp_identity::entity::authorization::{
    AccessContext, AccessFact, FactKind, FactValue, ObjectFacts, QueryModel, QueryModelKey, QueryOutput,
    RelationKey,
};
use erp_identity::ports::{AccessFactsPort, AccessMapping, QueryFragment, RelationMapping};
use erp_workflow::entity::work_item::{WorkItem, WorkItemStatus, WorkItemType};
use erp_workflow::repository::{WorkItemExt, WorkItemRepositoryExt};
use mongodb::Database;
use mongodb::bson::{Bson, doc};
use persistence_core::Executor;
pub(crate) struct TaskInquiryMapping {
    model: QueryModel,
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
        let relation = match fact {
            AccessFact::AssignedTo => doc! {"owner_user_id": context.actor.id()},
            AccessFact::Participant if !matches!(context.permission.action(), "list" | "detail") => {
                doc! {"completed_by": context.actor.id(), "owner_user_id": context.actor.id()}
            },
            AccessFact::Participant => doc! {"completed_by": context.actor.id()},
            AccessFact::Completed(completed) => {
                doc! {"status": if *completed { "COMPLETED" } else { "OPEN" }, "owner_user_id": context.actor.id()}
            },
            _ => {
                return Err(erp_identity::Error::ValidationError(
                    "当前查询条件不支持此采购询价授权范围，请调整后重试".into(),
                ));
            },
        };
        Ok(QueryFragment::Exists {
            collection: Database::WORK_ITEMS.into(),
            bindings: doc! {"inquiry_id": "$id"},
            pipeline: vec![doc! {"$match": {"$and": [
                {"deleted_at": 0_i64, "business_object_type": "sales_inquiry", "work_item_type": "SALES_INQUIRY_PROCESSING", "status": {"$in": ["OPEN", "COMPLETED"]}},
                {"$expr": {"$eq": ["$business_object_id", "$$inquiry_id"]}}, relation
            ]}}],
        })
    }
    fn relation(&self, _: &RelationKey, _: &AccessContext) -> erp_identity::Result<RelationMapping> {
        Err(erp_identity::Error::ValidationError("采购询价没有来源映射".into()))
    }
}

pub(crate) struct TaskFacts {
    db: Database,
}
#[async_trait]
impl AccessFactsPort for TaskFacts {
    async fn load(
        &self,
        _: &AccessContext,
        ids: &ResourceTargets,
        executor: &mut dyn Executor,
    ) -> erp_identity::Result<Vec<ObjectFacts>> {
        let mut objects = Vec::new();
        for id in ids.ids() {
            if let Some(task) = self.db.work_items().find_work_item(id, executor).await?
                && task.work_item_type == WorkItemType::SalesInquiryProcessing
                && task.business_object_type == "sales_inquiry"
                && task.status != WorkItemStatus::Closed
            {
                objects.push(task_object(&task));
            }
        }
        Ok(objects)
    }
}
fn task_object(task: &WorkItem) -> ObjectFacts {
    ObjectFacts {
        resource: "procurement_inquiry".into(),
        id: task.base.id.clone(),
        version: task.base.version.to_string(),
        assignee_id: FactValue::Known(task.owner_user_id.clone()),
        participants: FactValue::Known(task.completed_by.clone().into_iter().collect()),
        completed: FactValue::Known(task.status == WorkItemStatus::Completed),
        ..Default::default()
    }
}

/// 供应用注册采购询价任务授权事实读取器，用原执行器按精确任务身份取证。
pub fn procurement_facts(db: Database) -> Arc<dyn AccessFactsPort> {
    Arc::new(TaskFacts { db })
}
/// 构造实际任务关系查询映射。用数据库存在性关联证明完整任务关系。
pub fn procurement_mapping() -> Arc<dyn AccessMapping> {
    Arc::new(TaskInquiryMapping {
        model: model(
            "procurement_inquiry",
            "procurement_inquiries",
            [FactKind::Assignee, FactKind::Participants, FactKind::Completed].into(),
        ),
    })
}
fn model(resource: &str, key: &str, facts: std::collections::BTreeSet<FactKind>) -> QueryModel {
    QueryModel {
        key: QueryModelKey::parse(key).expect("固定询价模型"),
        resource: resource.into(),
        collection: "sales_inquiries".into(),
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
    #[test]
    fn procurement_mapping_uses_real_task_existence_and_exact_current_owner_for_internal_data() {
        let mapping = procurement_mapping();
        let mut context = context();
        context.permission = sales_inquiry_permissions::INTERNAL_FEE_BASES;
        context.resource = "procurement_inquiry".into();
        for fact in [AccessFact::AssignedTo, AccessFact::Participant, AccessFact::Completed(false)] {
            let QueryFragment::Exists { collection, bindings, pipeline } =
                mapping.predicate(&fact, &context).unwrap()
            else {
                panic!("task relations must be read in the database query");
            };
            assert_eq!(collection, Database::WORK_ITEMS);
            assert_eq!(bindings, doc! {"inquiry_id": "$id"});
            let clauses = pipeline[0].get_document("$match").unwrap().get_array("$and").unwrap();
            assert_eq!(clauses[2].as_document().unwrap().get_str("owner_user_id").unwrap(), "sales");
        }
        assert!(mapping.predicate(&AccessFact::Owned, &context).is_err());
    }

    #[test]
    fn procurement_task_facts_follow_reassignment_completion_and_real_version() {
        use erp_core::ids::WorkItemId;
        use erp_workflow::entity::work_item::{
            AssignmentSource, WorkItemData, WorkItemPriority, inquiry_subject_version,
        };
        let mut task = WorkItem::new_with_responsibility_scope(
            WorkItemId::new("task"),
            WorkItemData {
                work_item_type: WorkItemType::SalesInquiryProcessing,
                business_object_type: "sales_inquiry".into(),
                business_object_id: "inquiry".into(),
                subject_version: inquiry_subject_version(2),
                owner_role: "inquiry_buyer".into(),
                owner_organization_id: "org".into(),
                owner_user_id: "buyer".into(),
                assignment_source: AssignmentSource::SystemRule,
                priority: WorkItemPriority::Normal,
                due_at: None,
                reason_code: None,
                impact_summary: None,
            },
            "inquiry:buyer",
            vec!["a".into()],
        )
        .unwrap();

        let before = task_object(&task);
        assert_eq!(before.assignee_id, FactValue::Known(Some("buyer".into())));
        assert_eq!(before.completed, FactValue::Known(false));

        task.reassign("next", Instant::now()).unwrap();
        task.complete_by_domain_command("next", Instant::now()).unwrap();
        let after = task_object(&task);
        assert_eq!(after.version, task.base.version.to_string());
        assert_eq!(after.assignee_id, FactValue::Known(Some("next".into())));
        assert_eq!(after.participants, FactValue::Known(["next".into()].into()));
        assert_eq!(after.completed, FactValue::Known(true));
    }
}
