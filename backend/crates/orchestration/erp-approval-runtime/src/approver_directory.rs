//! 将组织负责人、售后单原采购负责人及账号资格接入工作流。
use std::future::Future;
use std::sync::Arc;

use application_core::AuditActor;
use bpm::graph::DefinitionGraph;
use bpm::ids::ApprovalProcessInstanceId;
use bpm::model::{
    ApprovalAssigneeBindingSource, ApprovalCommandReceipt, AssigneeResolution, ParticipantId, Timestamp,
};
use erp_core::AccountKind;
use erp_core::common::time::Instant;
use erp_identity::entity::organization::OrgUnitKind;
use erp_identity::service::organization::leader::applicant_leader;
use erp_identity::{AccountSummary, AuthorizationService};
use erp_permissions::approval_instance;
use erp_read_models::returns_center::sales_return::{
    SalesReturnProcurementSource, resolve_sales_return_procurement_source,
};
use erp_workflow::ports::{
    ApproverDirectory, ApproverResolutionContext, DynamicResolutionOutcome, ResolvedApprover,
};
use erp_workflow::service::approval::assignee_source::{AssigneeSource, MissingAssigneePolicy};
use erp_workflow::service::approval::dynamic_assignees::{resolve_graph, revalidate_assignments};
use erp_workflow::service::approval::execution::PlannedWrites;
use erp_workflow::{BpmExt, Error as WorkflowError, Result as WorkflowResult};
use mongodb::Database;
use persistence_core::Executor;

use crate::errors::formatting::approver_directory as error_message;
use crate::errors::map_workflow_error as map_service;
use crate::errors::messages::approver_directory::{
    self as messages, CONFIGURATION_PROCUREMENT_NOT_CONFIGURED as PROCUREMENT_POLICY_MISSING,
};
use crate::{Error, Result};

const PROCUREMENT_SKIPPED_REASON: &str = "该售后单为自有库存履约，无关联原采购单，系统自动跳过采购审批";
const PROCUREMENT_OWNER_INELIGIBLE: &str = "原采购负责人账号已停用或缺少审批权限，请联系管理员处理";
const PROCUREMENT_FALLBACK_INELIGIBLE: &str = "兜底审批人账号已停用或缺少审批权限，请联系管理员处理";

struct RuntimeApprovers<'a> {
    db: &'a Database,
    identity: &'a AuthorizationService,
}

impl ApproverDirectory for RuntimeApprovers<'_> {
    async fn resolve(
        &self,
        context: ApproverResolutionContext<'_>,
        source: AssigneeSource,
        at: Instant,
        ex: &mut dyn Executor,
    ) -> WorkflowResult<DynamicResolutionOutcome> {
        let kind = match source {
            AssigneeSource::ApplicantTeamLeader => OrgUnitKind::Team,
            AssigneeSource::ApplicantDepartmentLeader => OrgUnitKind::Department,
            AssigneeSource::DocumentProcurementOwner => {
                if !source.is_supported_for(context.document_type) {
                    return Err(WorkflowError::ValidationError(
                        messages::PROCUREMENT_OWNER_UNSUPPORTED.into(),
                    ));
                }
                let procurement = resolve_sales_return_procurement_source(self.db, context.subject_id, ex)
                    .await
                    .map_err(|error| map_service(Error::from(error)));
                return resolve_procurement_approver(context, at, procurement, move |user_id| {
                    self.approver_account(user_id, ex)
                })
                .await;
            },
            AssigneeSource::Specified => {
                return Err(WorkflowError::ValidationError(messages::APPROVAL_STEP_DISALLOWED.into()));
            },
        };

        let unit = applicant_leader(self.db, context.applicant, kind, at, ex)
            .await
            .map_err(|error| map_service(Error::from(error)))?;
        let leader = unit
            .leader
            .ok_or_else(|| WorkflowError::ValidationError(messages::ORGANIZATION_OWNER_INVALID.into()))?;
        let account = match self.approver_account(leader.user_id, ex).await? {
            ApproverEligibility::Eligible(account) => account,
            ApproverEligibility::Inactive => {
                return Err(WorkflowError::ValidationError(messages::APPROVAL_OWNER_NOT_FOUND.into()));
            },
            ApproverEligibility::MissingPermissions => {
                return Err(WorkflowError::ValidationError(messages::APPROVAL_OWNER_MISSING.into()));
            },
        };
        resolved_approver(
            account,
            source,
            context.applicant,
            unit.base.id,
            unit.name,
            leader.assignment_id,
            at,
        )
    }
}

enum ApproverEligibility {
    Eligible(AccountSummary),
    Inactive,
    MissingPermissions,
}

impl RuntimeApprovers<'_> {
    async fn approver_account(
        &self,
        user_id: String,
        ex: &mut dyn Executor,
    ) -> WorkflowResult<ApproverEligibility> {
        let actor = AuditActor::new(user_id.clone(), user_id, AccountKind::Admin);
        let required = [approval_instance::INSTANCE_LIST, approval_instance::SUBMIT_DECISION];
        let qualified = self
            .identity
            .permissions(&actor, &required, ex)
            .await
            .map_err(|error| map_service(Error::from(error)))?;
        Ok(match qualified {
            Some(qualified) if qualified.same_role(&required) => {
                ApproverEligibility::Eligible(qualified.account().clone())
            },
            Some(_) => ApproverEligibility::MissingPermissions,
            None => ApproverEligibility::Inactive,
        })
    }
}

async fn resolve_procurement_approver<F>(
    context: ApproverResolutionContext<'_>,
    at: Instant,
    source: WorkflowResult<Option<SalesReturnProcurementSource>>,
    account: impl FnOnce(String) -> F,
) -> WorkflowResult<DynamicResolutionOutcome>
where
    F: Future<Output = WorkflowResult<ApproverEligibility>>,
{
    let (user_id, source_id, source_name, assignment_id, ineligible) = match source? {
        Some(source) => {
            let user_id = source.owner_user_id.filter(|id| !id.trim().is_empty()).ok_or_else(|| {
                WorkflowError::ValidationError(error_message!(
                    purchase_order_procurement_invalid,
                    source.purchase_order_no
                ))
            })?;
            (
                user_id,
                source.purchase_order_id.clone(),
                source.purchase_order_no,
                source.purchase_order_id,
                PROCUREMENT_OWNER_INELIGIBLE,
            )
        },
        None => match context.missing_policy {
            Some(MissingAssigneePolicy::AutoSkip) => {
                return Ok(DynamicResolutionOutcome::Skipped { reason: PROCUREMENT_SKIPPED_REASON.into() });
            },
            Some(MissingAssigneePolicy::FallbackUser) => {
                let user_id =
                    context.fallback_user_id.filter(|id| !id.trim().is_empty()).ok_or_else(|| {
                        WorkflowError::ValidationError(messages::CONFIGURATION_APPROVER_NOT_CONFIGURED.into())
                    })?;
                (
                    user_id.into(),
                    "fallback".into(),
                    "兜底审批人".into(),
                    "FALLBACK_USER".into(),
                    PROCUREMENT_FALLBACK_INELIGIBLE,
                )
            },
            None => return Err(WorkflowError::ValidationError(PROCUREMENT_POLICY_MISSING.into())),
        },
    };
    let ApproverEligibility::Eligible(account) = account(user_id).await? else {
        return Err(WorkflowError::ValidationError(ineligible.into()));
    };
    resolved_approver(
        account,
        AssigneeSource::DocumentProcurementOwner,
        context.subject_id,
        source_id,
        source_name,
        assignment_id,
        at,
    )
}

fn resolved_approver(
    account: AccountSummary,
    source: AssigneeSource,
    subject_id: &str,
    source_id: String,
    source_name: String,
    assignment_id: String,
    at: Instant,
) -> WorkflowResult<DynamicResolutionOutcome> {
    let participant_id =
        ParticipantId::new(account.id).map_err(|error| WorkflowError::ValidationError(error.to_string()))?;
    Ok(DynamicResolutionOutcome::Resolved(ResolvedApprover::new(
        participant_id,
        AssigneeResolution {
            rule: source
                .rule()
                .ok_or_else(|| WorkflowError::ValidationError(messages::APPROVER_SOURCE_UNSUPPORTED.into()))?
                .into(),
            subject_id: subject_id.into(),
            source_id,
            source_name,
            assignment_id,
            participant_name: account.display_name,
            resolved_at: Timestamp::from_unix_secs(at.unix_secs())
                .map_err(|error| WorkflowError::ValidationError(error.to_string()))?,
        },
    )?))
}

/// 解析无需业务单据 ID 的动态审批人。单据来源节点须使用带主题 ID 的入口。
pub async fn resolve_approvers(
    db: &Database,
    identity: &Arc<AuthorizationService>,
    graph: DefinitionGraph,
    applicant: &str,
    ex: &mut dyn Executor,
) -> Result<DefinitionGraph> {
    resolve_approvers_for_subject(db, identity, graph, applicant, "", ex).await
}

/// 按申请人与本次审批主题解析动态审批人，沿用调用方执行器。
pub async fn resolve_approvers_for_subject(
    db: &Database,
    identity: &Arc<AuthorizationService>,
    graph: DefinitionGraph,
    applicant: &str,
    subject_id: &str,
    ex: &mut dyn Executor,
) -> Result<DefinitionGraph> {
    Ok(resolve_graph(&RuntimeApprovers { db, identity }, graph, applicant, subject_id, Instant::now(), ex)
        .await?)
}

/// 写入审批实例前，在原事务重新核对动态指派、跳过状态和当前权限。
pub async fn revalidate_approvers(
    db: &Database,
    identity: &Arc<AuthorizationService>,
    writes: &PlannedWrites,
    ex: &mut dyn Executor,
) -> Result<()> {
    if !writes.created_assignees.iter().any(|binding| {
        binding.resolution.is_some()
            || binding.assignment_source == ApprovalAssigneeBindingSource::AutoSkipped
    }) {
        return Ok(());
    }
    let graph = db
        .bpm_workflow()
        .load_definition_graph(&writes.instance.process_definition_id, ex)
        .await?
        .ok_or_else(messages::approval_missing)?;
    Ok(revalidate_assignments(
        &RuntimeApprovers { db, identity },
        &writes.instance,
        &graph,
        &writes.created_assignees,
        Instant::now(),
        ex,
    )
    .await?)
}

/// 加载原启动回放，或解析不依赖业务单据 ID 的动态审批人。
pub async fn resolve_start_approvers(
    db: &Database,
    identity: &Arc<AuthorizationService>,
    graph: DefinitionGraph,
    applicant: &str,
    receipt: Option<&ApprovalCommandReceipt>,
    ex: &mut dyn Executor,
) -> Result<DefinitionGraph> {
    resolve_start_approvers_for_subject(db, identity, graph, applicant, "", receipt, ex).await
}

/// 新命令沿用原执行器解析动态审批人；回放只恢复原实例的冻结指派。
/// 传入的主题 ID 须与回放实例一致；命令摘要由统一启动入口核验。
pub async fn resolve_start_approvers_for_subject(
    db: &Database,
    identity: &Arc<AuthorizationService>,
    graph: DefinitionGraph,
    applicant: &str,
    subject_id: &str,
    receipt: Option<&ApprovalCommandReceipt>,
    ex: &mut dyn Executor,
) -> Result<DefinitionGraph> {
    let Some(receipt) = receipt else {
        return resolve_approvers_for_subject(db, identity, graph, applicant, subject_id, ex).await;
    };

    let instance = db
        .bpm_workflow()
        .find_instance_by_id(&ApprovalProcessInstanceId::new(&receipt.result_ref), ex)
        .await?
        .ok_or_else(messages::approval_submission_result_not_found)?;
    if instance.started_by.as_str() != applicant
        || (!subject_id.is_empty() && instance.subject.subject_id() != subject_id)
        || instance.process_definition_id.as_ref() != graph.definition.base.id
        || instance.definition_version != graph.definition.definition_version
    {
        return Err(messages::approval_result_conflict());
    }

    db.bpm_workflow().load_instance_graph(&instance, ex).await?.ok_or_else(messages::approval_missing)
}

#[cfg(test)]
mod tests {
    use std::future::ready;

    use bpm::ProcessKind;
    use bpm::ids::{ApprovalInstanceAssigneeId, ApprovalNodeDefinitionId, ApprovalProcessDefinitionId};
    use bpm::model::{
        ApprovalInstanceAssignee, ApprovalNodeDefinition, ApprovalProcessDefinition, ApprovalProcessInstance,
        NewNodeDefinition, NewProcessInstance, SubjectRef,
    };
    use erp_workflow::entity::document_registry::DocumentType;
    use persistence_core::{ExecutionBoundary, ReadExecutor};

    use super::*;

    const POLICIES: [MissingAssigneePolicy; 2] =
        [MissingAssigneePolicy::AutoSkip, MissingAssigneePolicy::FallbackUser];

    fn context(policy: MissingAssigneePolicy) -> ApproverResolutionContext<'static> {
        ApproverResolutionContext {
            applicant: "applicant",
            document_type: DocumentType::SalesReturnCase,
            subject_id: "return-1",
            missing_policy: Some(policy),
            fallback_user_id: (policy == MissingAssigneePolicy::FallbackUser).then_some("fallback-reviewer"),
        }
    }

    fn procurement(owner: Option<&str>) -> Option<SalesReturnProcurementSource> {
        Some(SalesReturnProcurementSource {
            purchase_order_id: "po-1".into(),
            purchase_order_no: "PO-2026-001".into(),
            owner_user_id: owner.map(str::to_owned),
        })
    }

    fn eligible(user_id: String) -> ApproverEligibility {
        ApproverEligibility::Eligible(
            AccountSummary::new(user_id, AccountKind::Admin, true).with_display_name(" 张三 "),
        )
    }

    fn no_account_lookup(_: String) -> std::future::Ready<WorkflowResult<ApproverEligibility>> {
        panic!("unexpected account lookup")
    }

    fn assert_validation_error(result: WorkflowResult<DynamicResolutionOutcome>, expected: &str) {
        assert!(matches!(result, Err(WorkflowError::ValidationError(message)) if message == expected));
    }

    #[tokio::test]
    async fn t6_qualified_owner_takes_precedence_over_both_missing_policies() {
        let at = Instant::from_unix_secs(10);
        for policy in POLICIES {
            let result = resolve_procurement_approver(
                context(policy),
                at,
                Ok(procurement(Some("buyer"))),
                |user_id| {
                    assert_eq!(user_id, "buyer");
                    ready(Ok(eligible(user_id)))
                },
            )
            .await
            .unwrap();
            let DynamicResolutionOutcome::Resolved(approver) = result else { panic!("expected owner") };
            assert_eq!(approver.participant.participant_id.as_str(), "buyer");
            assert_eq!(approver.participant.name, "张三");
            assert_eq!(approver.resolution.rule, "DOCUMENT_PROCUREMENT_OWNER");
            assert_eq!(approver.resolution.subject_id, "return-1");
            assert_eq!(approver.resolution.source_id, "po-1");
            assert_eq!(approver.resolution.source_name, "PO-2026-001");
            assert_eq!(approver.resolution.assignment_id, "po-1");
            assert_eq!(approver.resolution.resolved_at, Timestamp::from_unix_secs(10).unwrap());
        }
    }

    #[tokio::test]
    async fn t6_missing_or_ineligible_owner_cannot_skip_or_fall_back() {
        let at = Instant::from_unix_secs(10);
        for policy in POLICIES {
            for owner in [None, Some("")] {
                assert_validation_error(
                    resolve_procurement_approver(
                        context(policy),
                        at,
                        Ok(procurement(owner)),
                        no_account_lookup,
                    )
                    .await,
                    "关联原采购单 PO-2026-001 未指定采购负责人，请先维护采购单负责人后再提交",
                );
            }
            for ineligible in [ApproverEligibility::Inactive, ApproverEligibility::MissingPermissions] {
                let result = resolve_procurement_approver(
                    context(policy),
                    at,
                    Ok(procurement(Some("buyer"))),
                    |user_id| {
                        assert_eq!(user_id, "buyer");
                        ready(Ok(ineligible))
                    },
                )
                .await;
                assert_validation_error(result, PROCUREMENT_OWNER_INELIGIBLE);
            }
        }
    }

    #[tokio::test]
    async fn t7_only_confirmed_absence_can_skip_or_use_qualified_fallback() {
        let at = Instant::from_unix_secs(10);
        let result = resolve_procurement_approver(
            context(MissingAssigneePolicy::AutoSkip),
            at,
            Ok(None),
            no_account_lookup,
        )
        .await
        .unwrap();
        assert!(
            matches!(result, DynamicResolutionOutcome::Skipped { reason } if reason == PROCUREMENT_SKIPPED_REASON)
        );

        let fallback = context(MissingAssigneePolicy::FallbackUser);
        let result = resolve_procurement_approver(fallback, at, Ok(None), |user_id| {
            assert_eq!(user_id, "fallback-reviewer");
            ready(Ok(eligible(user_id)))
        })
        .await
        .unwrap();
        let DynamicResolutionOutcome::Resolved(approver) = result else {
            panic!("expected fallback reviewer")
        };
        assert_eq!(approver.participant.participant_id.as_str(), "fallback-reviewer");
        assert_eq!(approver.resolution.subject_id, "return-1");
        assert_eq!(approver.resolution.source_id, "fallback");
        assert_eq!(approver.resolution.assignment_id, "FALLBACK_USER");
        for ineligible in [ApproverEligibility::Inactive, ApproverEligibility::MissingPermissions] {
            assert_validation_error(
                resolve_procurement_approver(fallback, at, Ok(None), |_| ready(Ok(ineligible))).await,
                PROCUREMENT_FALLBACK_INELIGIBLE,
            );
        }
        assert_validation_error(
            resolve_procurement_approver(
                ApproverResolutionContext { fallback_user_id: None, ..fallback },
                at,
                Ok(None),
                no_account_lookup,
            )
            .await,
            "未配置兜底审批人，请检查审批流程配置",
        );
        assert_validation_error(
            resolve_procurement_approver(
                ApproverResolutionContext { missing_policy: None, ..fallback },
                at,
                Ok(None),
                no_account_lookup,
            )
            .await,
            "未配置原采购负责人缺失策略",
        );
    }

    struct ProcurementDirectory {
        source: Option<SalesReturnProcurementSource>,
        read_boundary: ExecutionBoundary,
    }

    impl ApproverDirectory for ProcurementDirectory {
        async fn resolve(
            &self,
            context: ApproverResolutionContext<'_>,
            source: AssigneeSource,
            at: Instant,
            ex: &mut dyn Executor,
        ) -> WorkflowResult<DynamicResolutionOutcome> {
            assert_eq!(source, AssigneeSource::DocumentProcurementOwner);
            assert_eq!(context.subject_id, "return-1");
            assert!(self.read_boundary.is_current(ex));
            resolve_procurement_approver(context, at, Ok(self.source.clone()), |id| ready(Ok(eligible(id))))
                .await
        }
    }

    #[tokio::test]
    async fn t7_write_recheck_rejects_a_new_purchase_source_even_with_the_same_user() {
        let at = Instant::from_unix_secs(10);
        let timestamp = Timestamp::from_unix_secs(at.unix_secs()).unwrap();
        let definition_id = ApprovalProcessDefinitionId::new("definition-1");
        let applicant = ParticipantId::new("applicant").unwrap();
        let definition = ApprovalProcessDefinition::new_draft(
            definition_id.clone(),
            ProcessKind::SalesReturnCase,
            1,
            "售后审批",
            "buyer",
            applicant.clone(),
            timestamp,
        )
        .unwrap();
        let instance = ApprovalProcessInstance::start_running(NewProcessInstance {
            id: ApprovalProcessInstanceId::new("instance-1"),
            process_definition_id: definition_id.clone(),
            definition_version: 1,
            process_kind: ProcessKind::SalesReturnCase,
            subject: SubjectRef::new("sales_return_case", "return-1").unwrap(),
            subject_version: 1,
            started_by: applicant,
            at: timestamp,
        })
        .unwrap();
        let mut executor = ReadExecutor::default();
        let mut directory =
            ProcurementDirectory { source: None, read_boundary: executor.boundary().unwrap() };
        for policy in POLICIES {
            let mut node = ApprovalNodeDefinition::new(NewNodeDefinition {
                id: ApprovalNodeDefinitionId::new("node-1"),
                process_definition_id: definition_id.clone(),
                node_key: "buyer".into(),
                node_name: "采购审批".into(),
                node_purpose: None,
                display_order: 1,
                assignee_participant_id: None,
                assignee_label_snapshot: "单据原采购负责人".into(),
                at: timestamp,
            })
            .unwrap();
            let context = context(policy);
            node.assignee_rule = AssigneeSource::DocumentProcurementOwner.rule().map(str::to_owned);
            node.missing_assignee_policy = Some(policy.as_str().into());
            node.fallback_assignee_participant_id =
                context.fallback_user_id.map(|id| ParticipantId::new(id).unwrap());
            node.fallback_assignee_label_snapshot = context.fallback_user_id.map(|_| "兜底审批人".into());
            let graph =
                DefinitionGraph { definition: definition.clone(), nodes: vec![node], transitions: vec![] };

            directory.source = None;
            let binding_id = ApprovalInstanceAssigneeId::new("binding-1");
            let binding = match directory
                .resolve(context, AssigneeSource::DocumentProcurementOwner, at, &mut executor)
                .await
                .unwrap()
            {
                DynamicResolutionOutcome::Skipped { reason } => ApprovalInstanceAssignee::auto_skipped(
                    binding_id,
                    instance.typed_id(),
                    "buyer",
                    reason,
                    timestamp,
                )
                .unwrap(),
                DynamicResolutionOutcome::Resolved(approver) => {
                    let mut binding = ApprovalInstanceAssignee::from_definition(
                        binding_id,
                        instance.typed_id(),
                        "buyer",
                        approver.participant.participant_id,
                        timestamp,
                    )
                    .unwrap();
                    binding.resolution = Some(approver.resolution);
                    binding
                },
            };
            let bindings = [binding];
            revalidate_assignments(&directory, &instance, &graph, &bindings, at, &mut executor)
                .await
                .unwrap();
            directory.source = procurement(Some("fallback-reviewer"));
            let result =
                revalidate_assignments(&directory, &instance, &graph, &bindings, at, &mut executor).await;
            assert!(
                matches!(result, Err(WorkflowError::ValidationError(message)) if message.contains("已变化"))
            );
        }
    }

    #[tokio::test]
    async fn source_errors_cannot_be_treated_as_no_source() {
        let at = Instant::from_unix_secs(10);
        for policy in POLICIES {
            for error in [
                WorkflowError::NotFound("售后单不存在".into()),
                WorkflowError::NotFound("原采购单不存在".into()),
                WorkflowError::ValidationError("采购来源 ID 无效".into()),
            ] {
                let expected = error.to_string();
                let result =
                    resolve_procurement_approver(context(policy), at, Err(error), no_account_lookup).await;
                assert!(matches!(result, Err(error) if error.to_string() == expected));
            }
        }
    }
}
