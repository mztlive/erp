//! 启动第 1 轮运行实例并进入入口节点。

use std::collections::{HashMap, HashSet};

use super::enter_node::{EnterNodeInput, plan_enter_node};
use super::event::{BpmEvent, BpmEventKind};
use super::transition_plan::TransitionPlan;
use super::{DefinitionGraph, Eligibility, EngineError, EngineResult};
use crate::graph::assignment::resolution_matches_instance;
use crate::graph::validator::ensure_required_approval_node;
use crate::ids::{
    ApprovalInstanceAssigneeId, ApprovalNodeExecutionId, ApprovalProcessDefinitionId,
    ApprovalProcessInstanceId,
};
use crate::model::types::{ApprovalExecutionAssignmentSource, validate_skip_reason};
use crate::model::{
    ApprovalInstanceAssignee, ApprovalNodeDefinition, ApprovalProcessInstance, NewProcessInstance,
    ParticipantId, ProcessKind, SubjectRef, Timestamp,
};

/// 启动命令：调用方提供全部 ID、时间；人工节点资格随绑定一并传入。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartCommand {
    /// 实例主键。
    pub instance_id: ApprovalProcessInstanceId,
    /// 流程种类。
    pub process_kind: ProcessKind,
    /// 业务对象引用。
    pub subject: SubjectRef,
    /// 冻结提交版本。
    pub subject_version: u32,
    /// 启动人。
    pub started_by: ParticipantId,
    /// 首个有效节点的执行主键。
    pub entry_execution_id: ApprovalNodeExecutionId,
    /// 调用方时间。
    pub now: Timestamp,
}

/// 启动时为定义节点冻结的审批人或跳过事实。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartAssigneeBinding {
    /// 绑定主键。
    pub id: ApprovalInstanceAssigneeId,
    /// 节点键。
    pub node_key: String,
    /// 冻结指派或跳过结果。
    pub target: StartBindingTarget,
}

/// 每个定义节点的启动绑定目标。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartBindingTarget {
    /// 节点已指派审批人。
    Assigned {
        /// 首位审批人。
        participant: ParticipantId,
        /// 启动时节点内全部审批人的资格。
        eligibility: Eligibility,
    },
    /// 节点按定义策略跳过。
    Skipped {
        /// 冻结的跳过原因。
        reason: String,
    },
}

impl StartBindingTarget {
    fn validate_node(&self, node: &ApprovalNodeDefinition) -> EngineResult<()> {
        node.validate_assignment()?;
        match self {
            Self::Assigned { participant, eligibility } if !node.resolved_skipped => {
                if participant != node.assignee()? {
                    return Err(EngineError::InvalidCommand("实例审批人绑定必须匹配定义审批人"));
                }
                eligibility.validate_node(node)?;
            },
            Self::Skipped { reason } if node.resolved_skipped => {
                if validate_skip_reason(Some(reason))? != validate_skip_reason(node.skip_reason.as_deref())? {
                    return Err(EngineError::InvalidCommand("实例跳过原因必须匹配运行节点"));
                }
            },
            _ => return Err(EngineError::InvalidCommand("实例绑定状态必须匹配运行节点")),
        }
        Ok(())
    }
}

const ALL_NODES_SKIPPED: EngineError = EngineError::InvalidCommand("所有审批节点均被跳过，不能启动审批实例");

/// 冻结全链的指派或跳过事实，创建第 1 轮实例并进入首个有效节点。
/// 跳过节点仅产生事件，不产生执行或任务意图；ID 和时间都由调用方提供。
///
/// # 错误
/// 绑定未与节点一一对应、审批人归属或资格不符（包括非入口人员失效）、入口缺失或模型校验失败时，不产生可提交的启动计划。
pub fn start(
    command: StartCommand,
    graph: &DefinitionGraph,
    bindings: &[StartAssigneeBinding],
) -> EngineResult<TransitionPlan> {
    let by_node = indexed_bindings(graph, bindings)?;
    graph.validate_node_identities()?;

    let instance = ApprovalProcessInstance::start_running(NewProcessInstance {
        id: command.instance_id.clone(),
        process_definition_id: ApprovalProcessDefinitionId::new(graph.definition.base.id.clone()),
        definition_version: graph.definition.definition_version,
        process_kind: command.process_kind,
        subject: command.subject,
        subject_version: command.subject_version,
        started_by: command.started_by.clone(),
        at: command.now,
    })?;
    let assignees = freeze_assignees(&instance, graph, &by_node, command.now)?;
    if graph.nodes.iter().all(|node| node.resolved_skipped) && !graph.nodes.is_empty() {
        return Err(ALL_NODES_SKIPPED);
    }
    graph.validate_skip_route()?;

    let mut events = vec![
        BpmEvent::new(BpmEventKind::InstanceStarted, command.instance_id, 1).with_actor(command.started_by),
    ];
    let entry = graph.entry_node()?;
    let effective_entry = graph
        .first_effective_node(Some(&entry.node_key), |key, reason| {
            events.push(BpmEvent::node_skipped(&instance, key, reason));
        })?
        .ok_or(ALL_NODES_SKIPPED)?;
    ensure_required_approval_node(&graph.nodes)?;
    let Some(StartBindingTarget::Assigned { participant, eligibility }) =
        by_node.get(effective_entry.node_key.as_str()).map(|binding| &binding.target)
    else {
        return Err(EngineError::InvalidCommand("入口节点缺少审批人绑定"));
    };
    let mut plan = plan_enter_node(EnterNodeInput {
        instance,
        graph,
        node_key: &effective_entry.node_key,
        round_no: 1,
        participant: participant.clone(),
        eligibility: eligibility.clone(),
        execution_id: command.entry_execution_id,
        execution_no: 1,
        assignment_source: ApprovalExecutionAssignmentSource::Definition,
        replaces_execution_id: None,
        now: command.now,
    })?;

    plan.created_assignees = assignees;
    events.append(&mut plan.events);
    plan.events = events;
    Ok(plan)
}

// 启动时先按节点键建立借用索引，拒绝数量不符及重复主键或键；后续逐节点冻结时据此发现缺失绑定。
fn indexed_bindings<'a>(
    graph: &DefinitionGraph,
    bindings: &'a [StartAssigneeBinding],
) -> EngineResult<HashMap<&'a str, &'a StartAssigneeBinding>> {
    if bindings.len() != graph.nodes.len() {
        return Err(EngineError::InvalidCommand("实例审批人绑定必须与定义节点一一对应"));
    }

    let mut by_node = HashMap::with_capacity(bindings.len());
    let mut seen_ids = HashSet::with_capacity(bindings.len());
    for binding in bindings {
        if !seen_ids.insert(&binding.id) {
            return Err(EngineError::InvalidCommand("实例审批人绑定主键不得重复"));
        }
        if by_node.insert(binding.node_key.as_str(), binding).is_some() {
            return Err(EngineError::InvalidCommand("节点审批人绑定缺失或重复"));
        }
    }
    Ok(by_node)
}

// 启动进入入口前把每个节点的人员与来源冻结到实例，并检查全部参与人的资格及动态来源是否属于本次申请人或关联对象；不创建起步即受阻的实例。
fn freeze_assignees(
    instance: &ApprovalProcessInstance,
    graph: &DefinitionGraph,
    by_node: &HashMap<&str, &StartAssigneeBinding>,
    now: Timestamp,
) -> EngineResult<Vec<ApprovalInstanceAssignee>> {
    let instance_id = instance.typed_id();
    let mut assignees = Vec::with_capacity(graph.nodes.len());
    for node in &graph.nodes {
        let binding = by_node
            .get(node.node_key.as_str())
            .copied()
            .ok_or(EngineError::InvalidCommand("节点审批人绑定缺失或重复"))?;
        binding.target.validate_node(node)?;
        let frozen = match &binding.target {
            StartBindingTarget::Assigned { participant, eligibility } => {
                if eligibility.members().iter().any(|item| item.blocked_code().is_some()) {
                    return Err(EngineError::InvalidCommand("启动时全部审批人必须有效，不得创建受阻实例"));
                }
                if node.resolution.as_ref().is_some_and(|r| !resolution_matches_instance(r, instance)) {
                    return Err(EngineError::InvalidCommand("动态审批来源必须属于本次申请人或关联对象"));
                }
                let mut frozen = ApprovalInstanceAssignee::from_definition(
                    binding.id.clone(),
                    instance_id.clone(),
                    node.node_key.clone(),
                    participant.clone(),
                    now,
                )?;
                frozen.additional_assignees.clone_from(&node.additional_assignees);
                frozen.resolution.clone_from(&node.resolution);
                frozen
            },
            StartBindingTarget::Skipped { reason } => ApprovalInstanceAssignee::auto_skipped(
                binding.id.clone(),
                instance_id.clone(),
                node.node_key.clone(),
                reason.as_str(),
                now,
            )?,
        };
        assignees.push(frozen);
    }
    Ok(assignees)
}

#[cfg(test)]
mod tests {
    use super::super::test_fixtures::{at, eligible, node, participant};
    use super::{StartAssigneeBinding, StartBindingTarget, StartCommand, start};
    use crate::engine::{CommitRequired, DecideCommand, EngineError, TaskIntent, TransitionPlan, decide};
    use crate::graph::{DefinitionGraph, build_linear_transitions};
    use crate::ids::{
        ApprovalInstanceAssigneeId, ApprovalNodeExecutionId, ApprovalProcessDefinitionId,
        ApprovalProcessInstanceId, ApprovalTransitionDefinitionId,
    };
    use crate::model::node_definition::AUTO_SKIP;
    use crate::model::{
        ApprovalAssigneeBindingSource, ApprovalDecision, ApprovalProcessDefinition,
        ApprovalProcessInstanceStatus, ApprovalTerminalResult, AssigneeResolution, ModelError, ProcessKind,
        SubjectRef,
    };

    const SKIP_REASON: &str = "未取得适用的动态来源";

    fn graph(skip_nodes: &[bool]) -> DefinitionGraph {
        let definition_id = ApprovalProcessDefinitionId::new("def");
        let definition = ApprovalProcessDefinition::new_draft(
            definition_id.clone(),
            ProcessKind::StockAdjustment,
            1,
            "审批流程",
            "n1",
            participant("admin"),
            at(1),
        )
        .unwrap();
        let nodes = skip_nodes
            .iter()
            .enumerate()
            .map(|(index, &skip)| {
                let order = u32::try_from(index + 1).unwrap();
                let mut node = node(
                    &format!("nd{order}"),
                    &format!("n{order}"),
                    "节点",
                    order,
                    &format!("u{order}"),
                    "审批人",
                    at(1),
                );
                if skip {
                    node.assignee_rule = Some("SOURCE".into());
                    node.assignee_participant_id = None;
                    node.missing_assignee_policy = Some(AUTO_SKIP.into());
                }
                node
            })
            .collect::<Vec<_>>();
        let ids = (1..=2 * nodes.len()).map(|index| ApprovalTransitionDefinitionId::new(format!("t{index}")));
        let transitions = build_linear_transitions(&definition_id, &nodes, ids.collect(), at(1)).unwrap();
        DefinitionGraph { definition, nodes, transitions }
    }

    fn resolved_graph(mut graph: DefinitionGraph) -> DefinitionGraph {
        for node in &mut graph.nodes {
            if node.missing_assignee_policy.as_deref() == Some(AUTO_SKIP) {
                node.resolved_skipped = true;
                node.skip_reason = Some(SKIP_REASON.into());
            }
        }
        graph
    }

    fn bindings(graph: &DefinitionGraph) -> Vec<StartAssigneeBinding> {
        graph
            .nodes
            .iter()
            .map(|node| {
                let target = if node.resolved_skipped {
                    StartBindingTarget::Skipped { reason: node.skip_reason.clone().unwrap() }
                } else {
                    let participant = node.assignee().unwrap().clone();
                    let eligibility = eligible(participant.as_str(), &node.assignee_label_snapshot);
                    StartBindingTarget::Assigned { participant, eligibility }
                };
                StartAssigneeBinding {
                    id: ApprovalInstanceAssigneeId::new(format!("a-{}", node.node_key)),
                    node_key: node.node_key.clone(),
                    target,
                }
            })
            .collect()
    }

    fn start_command() -> StartCommand {
        StartCommand {
            instance_id: ApprovalProcessInstanceId::new("inst"),
            process_kind: ProcessKind::StockAdjustment,
            subject: SubjectRef::new("stock_adjustment", "adj-1").unwrap(),
            subject_version: 1,
            started_by: participant("starter"),
            entry_execution_id: ApprovalNodeExecutionId::new("e1"),
            now: at(10),
        }
    }

    fn decision_command(
        decision: ApprovalDecision,
        actor: &str,
        next: &str,
        execution_no: u32,
    ) -> DecideCommand {
        DecideCommand {
            decision,
            reason: Some("已核对".into()),
            actor: participant(actor),
            current_eligibility: eligible(actor, "审批人"),
            next_eligibility: eligible(next, "审批人"),
            next_execution_id: ApprovalNodeExecutionId::new(format!("e{execution_no}")),
            next_execution_no: execution_no,
            now: at(i64::from(execution_no) * 10),
        }
    }

    fn event_trace(plan: &TransitionPlan) -> Vec<(&str, Option<&str>, Option<&str>)> {
        plan.events
            .iter()
            .map(|event| (event.kind.as_str(), event.node_key.as_deref(), event.reason.as_deref()))
            .collect()
    }

    #[test]
    fn skip_at_start_enters_first_effective_node() {
        let definition = graph(&[true, false]);
        definition.validate_linear().unwrap();
        let resolved = resolved_graph(definition.clone());
        let started = start(start_command(), &resolved, &bindings(&resolved)).unwrap();
        assert_eq!(started.created_assignees.len(), 2);
        let skipped = &started.created_assignees[0];
        assert_eq!(skipped.assignment_source, ApprovalAssigneeBindingSource::AutoSkipped);
        assert_eq!(skipped.skip_reason.as_deref(), Some(SKIP_REASON));
        assert_eq!(skipped.current_assignee_participant_id, None);
        assert_eq!(started.created_executions.len(), 1);
        assert_eq!(started.created_executions[0].node_key, "n2");
        assert_eq!(started.created_executions[0].execution_no, 1);
        assert_eq!(started.instance.current_node_execution_id, Some(ApprovalNodeExecutionId::new("e1")));
        assert!(
            matches!(started.task_intents.as_slice(), [TaskIntent::HumanTaskRequested { node_key, .. }] if node_key == "n2")
        );
        assert_eq!(
            event_trace(&started),
            [
                ("INSTANCE_STARTED", None, None),
                ("NODE_SKIPPED", Some("n1"), Some(SKIP_REASON)),
                ("NODE_ENTERED", Some("n2"), None),
            ]
        );
        assert!(started.events[1].execution_id.is_none());
        assert_eq!(
            definition.with_frozen_assignees(&started.instance, &started.created_assignees).unwrap(),
            resolved
        );
    }

    #[test]
    fn approve_skips_intermediate_nodes_and_finishes_after_trailing_skip() {
        let definition = graph(&[false, true, true, false, true]);
        let resolved = resolved_graph(definition.clone());
        let started = start(start_command(), &resolved, &bindings(&resolved)).unwrap();
        let frozen = definition.with_frozen_assignees(&started.instance, &started.created_assignees).unwrap();
        assert_eq!(frozen.next_effective_node_key("n1").unwrap().as_deref(), Some("n4"));
        assert_eq!(frozen.next_effective_node_key("n4").unwrap(), None);
        assert!(
            decide(
                started.instance.clone(),
                started.created_executions[0].clone(),
                &frozen,
                decision_command(ApprovalDecision::Approve, "u1", "u2", 2)
            )
            .is_err()
        );

        let advanced = decide(
            started.instance,
            started.created_executions[0].clone(),
            &frozen,
            decision_command(ApprovalDecision::Approve, "u1", "u4", 2),
        )
        .unwrap();
        assert_eq!(advanced.commit, CommitRequired::Proceed);
        assert_eq!(advanced.created_executions.len(), 1);
        assert_eq!(advanced.created_executions[0].node_key, "n4");
        assert_eq!(advanced.created_executions[0].execution_no, 2);
        assert!(
            matches!(advanced.task_intents.as_slice(), [TaskIntent::CompleteTask { .. }, TaskIntent::HumanTaskRequested { node_key, .. }] if node_key == "n4")
        );
        assert_eq!(
            event_trace(&advanced),
            [
                ("NODE_APPROVED", Some("n1"), None),
                ("NODE_SKIPPED", Some("n2"), Some(SKIP_REASON)),
                ("NODE_SKIPPED", Some("n3"), Some(SKIP_REASON)),
                ("NODE_ENTERED", Some("n4"), None),
            ]
        );

        let terminal = decide(
            advanced.instance,
            advanced.created_executions[0].clone(),
            &frozen,
            decision_command(ApprovalDecision::Approve, "u4", "unused", 3),
        )
        .unwrap();
        assert_eq!(terminal.commit, CommitRequired::TerminalApproved);
        assert_eq!(terminal.instance.status, ApprovalProcessInstanceStatus::Approved);
        assert!(terminal.instance.current_node_execution_id.is_none());
        assert!(terminal.created_executions.is_empty());
        assert!(matches!(terminal.task_intents.as_slice(), [TaskIntent::CompleteTask { .. }]));
        assert_eq!(
            event_trace(&terminal),
            [
                ("NODE_APPROVED", Some("n4"), None),
                ("NODE_SKIPPED", Some("n5"), Some(SKIP_REASON)),
                ("INSTANCE_APPROVED", None, None),
            ]
        );
    }

    #[test]
    fn invalid_skip_edges_cannot_bypass_a_required_approval() {
        let mut entry = resolved_graph(graph(&[true, false, false]));
        entry.transitions[0].to_node_key = Some("n3".into());
        assert_eq!(start(start_command(), &entry, &bindings(&entry)), Err(EngineError::GraphCorrupted));

        let mut middle = resolved_graph(graph(&[false, true, false]));
        let started = start(start_command(), &middle, &bindings(&middle)).unwrap();
        let skipped = middle
            .transitions
            .iter_mut()
            .find(|edge| edge.from_node_key == "n2" && edge.to_node_key.as_deref() == Some("n3"))
            .unwrap();
        skipped.to_node_key = None;
        skipped.terminal_result = Some(ApprovalTerminalResult::Approved);
        assert_eq!(middle.next_effective_node_key("n1"), Err(EngineError::GraphCorrupted));
        assert_eq!(
            decide(
                started.instance,
                started.created_executions[0].clone(),
                &middle,
                decision_command(ApprovalDecision::Approve, "u1", "unused", 2),
            ),
            Err(EngineError::GraphCorrupted),
        );
    }

    #[test]
    fn reject_does_not_traverse_the_skip_chain() {
        let resolved = resolved_graph(graph(&[false, true]));
        let started = start(start_command(), &resolved, &bindings(&resolved)).unwrap();
        let rejected = decide(
            started.instance,
            started.created_executions[0].clone(),
            &resolved,
            decision_command(ApprovalDecision::Reject, "u1", "unused", 2),
        )
        .unwrap();
        assert_eq!(rejected.commit, CommitRequired::Proceed);
        assert_eq!(rejected.instance.status, ApprovalProcessInstanceStatus::Rejected);
        assert!(rejected.created_executions.is_empty());
        assert!(matches!(rejected.task_intents.as_slice(), [TaskIntent::CompleteTask { .. }]));
        assert_eq!(event_trace(&rejected), [("NODE_REJECTED", Some("n1"), None)]);
    }

    #[test]
    fn all_auto_skip_nodes_are_rejected_at_validation_and_start() {
        let mut definition = graph(&[true, true]);
        assert_eq!(
            definition.validate_linear(),
            Err(ModelError::InvalidField("至少一个审批节点不能配置自动跳过"))
        );
        definition.definition.publish(participant("admin"), at(2)).unwrap();
        assert!(definition.validate_published_linear().is_err());
        let resolved = resolved_graph(definition);
        assert_eq!(
            start(start_command(), &resolved, &bindings(&resolved)),
            Err(EngineError::InvalidCommand("所有审批节点均被跳过，不能启动审批实例"))
        );
    }

    #[test]
    fn skip_bindings_require_matching_node_state_reason_and_instance() {
        let definition = graph(&[true, false]);
        let resolved = resolved_graph(definition.clone());
        let mut inputs = bindings(&resolved);
        inputs[0].target = StartBindingTarget::Skipped { reason: "另一原因".into() };
        assert!(start(start_command(), &resolved, &inputs).is_err());
        let mut inputs = bindings(&resolved);
        inputs[1].target = inputs[0].target.clone();
        assert!(start(start_command(), &resolved, &inputs).is_err());
        let mut started = start(start_command(), &resolved, &bindings(&resolved)).unwrap();
        started.created_assignees[0].process_instance_id = ApprovalProcessInstanceId::new("different-inst");
        assert!(definition.with_frozen_assignees(&started.instance, &started.created_assignees).is_err());
    }

    #[test]
    fn dynamic_resolution_subject_can_match_applicant_or_document() {
        let mut definition = graph(&[false]);
        definition.nodes[0].assignee_rule = Some("SOURCE".into());
        definition.nodes[0].assignee_participant_id = None;
        for subject in ["starter", "adj-1", "unrelated"] {
            let mut resolved = definition.clone();
            let node = &mut resolved.nodes[0];
            node.assignee_participant_id = Some(participant("u1"));
            node.resolution = Some(AssigneeResolution {
                rule: "SOURCE".into(),
                subject_id: subject.into(),
                source_id: "source".into(),
                source_name: "来源".into(),
                assignment_id: "assignment".into(),
                participant_name: node.assignee_label_snapshot.clone(),
                resolved_at: at(8),
            });
            let started = start(start_command(), &resolved, &bindings(&resolved));
            if subject == "unrelated" {
                assert!(started.is_err());
            } else {
                let mut started = started.unwrap();
                assert_eq!(
                    definition
                        .clone()
                        .with_frozen_assignees(&started.instance, &started.created_assignees)
                        .unwrap(),
                    resolved
                );
                started.created_assignees[0].resolution.as_mut().unwrap().subject_id = "unrelated".into();
                assert!(
                    definition
                        .clone()
                        .with_frozen_assignees(&started.instance, &started.created_assignees)
                        .is_err()
                );
            }
        }
    }

    #[test]
    fn legacy_running_instance_without_skip_or_fallback_fields_completes_cleanly() {
        use crate::model::{ApprovalInstanceAssignee, ApprovalNodeDefinition};

        let mut base = graph(&[false, false]);
        let started = start(start_command(), &base, &bindings(&base)).unwrap();

        let legacy_nodes: Vec<ApprovalNodeDefinition> = base
            .nodes
            .iter()
            .map(|item| {
                let mut value = serde_json::to_value(item).unwrap();
                let obj = value.as_object_mut().unwrap();
                for field in [
                    "missing_assignee_policy",
                    "fallback_assignee_participant_id",
                    "fallback_assignee_label_snapshot",
                    "resolved_skipped",
                    "skip_reason",
                ] {
                    obj.remove(field);
                }
                serde_json::from_value(value).unwrap()
            })
            .collect();
        base.nodes = legacy_nodes;

        let legacy_assignees: Vec<ApprovalInstanceAssignee> = started
            .created_assignees
            .iter()
            .map(|item| {
                let mut value = serde_json::to_value(item).unwrap();
                let obj = value.as_object_mut().unwrap();
                assert!(obj.get("definition_assignee_participant_id").is_some_and(|v| v.is_string()));
                assert!(obj.get("current_assignee_participant_id").is_some_and(|v| v.is_string()));
                obj.remove("skip_reason");
                serde_json::from_value(value).unwrap()
            })
            .collect();

        let frozen = base.with_frozen_assignees(&started.instance, &legacy_assignees).unwrap();
        let step1 = decide(
            started.instance,
            started.created_executions[0].clone(),
            &frozen,
            decision_command(ApprovalDecision::Approve, "u1", "u2", 2),
        )
        .unwrap();
        assert_eq!(step1.commit, CommitRequired::Proceed);
        assert_eq!(step1.created_executions[0].node_key, "n2");

        let step2 = decide(
            step1.instance,
            step1.created_executions[0].clone(),
            &frozen,
            decision_command(ApprovalDecision::Approve, "u2", "unused", 3),
        )
        .unwrap();
        assert_eq!(step2.commit, CommitRequired::TerminalApproved);
        assert_eq!(step2.instance.status, ApprovalProcessInstanceStatus::Approved);
    }
}
