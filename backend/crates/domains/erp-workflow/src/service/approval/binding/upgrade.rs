use application_core::AuditActor;
use bpm::ids::ApprovalProcessDefinitionId;
use bpm::model::types::ModelError;
use bpm::model::{ApprovalCommandReceipt, Timestamp};
use erp_core::common::time::Instant;
use erp_identity::{AuthorizationService, SharedRbacService};
use mongodb::Database;
use persistence_core::Executor;

use super::super::execution::idempotency::{ReceiptBranch, payload_conflict_error};
use super::super::execution::{
    PreparedCommandIdentity, map_receipt_first_write_error, upgrade_binding_identity,
};
use super::super::policy::{ProcessRequiredApprovalPolicy, require_process_required};
use super::super::scope::approval_binding_upgrade_authorization_with_executor;
use super::super::upgrade_subject::{
    ApprovalUpgradeSubjectFacts, ensure_initial_unsubmitted_approval_upgrade_subject,
    load_approval_upgrade_subject_facts,
};
use super::DEFINITION_UPGRADED_AUDIT_ACTION;
use super::bind::{load_published_graph, load_registered_document};
use super::revalidate::revalidate_binding_graph;
use super::types::{
    AuthorizedUpgradeContext, UpgradeBindingOutcome, UpgradeBindingResultView, UpgradeBindingView,
    UpgradeUnsubmittedDefinitionCommand,
};
use crate::entity::document_registry::business_document::{
    ApprovalBindingUpgradeError, ApprovalBindingUpgradeInput, ApprovalDefinitionBinding,
};
use crate::entity::document_registry::workflow_action::ApprovalBindingActionContext;
use crate::entity::document_registry::{
    BusinessDocument, BusinessDocumentId, WorkflowAction, WorkflowActionData, WorkflowActionType,
};
use crate::error::{Error, Result};
use crate::ports::PreparedWorkflowAudit;
use crate::repository::bpm::DefinitionGraph;
use crate::repository::{BpmExt, DocumentRegistryExt};

/// 升级未提交且未启动单据的绑定到当前发布版本。
///
/// 目标固定为当前唯一 `PUBLISHED` 定义，禁止客户端提交定义 ID。
/// 本端口不开事务；运行层必须传入同一外层事务执行器。
///
/// Fresh 返回从新动作投影的 `Applied`；同载荷收据返回从原动作
/// 严格重建的 `Replay`。
///
/// 身份、授权、收据、动作、强实体、注册行、定义图或人员重验失败时
/// 返回错误。任何收据冲突之外的 duplicate 不得进入恢复。
/// 升级入口参数由固定 Port 和命令组成：db/各 Port/命令/操作人/执行器由组合根固定装配，顺序由调用点锚定；告警逐项压制。
///
/// `identity_service`：定义绑定使用的身份目录服务；`rbac`：共享 RBAC 服务。
/// `command`：精确对象、强版本、绑定 CAS、原因和预构造幂等身份；`actor`：已认证操作人；仍需在事务内重验账号与授权。
/// `executor`：调用方事务执行器。
#[allow(clippy::too_many_arguments)]
pub async fn upgrade_unsubmitted_document_definition(
    authorization: &AuthorizationService,
    identity_service: &SharedRbacService,
    db: &Database,
    rbac: &dyn crate::ports::WorkflowAuthorizationPort,
    upgrade: &dyn crate::ports::UpgradeSubjectPort,
    audit: &dyn crate::ports::WorkflowAuditPort,
    command: &UpgradeUnsubmittedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<UpgradeBindingResultView> {
    let reason = normalized_upgrade_reason(command)?;
    ensure_prepared_upgrade_identity(command, actor, reason)?;

    let authorized =
        load_authorized_upgrade_context(authorization, upgrade, command, actor, executor).await?;

    let receipt = find_upgrade_receipt(db, &command.identity, executor).await?;
    match command.identity.classify(receipt.as_ref()) {
        ReceiptBranch::SamePayload(receipt) => {
            return replay_upgrade_result(db, command, actor, reason, receipt, executor).await;
        },
        ReceiptBranch::PayloadConflict => return Err(payload_conflict_error()),
        ReceiptBranch::Fresh => {},
    }

    authorized.facts.ensure_expected_business_object_version(command.expected_business_object_version)?;
    ensure_initial_unsubmitted_approval_upgrade_subject(upgrade, &authorized.facts, executor).await?;
    apply_fresh_upgrade(
        authorization,
        identity_service,
        db,
        rbac,
        audit,
        ApplyFreshUpgradeInput {
            command,
            actor,
            reason,
            facts: &authorized.facts,
            policy: &authorized.policy,
            actor_role: &authorized.actor_role,
        },
        executor,
    )
    .await
}

/// 在 unknown/duplicate 恢复的新事务中只执行授权回读。
///
/// 本端口绝不调用 Fresh 门禁与任何写入；运行层必须为每次恢复尝试传入可用的
/// 新事务执行器。
///
/// 同载荷 V3 收据及其不可变动作完整时返回 `Some(Replay)`；收据尚不存在
/// 返回 `None`。
///
/// 强业务身份、当前账号、完整管理授权、收据载荷或动作证明
/// 任一失败时返回错误。
///
/// `executor`：本次恢复使用的新事务执行器。
pub async fn replay_unsubmitted_document_definition_upgrade(
    authorization: &AuthorizationService,
    db: &Database,
    upgrade: &dyn crate::ports::UpgradeSubjectPort,
    command: &UpgradeUnsubmittedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<Option<UpgradeBindingResultView>> {
    let reason = normalized_upgrade_reason(command)?;
    ensure_prepared_upgrade_identity(command, actor, reason)?;

    let _authorized =
        load_authorized_upgrade_context(authorization, upgrade, command, actor, executor).await?;

    let receipt = find_upgrade_receipt(db, &command.identity, executor).await?;
    match command.identity.classify(receipt.as_ref()) {
        ReceiptBranch::SamePayload(receipt) => {
            replay_upgrade_result(db, command, actor, reason, receipt, executor).await.map(Some)
        },
        ReceiptBranch::PayloadConflict => Err(payload_conflict_error()),
        ReceiptBranch::Fresh => Ok(None),
    }
}

// 在处理升级前规范化变更原因，命令签署及不可变动作必须使用同一个值。
fn normalized_upgrade_reason(command: &UpgradeUnsubmittedDefinitionCommand) -> Result<&str> {
    let reason = command.reason.trim();
    if reason.is_empty() {
        return Err(crate::error::messages::approval::normalized_upgrade_reason_reason_required());
    }
    if command.action_id.as_ref().trim().is_empty() || command.receipt_id.as_ref().trim().is_empty() {
        return Err(crate::error::messages::approval::binding_generate_failed());
    }
    Ok(reason)
}

// 准备绑定升级时先读精确单据、当前绑定及强业务事实，再核对账号和当前三重授权。
async fn load_authorized_upgrade_context(
    authorization: &AuthorizationService,
    upgrade: &dyn crate::ports::UpgradeSubjectPort,
    command: &UpgradeUnsubmittedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<AuthorizedUpgradeContext> {
    let facts =
        load_approval_upgrade_subject_facts(upgrade, command.document_type, &command.document_id, executor)
            .await?;
    let policy = require_process_required(facts.document_type)?;
    let authorization =
        approval_binding_upgrade_authorization_with_executor(authorization, actor, &facts, executor).await?;
    Ok(AuthorizedUpgradeContext { facts, policy, actor_role: authorization.actor_role })
}

// 消费运行层准备的升级命令身份前，重算并校验本命令的签署内容完全匹配。
fn ensure_prepared_upgrade_identity(
    command: &UpgradeUnsubmittedDefinitionCommand,
    actor: &AuditActor,
    reason: &str,
) -> Result<()> {
    let expected = upgrade_binding_identity(
        command.document_type.as_str(),
        &command.document_id,
        command.expected_business_object_version,
        command.expected_binding_version,
        reason,
        actor.id(),
        command.identity.idempotency_key().clone(),
    )?;
    let scopes = command.identity.scope_candidates();
    if command.identity.current() != expected.current()
        || scopes.len() != 1
        || scopes.first().copied() != Some(command.identity.current().scope().as_str())
    {
        return Err(payload_conflict_error());
    }
    Ok(())
}

// 重试升级时按已准备的 V3 命令身份精确定位收据，不混用其他版本的候选。
async fn find_upgrade_receipt(
    db: &Database,
    identity: &PreparedCommandIdentity,
    executor: &mut dyn Executor,
) -> Result<Option<ApprovalCommandReceipt>> {
    db.bpm_workflow()
        .find_command_receipt(
            identity.current().command_kind(),
            identity.current().scope().as_str(),
            identity.idempotency_key(),
            executor,
        )
        .await
        .map_err(Into::into)
}

// 升级命令同载荷命中收据时，只从对应不可变动作重建结果，并核对动作与升级事实，不按现绑定猜测旧响应。
async fn replay_upgrade_result(
    db: &Database,
    command: &UpgradeUnsubmittedDefinitionCommand,
    actor: &AuditActor,
    reason: &str,
    receipt: &ApprovalCommandReceipt,
    executor: &mut dyn Executor,
) -> Result<UpgradeBindingResultView> {
    let action = db
        .workflow_actions()
        .find_by_id(&receipt.result_ref, executor)
        .await?
        .ok_or_else(payload_conflict_error)?;
    upgrade_result_from_action(command, actor, reason, receipt, &action, UpgradeBindingOutcome::Replay)
}

/// Fresh 升级写库所需的命令、授权事实与操作人。
///
/// # 用途
/// 打包 [`apply_fresh_upgrade`] 的非基础设施参数。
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
/// 调用方须已完成收据分支判定与业务对象版本门禁。
struct ApplyFreshUpgradeInput<'a> {
    /// 已规范化的升级命令。
    command: &'a UpgradeUnsubmittedDefinitionCommand,
    /// 审计操作人。
    actor: &'a AuditActor,
    /// 已规范化升级原因。
    reason: &'a str,
    /// 升级主体强业务事实。
    facts: &'a ApprovalUpgradeSubjectFacts,
    /// 单据审批政策。
    policy: &'a ProcessRequiredApprovalPolicy,
    /// 操作人角色快照。
    actor_role: &'a str,
}

// Fresh 分支完成全部读取与预构造后，以收据作为第一物理写。
// 收据必须作为第一物理写；后续失败随事务整体回滚。
//
// 在唯一事务内校验并写入绑定升级收据、单据、动作与审计。
//
// 升级成功后的绑定结果视图。
//
// 主体不匹配、定义未变更、CAS 冲突或写入失败时返回错误。
//
// `identity`：同一应用注入的共享身份与权限服务；`rbac`：共享 RBAC 服务。
// `input`：命令、主体事实与操作人；`executor`：调用方事务执行器。
async fn apply_fresh_upgrade(
    authorization: &AuthorizationService,
    identity: &SharedRbacService,
    db: &Database,
    rbac: &dyn crate::ports::WorkflowAuthorizationPort,
    audit_port: &dyn crate::ports::WorkflowAuditPort,
    input: ApplyFreshUpgradeInput<'_>,
    executor: &mut dyn Executor,
) -> Result<UpgradeBindingResultView> {
    let ApplyFreshUpgradeInput { command, reason, facts, policy, .. } = input;
    let mut document = load_registered_document(db, &command.document_id, executor).await?;
    ensure_registered_upgrade_subject(&document, facts)?;
    document
        .ensure_unsubmitted_approval_binding_upgrade(command.expected_binding_version, reason)
        .map_err(map_binding_upgrade_error)?;
    let previous = document
        .approval_binding
        .clone()
        .ok_or_else(crate::error::messages::approval::binding_approval_definition_not_bound)?;

    let published = load_published_graph(db, facts.document_type, executor).await?;
    let object = rbac.approval_binding_facts(facts.document_type, &facts.document_id, executor).await?;
    let mut context = facts.binding_context();
    context.order_source = object.order_source;
    context.business_org_unit_id = object.business_org_unit_id;
    context.scope_owner_user_id = Some(object.owner_user_id);
    revalidate_binding_graph(authorization, db, identity, policy, &context, &published, executor).await?;
    ensure_upgrade_changes_definition(&previous, &published)?;

    let action = upgrade_binding_action(&input, &previous, &published)?;
    let action_at = action_timestamp(&action)?;
    document
        .upgrade_unsubmitted_approval_binding(ApprovalBindingUpgradeInput {
            approval_process_definition_id: ApprovalProcessDefinitionId::new(
                published.definition.base.id.clone(),
            ),
            approval_definition_version: published.definition.definition_version,
            expected_binding_version: command.expected_binding_version,
            reason,
            at: action_at,
        })
        .map_err(map_binding_upgrade_error)?;
    ensure_action_matches_upgraded_document(&action, &document)?;

    let (receipt, audit, view) = prepare_upgrade_result(&input, &previous, &action)?;

    db.bpm_workflow()
        .insert_command_receipt(&receipt, executor)
        .await
        .map_err(map_receipt_first_write_error)?;
    db.business_documents().update(&mut document, executor).await?;
    db.workflow_actions().create(&action, executor).await?;
    audit_port.persist(&audit, executor).await?;
    Ok(view)
}

// 升级实际写入前先形成完整收据、安全审计与可交付结果，任何构造失败都不能留下部分写入。
fn prepare_upgrade_result(
    input: &ApplyFreshUpgradeInput<'_>,
    previous: &ApprovalDefinitionBinding,
    action: &WorkflowAction,
) -> Result<(ApprovalCommandReceipt, PreparedWorkflowAudit, UpgradeBindingResultView)> {
    let ApplyFreshUpgradeInput { command, actor, reason, facts, .. } = *input;
    let action_at = action_timestamp(action)?;
    let receipt = ApprovalCommandReceipt::new(
        command.receipt_id.clone(),
        command.identity.current(),
        action.base.id.clone(),
        Timestamp::from_utc(action_at.as_utc()),
    )
    .map_err(map_model_error)?;
    let audit = upgraded_binding_audit(actor, facts, previous, action)?;
    let view =
        upgrade_result_from_action(command, actor, reason, &receipt, action, UpgradeBindingOutcome::Applied)?;
    Ok((receipt, audit, view))
}

// 根据已验旧绑定、目标发布定义及强单据事实形成不可变动作，供写入及原结果回放使用。
fn upgrade_binding_action(
    input: &ApplyFreshUpgradeInput<'_>,
    previous: &ApprovalDefinitionBinding,
    published: &DefinitionGraph,
) -> Result<WorkflowAction> {
    let ApplyFreshUpgradeInput { command, actor, reason, facts, actor_role, .. } = *input;
    let current_definition_id = ApprovalProcessDefinitionId::new(published.definition.base.id.clone());
    let current_binding_version = previous
        .approval_binding_version
        .checked_add(1)
        .ok_or_else(crate::error::messages::approval::approval_binding_overflow)?;
    Ok(WorkflowAction::new_with_approval_binding_context(
        command.action_id.clone(),
        WorkflowActionData {
            document_id: BusinessDocumentId::new(facts.document_id.clone()),
            action_type: WorkflowActionType::ApprovalDefinitionUpgraded,
            from_status: "DRAFT".to_string(),
            to_status: "DRAFT".to_string(),
            actor_id: actor.id().to_string(),
            actor_role: actor_role.to_string(),
            comment: Some(reason.to_string()),
        },
        ApprovalBindingActionContext {
            previous_definition_id: previous.approval_process_definition_id.clone(),
            previous_definition_version: previous.approval_definition_version,
            previous_binding_version: previous.approval_binding_version,
            current_definition_id: current_definition_id.clone(),
            current_definition_version: published.definition.definition_version,
            current_binding_version,
            business_object_version: facts.business_object_version,
        },
    )?)
}

// 注册投影必须与同一事务已读取的强业务事实精确一致。
// 主键、类型一致，且两端都有单号时单号也一致，则无返回值。
//
// 主键、类型不一致，或两端单号都非空且不相等时返回冲突。
//
// `document`：已注册的业务单据；`facts`：同一事务读到的强业务事实。
pub(super) fn ensure_registered_upgrade_subject(
    document: &BusinessDocument,
    facts: &ApprovalUpgradeSubjectFacts,
) -> Result<()> {
    let conflicting_document_no = !document.document_no.is_empty()
        && !facts.document_no.is_empty()
        && document.document_no != facts.document_no;
    if document.base.id != facts.document_id
        || document.document_type != facts.document_type
        || conflicting_document_no
    {
        return Err(crate::error::messages::approval::record_mismatch());
    }
    Ok(())
}

// 已有绑定升级时要求目标是不同 ID 且版本更高的发布定义，不能复用现版本或降级。
fn ensure_upgrade_changes_definition(
    previous: &ApprovalDefinitionBinding,
    published: &DefinitionGraph,
) -> Result<()> {
    if previous.approval_process_definition_id.as_ref() == published.definition.base.id
        || published.definition.definition_version <= previous.approval_definition_version
    {
        return Err(crate::error::messages::approval::publish_approval_workflow_conflict());
    }
    Ok(())
}

// 将不可变动作创建时间解释为绑定与收据使用的同一时点，避免重放重新取当前时间。
fn action_timestamp(action: &WorkflowAction) -> Result<Instant> {
    let secs = i64::try_from(action.base.created_at)
        .map_err(|_| crate::error::messages::approval::time_conversion_unavailable())?;
    Ok(Instant::from_unix_secs(secs))
}

// 持久化前对照不可变升级动作与内存注册绑定，确保新定义身份、版本和绑定事实正好是本次动作。
fn ensure_action_matches_upgraded_document(
    action: &WorkflowAction,
    document: &BusinessDocument,
) -> Result<()> {
    let context = action
        .approval_binding_context
        .as_ref()
        .ok_or_else(crate::error::messages::approval::binding_context_missing)?;
    let binding =
        document.approval_binding.as_ref().ok_or_else(crate::error::messages::approval::binding_failed)?;
    if binding.approval_process_definition_id != context.current_definition_id
        || binding.approval_definition_version != context.current_definition_version
        || binding.approval_binding_version != context.current_binding_version
        || binding.approval_definition_bound_at != action_timestamp(action)?
    {
        return Err(crate::error::messages::approval::binding_mismatch());
    }
    Ok(())
}

// 升级实际写入前准备并校验安全审计，审计构造失败不开始持久化。
fn upgraded_binding_audit(
    actor: &AuditActor,
    facts: &ApprovalUpgradeSubjectFacts,
    previous: &ApprovalDefinitionBinding,
    action: &WorkflowAction,
) -> Result<PreparedWorkflowAudit> {
    let context = action
        .approval_binding_context
        .as_ref()
        .ok_or_else(crate::error::messages::approval::binding_context_missing)?;
    let message = format!(
        "document_type={} business_object_version={} from_definition={} from_version={} to_definition={} to_version={} action_id={}",
        facts.document_type.as_str(),
        facts.business_object_version,
        previous.approval_process_definition_id.as_ref(),
        previous.approval_definition_version,
        context.current_definition_id.as_ref(),
        context.current_definition_version,
        action.base.id,
    );
    PreparedWorkflowAudit::resource_with_message(
        actor.clone(),
        DEFINITION_UPGRADED_AUDIT_ACTION,
        "business_document",
        facts.document_id.clone(),
        Some(message),
    )
}

// 从收据指向的动作严格证明并重建绑定升级结果。
// 收据、动作与上下文全部吻合时返回升级结果视图。
//
// 载荷、版本、动作身份或时间无法证明时返回幂等载荷冲突。
//
// `reason`：已规范化的升级原因；`action`：收据指向的工作流动作。
pub(super) fn upgrade_result_from_action(
    command: &UpgradeUnsubmittedDefinitionCommand,
    actor: &AuditActor,
    reason: &str,
    receipt: &ApprovalCommandReceipt,
    action: &WorkflowAction,
    outcome: UpgradeBindingOutcome,
) -> Result<UpgradeBindingResultView> {
    if !matches!(command.identity.classify(Some(receipt)), ReceiptBranch::SamePayload(_)) {
        return Err(payload_conflict_error());
    }

    let expected_current_binding_version =
        command.expected_binding_version.checked_add(1).ok_or_else(payload_conflict_error)?;
    let Some(context) = action.approval_binding_context.as_ref() else {
        return Err(payload_conflict_error());
    };

    let immutable_metadata = immutable_upgrade_metadata(receipt, action);
    let exact_action = !action.base.id.trim().is_empty()
        && receipt.result_ref == action.base.id
        && action.document_id.as_ref() == command.document_id
        && action.action_type == WorkflowActionType::ApprovalDefinitionUpgraded
        && action.from_status == "DRAFT"
        && action.to_status == "DRAFT"
        && action.actor_id == actor.id()
        && !action.actor_role.trim().is_empty()
        && action.comment.as_deref() == Some(reason)
        && action.approval_context.is_none();
    let exact_context = context.business_object_version == command.expected_business_object_version
        && context.business_object_version > 0
        && context.previous_binding_version == command.expected_binding_version
        && context.current_binding_version == expected_current_binding_version
        && context.previous_binding_version > 0
        && context.previous_definition_version > 0
        && context.current_definition_version > context.previous_definition_version
        && !context.previous_definition_id.as_ref().trim().is_empty()
        && !context.current_definition_id.as_ref().trim().is_empty()
        && context.previous_definition_id != context.current_definition_id;
    if !immutable_metadata || !exact_action || !exact_context {
        return Err(payload_conflict_error());
    }

    Ok(UpgradeBindingResultView {
        document_type: command.document_type,
        document_id: command.document_id.clone(),
        original_business_object_version: context.business_object_version.to_string(),
        new_binding: UpgradeBindingView {
            approval_process_definition_id: context.current_definition_id.to_string(),
            approval_definition_version: context.current_definition_version,
            approval_binding_version: context.current_binding_version.to_string(),
            approval_definition_bound_at: action_timestamp(action).map_err(|_| payload_conflict_error())?,
        },
        action_id: action.base.id.clone(),
        outcome,
    })
}

// 回放绑定升级时必须同时证明同一首版不可变动作和对应收据，才可重建原结果。
fn immutable_upgrade_metadata(receipt: &ApprovalCommandReceipt, action: &WorkflowAction) -> bool {
    action.base.version == 1
        && action.base.deleted_at == 0
        && action.base.created_at == action.base.updated_at
        && receipt.base.version == 1
        && receipt.base.deleted_at == 0
        && receipt.base.created_at == receipt.base.updated_at
        && receipt.base.created_at == action.base.created_at
}

// 将 ERP 单据绑定升级错误映射为稳定的 Service 错误语义。
// 已提交、已启动与双 CAS 失败必须保持冲突语义，缺失绑定和空原因保持校验语义。
//
// 返回保持验证错误、冲突错误与实体不变量分类的 Service 错误。
//
// 本方法只执行错误分类转换。
//
// `error`：实体层返回的升级失败原因。
fn map_binding_upgrade_error(error: ApprovalBindingUpgradeError) -> Error {
    match error {
        ApprovalBindingUpgradeError::MissingBinding => {
            crate::error::messages::approval::approval_workflow_invalid()
        },
        ApprovalBindingUpgradeError::Formalized => {
            crate::error::messages::approval::submission_update_already_submitted()
        },
        ApprovalBindingUpgradeError::ApprovalStarted => {
            crate::error::messages::approval::approval_update_disallowed()
        },
        ApprovalBindingUpgradeError::VersionConflict => crate::error::concurrent_modification(),
        ApprovalBindingUpgradeError::EmptyReason => crate::error::messages::approval::update_reason_invalid(),
        ApprovalBindingUpgradeError::BindingInvariant(error) => Error::Logic(error),
    }
}

// 映射 BPM 模型错误。
// 字段或迁移非法时保留原文；其余变体也转为校验错误。
pub(super) fn map_model_error(error: ModelError) -> Error {
    match error {
        ModelError::InvalidField(message) | ModelError::InvalidTransition(message) => {
            Error::ValidationError(message.to_string())
        },
        other => Error::ValidationError(other.to_string()),
    }
}
