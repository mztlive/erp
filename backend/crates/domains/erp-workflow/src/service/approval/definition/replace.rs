use std::collections::HashMap;

use application_core::AuditActor;
use bpm::graph::{DefinitionGraph, NodeReplacementDraft, assignee_ids};
use bpm::ids::{ApprovalNodeDefinitionId, ApprovalTransitionDefinitionId};
use bpm::model::{ApprovalNodeDefinition, ApprovalParticipant, ApprovalProcessDefinition};
use bpm::{ParticipantId, Timestamp};
use erp_core::AccountKind;
use erp_identity::{AccountSummary, AuthorizationService};
use erp_permissions::approval_process;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};

use super::super::assignee_source::AssigneeSource;
use super::super::definition_dto::{
    DefinitionDetailView, DefinitionNodeRequest, ReplaceDefinitionNodesRequest,
};
use super::super::process_kind::document_type_of;
use super::ApprovalDefinitionService;
use super::command::{
    DefinitionCommandResultRef, DefinitionResultExpectation, PreparedDefinitionIdentity, applied_definition,
    ensure_lock, map_bpm_error, map_model_error, node_summary, now, parse_idempotency_key,
    replace_nodes_identity, replay_prepared_definition_receipt, write_definition_audit, write_receipt,
};
use super::mapping::detail_with_copies;
use crate::entity::approval_copy::ApprovalCopyRule;
use crate::entity::approval_qualification::ApprovalQualification;
use crate::entity::document_registry::DocumentType;
use crate::error::{Error, ErrorCode, Result};
use crate::repository::BpmExt;
use crate::repository::approval_copy::ApprovalCopyExt;
#[cfg(test)]
use crate::repository::bpm::CasWriteOutcome;
use crate::service::approval::copies::{save_config, validate_recipients};
use crate::service::approval::scope::approver_qualification;

impl ApprovalDefinitionService {
    /// 整组替换草稿节点。
    /// 返回替换后的草稿详情；同载荷回放返回已有结果。
    ///
    /// 锁版本冲突、节点不合法或账号校验失败时返回错误。
    pub async fn replace_definition_nodes(
        &self,
        mut request: ReplaceDefinitionNodesRequest,
        actor: &AuditActor,
    ) -> Result<DefinitionDetailView> {
        let key = parse_idempotency_key(&request.idempotency_key)?;
        request.nodes = prepare_definition_nodes(request.nodes)?;
        request.copy_rules = request
            .copy_rules
            .map(|rules| ApprovalCopyRule::prepare(rules, request.nodes.len()))
            .transpose()?;
        request.idempotency_key = key.as_str().to_string();
        let identity = replace_nodes_identity(
            key,
            &request.definition_id,
            request.expected_definition_lock_version,
            &request.nodes,
            request.copy_rules.as_deref(),
            actor.id(),
        )?;
        // 草稿状态和锁只在事务内完成授权、收据回放后检查。
        self.commit_replace_nodes(request, actor, identity).await
    }

    // 在唯一事务中替换草稿图。
    // 陈旧锁、节点非法或账号校验失败时返回错误。
    async fn commit_replace_nodes(
        &self,
        request: ReplaceDefinitionNodesRequest,
        actor: &AuditActor,
        identity: PreparedDefinitionIdentity,
    ) -> Result<DefinitionDetailView> {
        let service = self.clone();
        let transaction_actor = actor.clone();
        let transaction_identity = identity.clone();
        let expectation = DefinitionResultExpectation::DefinitionId(request.definition_id.clone());
        let outcome = self
            .db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    replace_nodes_tx(
                        &service,
                        ReplaceNodesTxInput {
                            request,
                            actor: &transaction_actor,
                            identity: &transaction_identity,
                        },
                        executor,
                    )
                    .await
                })
            })
            .await;

        self.recover_definition_command(
            outcome,
            &approval_process::REPLACE_DEFINITION_NODES,
            actor,
            identity,
            expectation,
        )
        .await
    }
}

/// 替换草稿节点事务的请求、命令身份与操作人。
///
/// # 用途
/// 打包 [`replace_nodes_tx`] 的非基础设施参数。
///
/// # 参数
/// 无
///
/// # 返回
/// 无
///
/// # 错误
/// 无
///
/// # 关键业务约束
/// 收据回放优先于任何图替换写库。
struct ReplaceNodesTxInput<'a> {
    /// 节点替换请求。
    request: ReplaceDefinitionNodesRequest,
    /// 审计操作人。
    actor: &'a AuditActor,
    /// 已规范化的当前命令身份及精确旧格式候选。
    identity: &'a PreparedDefinitionIdentity,
}

// 事务内替换草稿节点。
// 已有收据必须原样回放，不得重复 persist。
//
// 回放收据或校验并持久化新草稿图。
//
// 返回替换后的定义详情。
//
// 陈旧锁、节点非法、账号校验失败或写入失败时返回错误。
//
// `service`：同一应用注入的定义服务与基础设施。
async fn replace_nodes_tx(
    service: &ApprovalDefinitionService,
    input: ReplaceNodesTxInput<'_>,
    executor: &mut dyn Executor,
) -> Result<DefinitionDetailView> {
    let ReplaceNodesTxInput { request, actor, identity } = input;
    let graph = service
        .require_graph(&request.definition_id, actor, &approval_process::REPLACE_DEFINITION_NODES, executor)
        .await?;

    if let Some(view) = replay_prepared_definition_receipt(
        &service.db,
        identity,
        &DefinitionResultExpectation::DefinitionId(request.definition_id.clone()),
        executor,
    )
    .await?
    {
        return Ok(view);
    }

    ensure_draft_lock(&graph.definition, request.expected_definition_lock_version)?;
    apply_replacement(service, graph, request, actor, identity, executor).await
}

// 更换草稿节点时仅使用原写事务内已授权的定义图，保留适用的抄送规则后写回草稿。
async fn apply_replacement(
    service: &ApprovalDefinitionService,
    graph: DefinitionGraph,
    request: ReplaceDefinitionNodesRequest,
    actor: &AuditActor,
    identity: &PreparedDefinitionIdentity,
    executor: &mut dyn Executor,
) -> Result<DefinitionDetailView> {
    let db = &service.db;
    let identity_service = &service.identity;
    let prepared = prepare_replacement(&service.authorization, &graph, &request.nodes, executor).await?;

    let repository = db.approval_copies();
    let rules = match request.copy_rules {
        Some(rules) => rules,
        None => preserve_copy_rules(
            repository.config(&request.definition_id, executor).await?.map_or_else(Vec::new, |c| c.rules),
            &graph.nodes,
            &prepared.nodes,
        )?,
    };
    validate_recipients(identity_service, &rules, executor).await?;

    let result_ref = DefinitionCommandResultRef::from_graph(&prepared).encode();
    write_receipt(db, &identity.current, &result_ref, executor).await?;
    save_config(identity_service, db, &prepared, rules, executor).await?;
    apply_draft_graph(
        db,
        service.audit.as_ref(),
        prepared,
        request.expected_definition_lock_version,
        actor,
        "approval_definition.replace_nodes",
        Some(node_summary(&graph.nodes)),
        executor,
    )
    .await
}

// 整组编辑省略抄送配置时，按旧节点身份保留抄送规则，不能按序号把收件人挪到其他节点。
fn preserve_copy_rules(
    mut rules: Vec<ApprovalCopyRule>,
    previous: &[ApprovalNodeDefinition],
    next: &[ApprovalNodeDefinition],
) -> Result<Vec<ApprovalCopyRule>> {
    for rule in &mut rules {
        let Some(order) = rule.node_order else { continue };
        let old_node = previous.iter().find(|node| node.display_order == order);
        let new_node = old_node.and_then(|old| next.iter().find(|node| node.base.id == old.base.id));
        rule.node_order =
            Some(new_node.ok_or_else(crate::error::messages::approval::delete_node_invalid)?.display_order);
    }
    ApprovalCopyRule::prepare(rules, next.len())
}

// 在原事务内核验审批人和兜底人，再以冻结快照重建草稿图。
async fn prepare_replacement(
    authorization: &AuthorizationService,
    graph: &DefinitionGraph,
    requests: &[DefinitionNodeRequest],
    session: &mut dyn Executor,
) -> Result<DefinitionGraph> {
    let planned = plan_replacement(graph, requests, now()?)?;
    let snapshots = validate_assignees(authorization, &planned, session).await?;
    let nodes = apply_snapshots(planned, &snapshots)?;
    rebuild_draft_graph(&graph.definition, nodes)
}

// 替换草稿图时按原锁版本 CAS 写回，再在同一事务留下变更审计。
#[allow(clippy::too_many_arguments)]
async fn apply_draft_graph(
    db: &Database,
    audit: &dyn crate::ports::WorkflowAuditPort,
    graph: DefinitionGraph,
    expected: u64,
    actor: &AuditActor,
    action: &str,
    before_summary: Option<String>,
    session: &mut dyn Executor,
) -> Result<DefinitionDetailView> {
    let applied = replace_graph(db, graph, expected, session).await?;
    write_definition_audit(
        audit,
        actor,
        action,
        &applied,
        Some(expected),
        before_summary.as_deref(),
        session,
    )
    .await?;
    detail_with_copies(db, &applied, session).await
}

// 调用仓储整组替换草稿图。
// 返回 CAS 成功后的定义图；节点与连线沿用入参。
//
// 仓储写入失败，或 CAS 结果不是成功应用时返回错误。
//
// `expected`：期望的定义锁版本。
pub(super) async fn replace_graph(
    db: &Database,
    graph: DefinitionGraph,
    expected: u64,
    session: &mut dyn Executor,
) -> Result<DefinitionGraph> {
    let outcome = db
        .bpm_workflow()
        .replace_draft_graph(&graph.definition, &graph.nodes, &graph.transitions, expected, session)
        .await?;
    Ok(DefinitionGraph {
        definition: applied_definition(outcome)?,
        nodes: graph.nodes,
        transitions: graph.transitions,
    })
}

// BPM 规划节点身份后，按已校验的展示顺序附上 ERP 动态来源配置。
fn plan_replacement(
    graph: &DefinitionGraph,
    requests: &[DefinitionNodeRequest],
    at: Timestamp,
) -> Result<Vec<ApprovalNodeDefinition>> {
    let drafts = node_replacement_drafts(document_type_of(graph.definition.process_kind), requests)?;
    let mut nodes = graph.plan_replacement_nodes(&drafts, at).map_err(map_model_error)?;
    let mut requests = requests.iter().collect::<Vec<_>>();
    requests.sort_by_key(|request| request.display_order);
    for (node, request) in nodes.iter_mut().zip(requests) {
        node.missing_assignee_policy = request.missing_assignee_policy.map(|policy| policy.as_str().into());
        node.fallback_assignee_participant_id = request
            .fallback_assignee_user_id
            .as_deref()
            .map(|id| ParticipantId::new(id).map_err(map_bpm_error))
            .transpose()?;
    }
    Ok(nodes)
}

// 将 Service 节点请求转换为 BPM 整组替换输入。
// Service 只提供 ID，不判断节点顺序、已有身份归属或用途清理规则。
//
// 返回携带调用方生成新身份与 BPM 参与人引用的替换输入。
//
// 审批人引用无效时返回校验错误。
//
// `requests`：客户端提交的完整节点列表。
fn node_replacement_drafts(
    document_type: DocumentType,
    requests: &[DefinitionNodeRequest],
) -> Result<Vec<NodeReplacementDraft>> {
    requests
        .iter()
        .map(|request| {
            require_supported_assignee_source(document_type, request.assignee_source)?;
            let existing_node_id = request.node_id.as_deref().map(ApprovalNodeDefinitionId::new);
            let mut draft = NodeReplacementDraft::new(
                existing_node_id,
                ApprovalNodeDefinitionId::new(next_id()),
                next_id(),
                request.node_name.clone(),
                request.display_order,
                if request.assignee_source.rule().is_some() {
                    None
                } else {
                    Some(ParticipantId::new(request.assignee_user_id.clone()).map_err(map_bpm_error)?)
                },
            )
            .map_err(map_model_error)?;
            draft.assignee_rule = request.assignee_source.rule().map(str::to_owned);
            draft.additional_assignees = request
                .additional_assignee_user_ids
                .iter()
                .map(|id| {
                    Ok(ApprovalParticipant {
                        participant_id: ParticipantId::new(id.clone()).map_err(map_bpm_error)?,
                        name: "pending".to_string(),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(draft)
        })
        .collect()
}

pub(super) fn require_supported_assignee_source(
    document_type: DocumentType,
    source: AssigneeSource,
) -> Result<()> {
    if !source.is_supported_for(document_type) {
        return Err(crate::error::messages::approval::procurement_owner_invalid());
    }
    Ok(())
}

fn definition_assignee_ids(nodes: &[ApprovalNodeDefinition]) -> Vec<String> {
    let mut ids = assignee_ids(nodes);
    ids.extend(
        nodes.iter().filter_map(|node| {
            node.fallback_assignee_participant_id.as_ref().map(|id| id.as_str().to_owned())
        }),
    );
    ids.sort_unstable();
    ids.dedup();
    ids
}

// 兜底账号与指定人员在原事务内复用同一账号及同角色审批资格校验。
pub(super) async fn validate_assignees(
    authorization: &AuthorizationService,
    nodes: &[ApprovalNodeDefinition],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, AccountSummary>> {
    let mut accounts = HashMap::new();
    for user_id in definition_assignee_ids(nodes) {
        let actor = AuditActor::new(user_id.clone(), user_id.clone(), AccountKind::Admin);
        let account = match approver_qualification(authorization, &actor, executor).await? {
            ApprovalQualification::Inactive => {
                return Err(crate::error::messages::approval::revalidate_binding_graph_approver_not_found());
            },
            ApprovalQualification::MissingPermissions => {
                return Err(crate::error::messages::approval::approver_approval_blocked());
            },
            ApprovalQualification::Eligible(account) => account,
        };
        accounts.insert(user_id, account);
    }
    Ok(accounts)
}

// 把账号显示名写入节点快照。
// Service 只把仓储快照与节点关联，不复制节点重建或名称规范化规则。
//
// 返回由 BPM 节点方法刷新显示名后的节点集合。
//
// 账号快照缺失或 BPM 拒绝显示名时返回错误。
//
// `nodes`：BPM 已规划的节点集合；`accounts`：Repository 返回的账号 ID 到快照映射。
pub(super) fn apply_snapshots(
    nodes: Vec<ApprovalNodeDefinition>,
    accounts: &HashMap<String, AccountSummary>,
) -> Result<Vec<ApprovalNodeDefinition>> {
    let at = now()?;
    let mut refreshed = Vec::with_capacity(nodes.len());
    for node in nodes {
        if node.assignee_rule.is_some() {
            let source = AssigneeSource::from_rule(node.assignee_rule.as_deref())?;
            let mut node = node;
            node.assignee_label_snapshot = source.label().into();
            if let Some(id) = &node.fallback_assignee_participant_id {
                let account = accounts
                    .get(id.as_str())
                    .ok_or_else(crate::error::messages::approval::approver_not_found)?;
                let snapshot = ApprovalParticipant::new(id.clone(), account.display_name.clone())
                    .map_err(map_model_error)?;
                node.fallback_assignee_label_snapshot = Some(snapshot.name);
            }
            refreshed.push(node);
            continue;
        }

        let account = accounts
            .get(node.assignee().map_err(map_model_error)?.as_str())
            .ok_or_else(crate::error::messages::approval::revalidate_binding_graph_approver_not_found)?;
        let additional = node
            .additional_assignees
            .iter()
            .map(|person| {
                let account = accounts.get(person.participant_id.as_str()).ok_or_else(
                    crate::error::messages::approval::revalidate_binding_graph_approver_not_found,
                )?;
                ApprovalParticipant::new(person.participant_id.clone(), account.display_name.clone())
                    .map_err(map_model_error)
            })
            .collect::<Result<Vec<_>>>()?;
        refreshed.push(
            node.with_assignee_label_snapshot(account.display_name.clone(), at)
                .map_err(map_model_error)?
                .with_additional_assignees(additional)
                .map_err(map_model_error)?,
        );
    }
    Ok(refreshed)
}

// 由节点快照重建草稿入口与线性连线。
// Service 只提供连线 ID 与时间，不实现节点顺序或图完整性规则。
//
// 返回 BPM 已校验的完整草稿图。
//
// 节点、入口或线性连线模型非法时返回校验错误。
//
// `definition`：需要保持身份与业务版本的草稿定义；`nodes`：已完成账号快照刷新的完整节点集合。
pub(super) fn rebuild_draft_graph(
    definition: &ApprovalProcessDefinition,
    nodes: Vec<ApprovalNodeDefinition>,
) -> Result<DefinitionGraph> {
    let transition_ids = next_transition_ids(nodes.len());
    DefinitionGraph::rebuild_draft(definition, nodes, transition_ids, now()?).map_err(map_model_error)
}

// 为线性定义图生成调用方负责的连线 ID。
// 只生成身份，不在 Service 推导连线来源、事件或目标。
//
// 返回每节点两条连线所需的 ID 集合。
//
// 节点数量合法性由 BPM 构图方法校验。
pub(super) fn next_transition_ids(node_count: usize) -> Vec<ApprovalTransitionDefinitionId> {
    (0..node_count.saturating_mul(2)).map(|_| ApprovalTransitionDefinitionId::new(next_id())).collect()
}

// 校验定义仍为草稿且锁版本匹配。
// 可变状态与锁版本规则由 BPM 定义实体提供，本层只映射稳定错误语义。
//
// 定义可修改且锁版本一致时返回 `Ok(())`。
//
// 已发布、已退役或锁版本陈旧时返回冲突错误。
//
// `definition`：当前定义快照；`expected`：调用方期望的定义锁版本。
pub(super) fn ensure_draft_lock(definition: &ApprovalProcessDefinition, expected: u64) -> Result<()> {
    definition
        .ensure_mutable()
        .map_err(|_| Error::from_approval_code(ErrorCode::ApprovalDefinitionNotDraft))?;
    ensure_lock(definition, expected)
}

// 使用 DTO 清洗规则准备完整有序节点载荷。
// 返回按 `display_order` 排序的已清洗节点。
//
// 单个节点 `prepare` 失败时映射为模型错误。
pub(super) fn prepare_definition_nodes(
    nodes: Vec<DefinitionNodeRequest>,
) -> Result<Vec<DefinitionNodeRequest>> {
    let mut prepared = Vec::with_capacity(nodes.len());
    for node in nodes {
        prepared.push(node.prepare().map_err(map_model_error)?);
    }
    prepared.sort_by_key(|node| node.display_order);
    Ok(prepared)
}

#[cfg(test)]
mod tests {
    use bpm::ProcessKind;
    use bpm::ids::ApprovalProcessDefinitionId;
    use bpm::model::NewNodeDefinition;

    use super::super::super::assignee_source::MissingAssigneePolicy;
    use super::super::test_support::draft_definition;
    use super::*;
    use crate::entity::approval_copy::CopyTrigger;

    #[tokio::test]
    async fn authorization_failure_precedes_definition_facts_receipts_and_lock_checks() {
        use persistence_core::testing::SnapshotExecutor;

        use super::super::test_support::unavailable_service;

        let (service, actor) = unavailable_service().await;
        for expected_definition_lock_version in [0, 99] {
            let request = ReplaceDefinitionNodesRequest {
                definition_id: "definition-never-read".into(),
                expected_definition_lock_version,
                nodes: Vec::new(),
                copy_rules: None,
                idempotency_key: "replace-retry".into(),
            };
            let identity = replace_nodes_identity(
                parse_idempotency_key(&request.idempotency_key).unwrap(),
                &request.definition_id,
                request.expected_definition_lock_version,
                &request.nodes,
                None,
                actor.id(),
            )
            .unwrap();
            let error = replace_nodes_tx(
                &service,
                ReplaceNodesTxInput { request, actor: &actor, identity: &identity },
                &mut SnapshotExecutor::default(),
            )
            .await
            .unwrap_err();
            assert!(matches!(error, Error::Internal(message) if message == "测试授权设施不可用"));
        }
    }

    fn procurement_fallback_request() -> DefinitionNodeRequest {
        let mut request = DefinitionNodeRequest::new("采购复核".into(), String::new());
        request.assignee_source = AssigneeSource::DocumentProcurementOwner;
        request.missing_assignee_policy = Some(MissingAssigneePolicy::FallbackUser);
        request.fallback_assignee_user_id = Some("fallback".into());
        request.prepare().unwrap()
    }

    #[test]
    fn replacement_accepts_procurement_owner_only_for_sales_returns() {
        use crate::service::approval::process_kind::process_kind_of;

        let at = Timestamp::from_unix_secs(1).unwrap();
        let request = procurement_fallback_request();
        for document_type in DocumentType::ALL {
            let graph = DefinitionGraph {
                definition: draft_definition(process_kind_of(document_type), "n1"),
                nodes: vec![],
                transitions: vec![],
            };
            let result = plan_replacement(&graph, std::slice::from_ref(&request), at);
            if document_type == DocumentType::SalesReturnCase {
                assert_eq!(result.unwrap()[0].assignee_rule.as_deref(), request.assignee_source.rule());
            } else {
                assert!(
                    matches!(result, Err(Error::ValidationError(message)) if message.contains("仅适用于销售售后单"))
                );
            }
        }
    }

    #[test]
    fn replacement_freezes_fallback_name_in_graph_and_view() {
        use super::super::mapping::node_view;

        let graph = DefinitionGraph {
            definition: draft_definition(ProcessKind::SalesReturnCase, "n1"),
            nodes: vec![],
            transitions: vec![],
        };
        let at = Timestamp::from_unix_secs(1).unwrap();
        let mut extra = DefinitionNodeRequest::new("终审".into(), "fallback".into());
        extra.display_order = 2;
        let nodes = plan_replacement(&graph, &[extra, procurement_fallback_request()], at).unwrap();
        assert_eq!(definition_assignee_ids(&nodes), ["fallback"]);
        assert!(apply_snapshots(nodes.clone(), &HashMap::new()).is_err());
        let mut account = AccountSummary::new("fallback", AccountKind::Admin, true).with_display_name(" ");
        assert!(
            apply_snapshots(nodes.clone(), &HashMap::from([("fallback".into(), account.clone())])).is_err()
        );

        account = account.with_display_name(" 采购兜底人 ");
        let nodes = apply_snapshots(nodes, &HashMap::from([("fallback".into(), account)])).unwrap();
        let replaced = rebuild_draft_graph(&graph.definition, nodes).unwrap();
        let node = &replaced.nodes[0];
        assert!(node.assignee_participant_id.is_none());
        let view = node_view(node).unwrap();
        assert_eq!(view.assignee_name_snapshot, "单据原采购负责人");
        assert_eq!(view.missing_assignee_policy, Some(MissingAssigneePolicy::FallbackUser));
        assert_eq!(view.fallback_assignee_user_id.as_deref(), Some("fallback"));
        assert_eq!(view.fallback_assignee_name_snapshot.as_deref(), Some("采购兜底人"));
    }

    #[tokio::test]
    async fn fallback_account_requires_both_approval_permissions() {
        use erp_identity::entity::access_control::ResolvedScope;
        use erp_identity::testing::fixed_authorization;
        use erp_permissions::approval_instance::{INSTANCE_LIST, SUBMIT_DECISION};
        use persistence_core::testing::SnapshotExecutor;

        let graph = DefinitionGraph {
            definition: draft_definition(ProcessKind::SalesReturnCase, "n1"),
            nodes: vec![],
            transitions: vec![],
        };
        let nodes = plan_replacement(
            &graph,
            &[procurement_fallback_request()],
            Timestamp::from_unix_secs(1).unwrap(),
        )
        .unwrap();
        let scope = ResolvedScope { role_clauses: vec![], user_limit: None };
        let mut executor = SnapshotExecutor::default();
        for permission in [INSTANCE_LIST, SUBMIT_DECISION] {
            let authorization = fixed_authorization(&[permission], scope.clone(), vec![], vec![]).unwrap();
            assert!(matches!(
                validate_assignees(&authorization, &nodes, &mut executor).await,
                Err(Error::BusinessLogicError(_))
            ));
        }
        let authorization =
            fixed_authorization(&[INSTANCE_LIST, SUBMIT_DECISION], scope, vec![], vec![]).unwrap();
        assert!(
            validate_assignees(&authorization, &nodes, &mut executor).await.unwrap().contains_key("fallback")
        );
    }

    #[test]
    fn snapshots_refresh_all_assignees_and_reject_missing_or_invalid_names() {
        let mut graph = super::super::test_support::two_node_publish_graph();
        graph.nodes[0] = graph.nodes[0]
            .clone()
            .with_additional_assignees(vec![
                ApprovalParticipant::new(ParticipantId::new("u3").unwrap(), "旧或签人").unwrap(),
            ])
            .unwrap();
        let mut accounts = [("u3", "或签人"), ("u2", "复核人"), ("u1", "初审人")]
            .into_iter()
            .map(|(id, name)| {
                (id.to_owned(), AccountSummary::new(id, AccountKind::Admin, true).with_display_name(name))
            })
            .collect::<HashMap<_, _>>();
        let refreshed = apply_snapshots(graph.nodes.clone(), &accounts).unwrap();
        assert_eq!(refreshed[0].assignee_label_snapshot, "初审人");
        assert_eq!(refreshed[0].additional_assignees[0].name, "或签人");
        assert_eq!(refreshed[1].assignee_label_snapshot, "复核人");

        accounts.remove("u3");
        assert!(matches!(apply_snapshots(graph.nodes.clone(), &accounts),
            Err(Error::ValidationError(message)) if message == "指定审批人账号不存在、已停用或任职失效"));

        accounts.insert("u3".into(), AccountSummary::new("u3", AccountKind::Admin, true));
        assert!(apply_snapshots(graph.nodes, &accounts).is_err());
    }

    #[test]
    fn omitted_copy_rules_follow_node_identity_and_reject_deleted_nodes() {
        let node = |id: &str, display_order| {
            ApprovalNodeDefinition::new(NewNodeDefinition {
                id: ApprovalNodeDefinitionId::new(id),
                process_definition_id: ApprovalProcessDefinitionId::new("definition"),
                node_key: id.into(),
                node_name: id.into(),
                node_purpose: None,
                display_order,
                assignee_participant_id: Some(ParticipantId::new("approver").unwrap()),
                assignee_label_snapshot: "审批人".into(),
                at: Timestamp::from_unix_secs(1).unwrap(),
            })
            .unwrap()
        };
        let old = vec![node("first", 1), node("second", 2)];
        let reordered = vec![node("second", 1), node("first", 2)];
        let rule = ApprovalCopyRule {
            trigger: CopyTrigger::NodeApproved,
            node_order: Some(1),
            recipient_user_ids: vec!["reader".into()],
        };
        let preserved = preserve_copy_rules(vec![rule.clone()], &old, &reordered).unwrap();
        assert_eq!(preserved[0].node_order, Some(2));
        assert!(preserve_copy_rules(vec![rule], &old, &[node("second", 1)]).is_err());
    }

    // 验证：陈旧锁或 VersionConflict 立即失败，不得继续规划或写图。
    #[test]
    fn stale_lock_has_no_partial_write() {
        let definition = draft_definition(ProcessKind::StockAdjustment, "n1");
        let stale = ensure_draft_lock(&definition, 99).unwrap_err();
        assert_eq!(stale.code(), Some(ErrorCode::ApprovalDefinitionVersionConflict));
        let current = definition.definition_lock_version();
        assert!(matches!(ensure_draft_lock(&definition, current), Ok(())));
        assert!(matches!(
            applied_definition(CasWriteOutcome::VersionConflict(definition.clone())),
            Err(Error::Coded(ErrorCode::ApprovalDefinitionVersionConflict))
        ));
    }

    // 验证：已发布结构不可改。
    #[test]
    fn published_and_retired_are_immutable() {
        let mut definition = draft_definition(ProcessKind::StockAdjustment, "n1");
        definition
            .publish(ParticipantId::new("admin").unwrap(), Timestamp::from_unix_secs(2).unwrap())
            .unwrap();
        let error = ensure_draft_lock(&definition, definition.definition_lock_version()).unwrap_err();
        assert_eq!(error.code(), Some(ErrorCode::ApprovalDefinitionNotDraft));
        definition
            .retire(ParticipantId::new("admin").unwrap(), Timestamp::from_unix_secs(3).unwrap())
            .unwrap();
        assert!(ensure_draft_lock(&definition, 1).is_err());
    }
}
