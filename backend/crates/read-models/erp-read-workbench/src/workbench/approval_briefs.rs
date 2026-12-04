//! 已授权审批实例的精确提交版本展示来源。

use std::collections::HashSet;

use erp_workflow::entity::approval_integration::display_snapshot::ApprovalBriefSource;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::service::approval::execution::runtime_service::RuntimeInstanceListItem;
use persistence_core::Executor;

use super::authority::WorkItemFactsReader;
use super::facts::{WorkbenchFactsReader, WorkbenchObjectFact, object_policy};
use crate::Result;

/// 单据的精确提交版本对应的展示事实。
pub struct ApprovalBrief {
    pub root_document_id: String,
    pub counterparty_label: Option<String>,
    pub impact_summary: Option<String>,
    pub source: ApprovalBriefSource,
}

impl WorkItemFactsReader {
    /// 仅为调用方已授权的审批实例批量补齐摘要。版本缺失或无法精确匹配时保留空摘要。
    pub async fn approval_briefs(
        &self,
        instances: Vec<RuntimeInstanceListItem>,
        executor: &mut dyn Executor,
    ) -> Result<Vec<(RuntimeInstanceListItem, Option<ApprovalBrief>)>> {
        let keys = instances
            .iter()
            .filter_map(|item| {
                let policy = object_policy(WorkItemType::DocumentApproval, item.document_type.as_deref()?)?;
                Some((policy.object_kind, item.document_id.clone()?))
            })
            .collect::<HashSet<_>>();
        let facts = WorkbenchFactsReader::new(&self.db).load_object_facts(&keys, executor).await?;

        Ok(instances
            .into_iter()
            .map(|instance| {
                let brief = instance
                    .document_type
                    .as_deref()
                    .and_then(|kind| object_policy(WorkItemType::DocumentApproval, kind))
                    .and_then(|policy| facts.get(&(policy.object_kind, instance.document_id.clone()?)))
                    .and_then(|fact| approval_brief(fact, instance.subject_version));
                (instance, brief)
            })
            .collect())
    }
}

pub(super) fn approval_brief(fact: &WorkbenchObjectFact, version: Option<u32>) -> Option<ApprovalBrief> {
    let subject = if fact.display.subject_briefs.is_empty() {
        if version.is_none() || version != fact.display.approval_subject_version {
            return None;
        }
        None
    } else {
        Some(fact.display.subject_briefs.get(&version?.to_string())?)
    };
    let source = match subject {
        Some(subject) => subject.brief_source.as_ref(),
        None => fact.display.brief_source.as_ref(),
    }?;
    Some(ApprovalBrief {
        root_document_id: fact.display.root_document_id.clone(),
        counterparty_label: subject
            .map(|value| value.counterparty_label.clone())
            .unwrap_or_else(|| fact.display.counterparty_label.clone()),
        impact_summary: subject
            .map(|value| value.impact_summary.clone())
            .unwrap_or_else(|| fact.display.impact_summary.clone()),
        source: source.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workbench::WorkbenchSubjectDisplay;
    use crate::workbench::brief::{BriefLine, BriefSection, ObjectBriefSource};

    // 验证工作台审批跟踪：同单据两个提交保留各自金额与明细；两个入口消费同一组摘要字段。
    #[test]
    fn shared_summary_selects_exact_submission_and_never_substitutes_latest() {
        let mut fact = WorkbenchObjectFact::from_authority(erp_workflow::ports::ObjectFact::new(
            "po",
            "采购单 PO1",
            "starter",
        ));
        for (version, amount, title) in [(1, "¥920", "礼盒"), (2, "¥1,840", "礼盒新版")] {
            let source = ObjectBriefSource {
                amount_label: Some(amount.into()),
                extra_sections: vec![BriefSection {
                    label: "付款条件".into(),
                    value: "先款 50%".into(),
                    numeric: false,
                    object_id: None,
                }],
                lines: vec![BriefLine {
                    title: title.into(),
                    quantity: Some("1 盒".into()),
                    due_label: None,
                }],
                ..Default::default()
            };
            fact.display.brief_source = Some(source.clone());
            fact.display.subject_briefs.insert(
                version.to_string(),
                WorkbenchSubjectDisplay {
                    counterparty_label: Some("供应商".into()),
                    brief_source: Some(source),
                    ..Default::default()
                },
            );
        }

        let old = approval_brief(&fact, Some(1)).unwrap();
        let latest = approval_brief(&fact, Some(2)).unwrap();
        assert_eq!(old.counterparty_label.as_deref(), Some("供应商"));
        assert_eq!(old.source.lines[0].title, "礼盒");
        assert_eq!(latest.source.lines[0].title, "礼盒新版");
        assert_eq!(old.source.amount_label.as_deref(), Some("¥920"));

        assert!(approval_brief(&fact, Some(3)).is_none());
        assert!(approval_brief(&fact, None).is_none());
    }
    // 验证工作台审批跟踪：单据政策与工作台审批对象注册必须一一对应，执行类不能伪造审批入口。
    #[test]
    fn all_document_policies_match_workbench_approval_relations() {
        use erp_workflow::entity::document_registry::DocumentType;
        use erp_workflow::service::approval::policy::{ApprovalRequirement, policy_of};
        let relations = WorkItemType::registered_brief_relations();
        let mut required = 0;
        for document in DocumentType::ALL {
            let needs_approval =
                policy_of(document).unwrap().requirement() == ApprovalRequirement::ProcessRequired;
            assert_eq!(
                object_policy(WorkItemType::DocumentApproval, document.as_str()).is_some(),
                needs_approval,
                "{document:?}"
            );
            required += usize::from(needs_approval);
        }
        assert_eq!(required, 15);
        assert_eq!(
            relations.iter().filter(|r| r.work_item_type == WorkItemType::DocumentApproval).count(),
            required
        );
    }

    // 验证工作台审批跟踪：没有提交表的资金和库存单据不允许拿新版本或已撤回草稿替代旧审批。
    #[test]
    fn mutable_document_summary_requires_proven_approval_version() {
        let mut fact = WorkbenchObjectFact::from_authority(erp_workflow::ports::ObjectFact::new(
            "refund",
            "退款单",
            "starter",
        ));
        fact.display.brief_source =
            Some(ObjectBriefSource { amount_label: Some("¥200".into()), ..Default::default() });
        assert!(approval_brief(&fact, Some(1)).is_none());

        fact.display.approval_subject_version = Some(2);
        assert!(approval_brief(&fact, Some(1)).is_none());
        assert!(approval_brief(&fact, None).is_none());
        assert!(approval_brief(&fact, Some(2)).is_some());

        fact.display.root_document_id = "parent".into();
        assert_eq!(approval_brief(&fact, Some(2)).unwrap().root_document_id, "parent");
        assert_eq!(fact.authority.root_document_id, "refund", "页面路由不得改变授权根对象");
    }
}
