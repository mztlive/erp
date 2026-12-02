//! 动态来源只在提交前解析；运行期间由实例绑定重建人员。
use bpm::graph::DefinitionGraph;
use bpm::model::{ApprovalInstanceAssignee, ApprovalNodeDefinition, ApprovalProcessInstance};
use erp_core::common::time::Instant;
use persistence_core::Executor;

use super::assignee_source::{AssigneeSource, MissingAssigneePolicy};
use super::business_adapter::ensure_separation_of_duties;
use super::policy::require_process_required;
use super::process_kind::document_type_of;
use crate::entity::document_registry::DocumentType;
use crate::ports::{ApproverDirectory, ApproverResolutionContext, DynamicResolutionOutcome};
use crate::{Error, Result};

/// 按本次申请人和单据解析动态节点；不写回已发布定义。
/// 无有效节点、动态来源不可用或违反岗位分离时拒绝启动。
pub async fn resolve_graph(
    directory: &impl ApproverDirectory,
    mut graph: DefinitionGraph,
    applicant: &str,
    subject_id: &str,
    at: Instant,
    ex: &mut dyn Executor,
) -> Result<DefinitionGraph> {
    let document_type = document_type_of(graph.definition.process_kind);
    for node in &mut graph.nodes {
        let source = AssigneeSource::from_rule(node.assignee_rule.as_deref())?;
        if source == AssigneeSource::Specified {
            continue;
        }
        let context = resolution_context(node, source, document_type, applicant, subject_id)?;
        match directory.resolve(context, source, at, ex).await.map_err(|error| match error {
            Error::ValidationError(message) => node_validation_error(node, message),
            other => other,
        })? {
            DynamicResolutionOutcome::Resolved(mut resolved) => {
                resolved.resolution.subject_id = resolution_subject(context, source).into();
                node.assignee_participant_id = Some(resolved.participant.participant_id);
                node.assignee_label_snapshot = resolved.participant.name;
                node.resolution = Some(resolved.resolution);
                node.resolved_skipped = false;
                node.skip_reason = None;
            },
            DynamicResolutionOutcome::Skipped { reason } => {
                if source != AssigneeSource::DocumentProcurementOwner
                    || context.missing_policy != Some(MissingAssigneePolicy::AutoSkip)
                {
                    return Err(node_validation_error(node, "此审批节点不允许自动跳过"));
                }
                node.assignee_participant_id = None;
                node.resolution = None;
                node.resolved_skipped = true;
                node.skip_reason = Some(reason);
            },
        }
        node.validate_assignment().map_err(|error| node_validation_error(node, error))?;
    }

    if graph.nodes.iter().all(|node| node.resolved_skipped) {
        return Err(crate::error::messages::approval::approval_workflow_node_disallowed());
    }
    let policy = require_process_required(document_type)?;
    ensure_separation_of_duties(policy.separation_of_duties_policy, applicant, &graph.assignee_ids())?;
    Ok(graph)
}

/// 写入实例前，在原事务按冻结定义的规则和策略复验动态指派或跳过状态。
/// 负责人、来源或指派发生变化，跳过状态漂移，或当前解析不再合格时拒绝提交。
pub async fn revalidate_assignments(
    directory: &impl ApproverDirectory,
    instance: &ApprovalProcessInstance,
    graph: &DefinitionGraph,
    assignments: &[ApprovalInstanceAssignee],
    at: Instant,
    ex: &mut dyn Executor,
) -> Result<()> {
    if graph.definition.process_kind != instance.process_kind {
        return Err(crate::error::messages::approval::approver_binding_mismatch());
    }
    let frozen_graph = graph.clone().with_frozen_assignees(instance, assignments).map_err(|error| {
        tracing::debug!(%error, "无法还原本次提交的冻结审批人绑定");
        crate::error::messages::approval::approver_binding_mismatch()
    })?;
    let document_type = document_type_of(instance.process_kind);
    for node in &frozen_graph.nodes {
        let source = AssigneeSource::from_rule(node.assignee_rule.as_deref())?;
        if source == AssigneeSource::Specified {
            continue;
        }
        let context = resolution_context(
            node,
            source,
            document_type,
            instance.started_by.as_str(),
            instance.subject.subject_id(),
        )?;
        if node
            .resolution
            .as_ref()
            .is_some_and(|frozen| frozen.subject_id != resolution_subject(context, source))
        {
            return Err(node_validation_error(node, "审批人来源与本次审批不一致，请重新提交"));
        }
        let current = directory.resolve(context, source, at, ex).await?;
        let unchanged = match (&node.resolution, current) {
            (Some(frozen), DynamicResolutionOutcome::Resolved(resolved)) => {
                node.assignee_participant_id.as_ref() == Some(&resolved.participant.participant_id)
                    && resolved.resolution.source_id == frozen.source_id
                    && resolved.resolution.assignment_id == frozen.assignment_id
            },
            (None, DynamicResolutionOutcome::Skipped { .. }) => {
                node.resolved_skipped
                    && source == AssigneeSource::DocumentProcurementOwner
                    && context.missing_policy == Some(MissingAssigneePolicy::AutoSkip)
            },
            _ => false,
        };
        if !unchanged {
            return Err(node_validation_error(node, "审批人或自动跳过状态已变化，请重新提交以更新审批路线"));
        }
    }
    Ok(())
}

fn resolution_context<'a>(
    node: &'a ApprovalNodeDefinition,
    source: AssigneeSource,
    document_type: DocumentType,
    applicant: &'a str,
    subject_id: &'a str,
) -> Result<ApproverResolutionContext<'a>> {
    if !source.is_supported_for(document_type) {
        return Err(node_validation_error(node, "此单据类型不支持该审批人来源"));
    }
    if source == AssigneeSource::DocumentProcurementOwner && subject_id.trim().is_empty() {
        return Err(node_validation_error(node, "找不到审批关联的业务单据"));
    }
    let missing_policy = MissingAssigneePolicy::from_rule(node.missing_assignee_policy.as_deref())?;
    let fallback_user_id = node.fallback_assignee_participant_id.as_ref().map(|id| id.as_str());
    let valid_policy = match source {
        AssigneeSource::DocumentProcurementOwner => matches!(
            (missing_policy, fallback_user_id),
            (Some(MissingAssigneePolicy::AutoSkip), None)
                | (Some(MissingAssigneePolicy::FallbackUser), Some(_))
        ),
        _ => missing_policy.is_none() && fallback_user_id.is_none(),
    };
    if !valid_policy {
        return Err(node_validation_error(node, "审批人来源与缺失策略不匹配"));
    }
    Ok(ApproverResolutionContext { applicant, document_type, subject_id, missing_policy, fallback_user_id })
}

fn resolution_subject(context: ApproverResolutionContext<'_>, source: AssigneeSource) -> &str {
    match source {
        AssigneeSource::DocumentProcurementOwner => context.subject_id,
        _ => context.applicant,
    }
}

fn node_validation_error(node: &ApprovalNodeDefinition, error: impl std::fmt::Display) -> Error {
    Error::ValidationError(crate::error::formatting::approval!(node_invalid, node.node_name, error = error))
}

#[cfg(test)]
mod tests {
    use bpm::engine::{DecideCommand, Eligibility, StartCommand, decide, start};
    use bpm::ids::{ApprovalNodeExecutionId, ApprovalProcessInstanceId};
    use bpm::model::types::{ApprovalAssigneeBindingSource, ApprovalDecision};
    use bpm::model::{ApprovalParticipant, AssigneeResolution, SubjectRef};
    use bpm::{ParticipantId, Timestamp};
    use persistence_core::NoTransaction;

    use super::super::definition::test_support::two_node_publish_graph;
    use super::*;
    use crate::ports::ResolvedApprover;
    use crate::service::approval::execution::start_input::start_bindings;

    struct Directory {
        user: &'static str,
        assignment: &'static str,
        fail: bool,
    }
    impl ApproverDirectory for Directory {
        async fn resolve(
            &self,
            context: ApproverResolutionContext<'_>,
            source: AssigneeSource,
            at: Instant,
            _: &mut dyn Executor,
        ) -> Result<DynamicResolutionOutcome> {
            if self.fail {
                return Err(Error::ValidationError("未配置负责人".into()));
            }
            Ok(DynamicResolutionOutcome::Resolved(ResolvedApprover {
                participant: ApprovalParticipant {
                    participant_id: ParticipantId::new(self.user).unwrap(),
                    name: "负责人甲".into(),
                },
                resolution: AssigneeResolution {
                    rule: source.rule().unwrap().into(),
                    subject_id: context.applicant.into(),
                    source_id: "team".into(),
                    source_name: "销售一组".into(),
                    assignment_id: self.assignment.into(),
                    participant_name: "负责人甲".into(),
                    resolved_at: Timestamp::from_unix_secs(at.unix_secs()).unwrap(),
                },
            }))
        }
    }
    fn graph() -> DefinitionGraph {
        let mut graph = two_node_publish_graph();
        graph.nodes[0].assignee_participant_id = None;
        graph.nodes[0].assignee_rule = Some("APPLICANT_TEAM_LEADER".into());
        graph
            .definition
            .publish(ParticipantId::new("admin").unwrap(), Timestamp::from_unix_secs(2).unwrap())
            .unwrap();
        graph
    }
    fn start_graph(resolved: &DefinitionGraph) -> Result<bpm::engine::TransitionPlan> {
        let bindings = start_bindings(resolved, |_| None, "空定义")?;
        start(
            StartCommand {
                instance_id: ApprovalProcessInstanceId::new("instance"),
                process_kind: resolved.definition.process_kind,
                subject: SubjectRef::new(document_type_of(resolved.definition.process_kind).as_str(), "doc")
                    .unwrap(),
                subject_version: 1,
                started_by: ParticipantId::new("applicant").unwrap(),
                entry_execution_id: ApprovalNodeExecutionId::new("exec1"),
                now: Timestamp::from_unix_secs(10).unwrap(),
            },
            resolved,
            &bindings,
        )
        .map_err(crate::service::approval::execution::map_engine_error)
    }

    struct NamedDirectory {
        bad_source: Option<AssigneeSource>,
        bad_name: String,
    }
    impl ApproverDirectory for NamedDirectory {
        async fn resolve(
            &self,
            context: ApproverResolutionContext<'_>,
            source: AssigneeSource,
            at: Instant,
            ex: &mut dyn Executor,
        ) -> Result<DynamicResolutionOutcome> {
            let directory = Directory { user: "leader", assignment: "a1", fail: false };
            let DynamicResolutionOutcome::Resolved(mut resolved) =
                directory.resolve(context, source, at, ex).await?
            else {
                unreachable!("测试目录只返回已分配结果");
            };
            resolved.resolution.source_name = "部".repeat(100);
            resolved.resolution.participant_name = "张三".into();
            let mut resolved =
                ResolvedApprover::new(resolved.participant.participant_id, resolved.resolution)?;
            if self.bad_source == Some(source) {
                // A faulty port can bypass the constructor; graph validation must still reject it.
                resolved.participant.name = self.bad_name.clone();
                resolved.resolution.participant_name = self.bad_name.clone();
            }
            Ok(DynamicResolutionOutcome::Resolved(resolved))
        }
    }
    fn both_dynamic() -> DefinitionGraph {
        let mut graph = graph();
        graph.nodes[1].assignee_participant_id = None;
        graph.nodes[1].assignee_rule = Some("APPLICANT_DEPARTMENT_LEADER".into());
        graph
    }
    #[tokio::test]
    async fn long_organization_names_allow_entry_and_later_execution() {
        let original = both_dynamic();
        let directory = NamedDirectory { bad_source: None, bad_name: String::new() };
        let resolved = resolve_graph(
            &directory,
            original.clone(),
            "applicant",
            "doc",
            Instant::from_unix_secs(10),
            &mut NoTransaction,
        )
        .await
        .unwrap();

        let plan = start_graph(&resolved).unwrap();
        assert_eq!(plan.created_executions[0].assignee_name_snapshot, "张三");
        for binding in &plan.created_assignees {
            let snapshot = binding.resolution.as_ref().unwrap();
            assert_eq!(snapshot.source_name, "部".repeat(100));
            assert_eq!(snapshot.participant_name, "张三");
        }

        let restored = original.with_frozen_assignees(&plan.instance, &plan.created_assignees).unwrap();
        let eligible = |index: usize| Eligibility::Eligible {
            participant: restored.nodes[index].assignee().unwrap().clone(),
            assignee_name_snapshot: restored.nodes[index].assignee_label_snapshot.clone(),
        };
        let next = decide(
            plan.instance,
            plan.created_executions[0].clone(),
            &restored,
            DecideCommand {
                decision: ApprovalDecision::Approve,
                reason: None,
                actor: restored.nodes[0].assignee().unwrap().clone(),
                current_eligibility: eligible(0),
                next_eligibility: eligible(1),
                next_execution_id: ApprovalNodeExecutionId::new("long-org-exec2"),
                next_execution_no: 2,
                now: Timestamp::from_unix_secs(11).unwrap(),
            },
        )
        .unwrap();
        assert_eq!(next.created_executions[0].node_key, "n2");
        assert_eq!(next.created_executions[0].assignee_name_snapshot, "张三");
    }
    #[tokio::test]
    async fn invalid_names_on_any_dynamic_node_reject_before_start() {
        for source in [AssigneeSource::ApplicantTeamLeader, AssigneeSource::ApplicantDepartmentLeader] {
            for bad_name in [" ".into(), "人".repeat(43)] {
                let directory = NamedDirectory { bad_source: Some(source), bad_name };
                let error = resolve_graph(
                    &directory,
                    both_dynamic(),
                    "applicant",
                    "doc",
                    Instant::from_unix_secs(10),
                    &mut NoTransaction,
                )
                .await
                .unwrap_err();
                assert!(
                    matches!(error, Error::ValidationError(message) if message.contains("节点") && message.contains("审批人显示名"))
                );
            }
        }
        let directory = NamedDirectory { bad_source: None, bad_name: String::new() };
        let mut resolved = resolve_graph(
            &directory,
            both_dynamic(),
            "applicant",
            "doc",
            Instant::from_unix_secs(10),
            &mut NoTransaction,
        )
        .await
        .unwrap();
        resolved.nodes[1].resolution.as_mut().unwrap().participant_name = "不一致".into();
        assert!(start_graph(&resolved).is_err());
        resolved.nodes[1].assignee_label_snapshot = "人".repeat(43);
        resolved.nodes[1].resolution.as_mut().unwrap().participant_name = "人".repeat(43);
        assert!(start_graph(&resolved).is_err());
    }

    #[tokio::test]
    async fn resolves_freezes_and_reloads_original_person() {
        let original = graph();
        let directory = Directory { user: "leader", assignment: "a1", fail: false };
        let at = Instant::from_unix_secs(10);
        let resolved =
            resolve_graph(&directory, original.clone(), "applicant", "doc", at, &mut NoTransaction)
                .await
                .unwrap();
        assert!(original.nodes[0].assignee_participant_id.is_none());

        let plan = start_graph(&resolved).unwrap();
        revalidate_assignments(
            &directory,
            &plan.instance,
            &original,
            &plan.created_assignees,
            at,
            &mut NoTransaction,
        )
        .await
        .unwrap();

        let changed = Directory { user: "new-leader", assignment: "a2", fail: false };
        assert!(
            revalidate_assignments(
                &changed,
                &plan.instance,
                &original,
                &plan.created_assignees,
                at,
                &mut NoTransaction
            )
            .await
            .is_err()
        );

        assert!(
            original.clone().with_frozen_assignees(&plan.instance, &plan.created_assignees[..1]).is_err()
        );
        let mut tampered = plan.created_assignees.clone();
        tampered[0].resolution.as_mut().unwrap().subject_id = "other".into();
        assert!(original.clone().with_frozen_assignees(&plan.instance, &tampered).is_err());

        let restored = original.with_frozen_assignees(&plan.instance, &plan.created_assignees).unwrap();
        assert_eq!(restored.nodes[0].assignee().unwrap().as_str(), "leader");
        assert_eq!(restored.nodes[0].resolution.as_ref().unwrap().source_name, "销售一组");

        let eligible = |index: usize| Eligibility::Eligible {
            participant: restored.nodes[index].assignee().unwrap().clone(),
            assignee_name_snapshot: restored.nodes[index].assignee_label_snapshot.clone(),
        };
        let next = decide(
            plan.instance,
            plan.created_executions[0].clone(),
            &restored,
            DecideCommand {
                decision: ApprovalDecision::Approve,
                reason: None,
                actor: restored.nodes[0].assignee().unwrap().clone(),
                current_eligibility: eligible(0),
                next_eligibility: eligible(1),
                next_execution_id: ApprovalNodeExecutionId::new("exec2"),
                next_execution_no: 2,
                now: Timestamp::from_unix_secs(11).unwrap(),
            },
        )
        .unwrap();
        assert_eq!(next.created_executions[0].node_key, "n2");

        let rejected = decide(
            next.instance,
            next.created_executions[0].clone(),
            &restored,
            DecideCommand {
                decision: ApprovalDecision::Reject,
                reason: Some("重新核对".into()),
                actor: restored.nodes[1].assignee().unwrap().clone(),
                current_eligibility: eligible(1),
                next_eligibility: eligible(0),
                next_execution_id: ApprovalNodeExecutionId::new("exec3"),
                next_execution_no: 3,
                now: Timestamp::from_unix_secs(12).unwrap(),
            },
        )
        .unwrap();
        assert!(rejected.created_executions.is_empty());
        assert_eq!(rejected.instance.current_round_no, 1);
        assert!(rejected.instance.status.is_terminal());
    }
    #[tokio::test]
    async fn duplicate_leaders_keep_separate_nodes_and_copy_preserves_rules() {
        use bpm::graph::{CopiedNodeIdentity, copy_nodes_for_definition};
        use bpm::ids::{ApprovalNodeDefinitionId, ApprovalProcessDefinitionId};
        let mut original = graph();
        original.nodes[1].assignee_participant_id = None;
        original.nodes[1].assignee_rule = Some("APPLICANT_DEPARTMENT_LEADER".into());
        original.validate_linear().unwrap();

        let identities = (1..=2)
            .map(|i| CopiedNodeIdentity {
                node_id: ApprovalNodeDefinitionId::new(format!("copy{i}")),
                node_key: format!("copy{i}"),
            })
            .collect::<Vec<_>>();
        let copied = copy_nodes_for_definition(
            &original.nodes,
            ApprovalProcessDefinitionId::new("copy"),
            &identities,
            Timestamp::from_unix_secs(3).unwrap(),
        )
        .unwrap();
        assert_eq!(copied[0].assignee_rule, original.nodes[0].assignee_rule);
        assert_eq!(copied[1].assignee_rule, original.nodes[1].assignee_rule);
        assert!(copied.iter().all(|n| n.assignee_participant_id.is_none() && n.resolution.is_none()));

        let directory = Directory { user: "leader", assignment: "a1", fail: false };
        let resolved = resolve_graph(
            &directory,
            original,
            "applicant",
            "doc",
            Instant::from_unix_secs(10),
            &mut NoTransaction,
        )
        .await
        .unwrap();
        assert_eq!(resolved.nodes.len(), 2);
        assert_ne!(resolved.nodes[0].node_key, resolved.nodes[1].node_key);
        assert_eq!(resolved.nodes[0].assignee().unwrap(), resolved.nodes[1].assignee().unwrap());
    }

    #[tokio::test]
    async fn missing_leader_and_separation_failure_reject_start() {
        let at = Instant::from_unix_secs(10);
        let unavailable = Directory { user: "leader", assignment: "a1", fail: true };
        assert!(
            resolve_graph(&unavailable, graph(), "applicant", "doc", at, &mut NoTransaction).await.is_err()
        );
        let own = Directory { user: "applicant", assignment: "a1", fail: false };
        assert!(resolve_graph(&own, graph(), "applicant", "doc", at, &mut NoTransaction).await.is_err());
        let mut sales = graph();
        sales.definition.process_kind = bpm::ProcessKind::SalesOrder;
        assert!(resolve_graph(&own, sales, "applicant", "doc", at, &mut NoTransaction).await.is_ok());
    }

    struct ProcurementDirectory {
        policy: MissingAssigneePolicy,
        current: ProcurementResult,
        boundary: persistence_core::ExecutionBoundary,
    }

    #[derive(Clone, Copy)]
    enum ProcurementResult {
        Assigned { user: &'static str, source_id: &'static str, assignment_id: &'static str },
        Skipped,
        Ineligible,
    }

    impl ApproverDirectory for ProcurementDirectory {
        async fn resolve(
            &self,
            context: ApproverResolutionContext<'_>,
            source: AssigneeSource,
            at: Instant,
            ex: &mut dyn Executor,
        ) -> Result<DynamicResolutionOutcome> {
            assert_eq!(source, AssigneeSource::DocumentProcurementOwner);
            assert_eq!(context.document_type, DocumentType::SalesReturnCase);
            assert_eq!(context.applicant, "applicant");
            assert_eq!(context.subject_id, "doc");
            assert_eq!(context.missing_policy, Some(self.policy));
            let fallback =
                (self.policy == MissingAssigneePolicy::FallbackUser).then_some("fallback-reviewer");
            assert_eq!(context.fallback_user_id, fallback);
            assert!(self.boundary.is_current(ex));
            match self.current {
                ProcurementResult::Assigned { user, source_id, assignment_id } => {
                    Ok(DynamicResolutionOutcome::Resolved(ResolvedApprover::new(
                        ParticipantId::new(user).unwrap(),
                        AssigneeResolution {
                            rule: source.rule().unwrap().into(),
                            subject_id: context.subject_id.into(),
                            source_id: source_id.into(),
                            source_name: "原采购单".into(),
                            assignment_id: assignment_id.into(),
                            participant_name: "采购审批人".into(),
                            resolved_at: Timestamp::from_unix_secs(at.unix_secs()).unwrap(),
                        },
                    )?))
                },
                ProcurementResult::Skipped => {
                    Ok(DynamicResolutionOutcome::Skipped { reason: "没有原采购单".into() })
                },
                ProcurementResult::Ineligible => {
                    Err(Error::ValidationError("采购负责人已失去审批资格".into()))
                },
            }
        }
    }

    fn return_graph(policy: MissingAssigneePolicy) -> DefinitionGraph {
        let mut graph = graph();
        graph.definition.process_kind = bpm::ProcessKind::SalesReturnCase;
        let node = &mut graph.nodes[0];
        node.assignee_rule = AssigneeSource::DocumentProcurementOwner.rule().map(str::to_owned);
        node.missing_assignee_policy = Some(policy.as_str().into());
        if policy == MissingAssigneePolicy::FallbackUser {
            node.fallback_assignee_participant_id = Some(ParticipantId::new("fallback-reviewer").unwrap());
            node.fallback_assignee_label_snapshot = Some("兜底审批人".into());
        }
        graph
    }

    #[tokio::test]
    async fn transaction_recheck_detects_skipped_to_assigned_and_ineligible_drift() {
        let mut executor = persistence_core::ReadExecutor::default();
        let at = Instant::from_unix_secs(10);
        let policy = MissingAssigneePolicy::AutoSkip;
        let original = return_graph(policy);
        let mut directory = ProcurementDirectory {
            policy,
            current: ProcurementResult::Skipped,
            boundary: executor.boundary().unwrap(),
        };
        let resolved =
            resolve_graph(&directory, original.clone(), "applicant", "doc", at, &mut executor).await.unwrap();
        let plan = start_graph(&resolved).unwrap();
        assert_eq!(plan.created_executions[0].node_key, "n2");
        assert_eq!(plan.created_assignees[0].assignment_source, ApprovalAssigneeBindingSource::AutoSkipped);
        assert!(plan.created_assignees[0].current_assignee_participant_id.is_none());
        assert!(plan.created_assignees[0].resolution.is_none());
        assert_eq!(plan.created_assignees[0].skip_reason.as_deref(), Some("没有原采购单"));

        revalidate_assignments(
            &directory,
            &plan.instance,
            &original,
            &plan.created_assignees,
            at,
            &mut executor,
        )
        .await
        .unwrap();
        for current in [
            ProcurementResult::Assigned { user: "buyer", source_id: "po1", assignment_id: "po1" },
            ProcurementResult::Ineligible,
        ] {
            directory.current = current;
            assert!(matches!(
                revalidate_assignments(
                    &directory,
                    &plan.instance,
                    &original,
                    &plan.created_assignees,
                    at,
                    &mut executor
                )
                .await,
                Err(Error::ValidationError(_))
            ));
        }
    }

    #[tokio::test]
    async fn transaction_recheck_detects_each_assigned_identity_drift_and_assigned_to_skipped() {
        let mut executor = persistence_core::ReadExecutor::default();
        let at = Instant::from_unix_secs(10);
        let policy = MissingAssigneePolicy::AutoSkip;
        let original = return_graph(policy);
        let mut directory = ProcurementDirectory {
            policy,
            current: ProcurementResult::Assigned { user: "buyer", source_id: "po1", assignment_id: "po1" },
            boundary: executor.boundary().unwrap(),
        };
        let resolved =
            resolve_graph(&directory, original.clone(), "applicant", "doc", at, &mut executor).await.unwrap();
        let plan = start_graph(&resolved).unwrap();
        assert_eq!(plan.created_assignees[0].resolution.as_ref().unwrap().subject_id, "doc");
        revalidate_assignments(
            &directory,
            &plan.instance,
            &original,
            &plan.created_assignees,
            at,
            &mut executor,
        )
        .await
        .unwrap();
        for current in [
            ProcurementResult::Assigned { user: "other", source_id: "po1", assignment_id: "po1" },
            ProcurementResult::Assigned { user: "buyer", source_id: "po2", assignment_id: "po1" },
            ProcurementResult::Assigned { user: "buyer", source_id: "po1", assignment_id: "new-assignment" },
            ProcurementResult::Skipped,
        ] {
            directory.current = current;
            assert!(matches!(
                revalidate_assignments(&directory, &plan.instance, &original, &plan.created_assignees, at, &mut executor).await,
                Err(Error::ValidationError(message)) if message.contains("已变化")
            ));
        }
    }

    #[tokio::test]
    async fn fallback_policy_and_person_survive_freezing_and_are_used_on_recheck() {
        let mut executor = persistence_core::ReadExecutor::default();
        let at = Instant::from_unix_secs(10);
        let policy = MissingAssigneePolicy::FallbackUser;
        let original = return_graph(policy);
        let mut directory = ProcurementDirectory {
            policy,
            current: ProcurementResult::Assigned {
                user: "fallback-reviewer",
                source_id: "fallback",
                assignment_id: "FALLBACK_USER",
            },
            boundary: executor.boundary().unwrap(),
        };
        let resolved =
            resolve_graph(&directory, original.clone(), "applicant", "doc", at, &mut executor).await.unwrap();
        let plan = start_graph(&resolved).unwrap();
        assert!(plan.created_assignees[0].has_participant("fallback-reviewer"));
        assert_eq!(plan.created_assignees[0].resolution.as_ref().unwrap().assignment_id, "FALLBACK_USER");
        revalidate_assignments(
            &directory,
            &plan.instance,
            &original,
            &plan.created_assignees,
            at,
            &mut executor,
        )
        .await
        .unwrap();
        directory.current =
            ProcurementResult::Assigned { user: "buyer", source_id: "po1", assignment_id: "po1" };
        assert!(
            revalidate_assignments(
                &directory,
                &plan.instance,
                &original,
                &plan.created_assignees,
                at,
                &mut executor,
            )
            .await
            .is_err()
        );
    }

    #[tokio::test]
    async fn all_runtime_nodes_skipped_rejects_resolution() {
        let mut executor = persistence_core::ReadExecutor::default();
        let policy = MissingAssigneePolicy::AutoSkip;
        let mut original = return_graph(policy);
        original.nodes.truncate(1);
        let directory = ProcurementDirectory {
            policy,
            current: ProcurementResult::Skipped,
            boundary: executor.boundary().unwrap(),
        };
        let error = resolve_graph(
            &directory,
            original,
            "applicant",
            "doc",
            Instant::from_unix_secs(10),
            &mut executor,
        )
        .await
        .unwrap_err();
        assert!(matches!(error, Error::ValidationError(message) if message.contains("没有有效节点")));
    }
}
