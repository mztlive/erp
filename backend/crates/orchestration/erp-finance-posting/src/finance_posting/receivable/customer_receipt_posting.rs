//! 客户回款过账与创建持久化：审批运行时持有的事务内过账/撤回与创建绑定写入。

use application_core::{AuditActor, CommandReceipt};
use bpm::engine::DefinitionGraph;
use bpm::model::{ApprovalCommandReceipt, SubjectRef};
use erp_approval_runtime::approver_directory::resolve_start_approvers;
use erp_audit::execution::persist_log;
use erp_audit::{AuditActorLogs, BusinessEventContext};
use erp_core::common::time::Instant;
use erp_core::ids::{CustomerReceiptId, SalesOrderId};
use erp_finance::entity::receivable::{CustomerReceipt, CustomerReceiptData, CustomerReceiptStatus};
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_finance::service::receivable::customer_receipt_commit::PreparedCustomerReceiptCommit;
use erp_finance::service::receivable::mapping::ensure_expected_version;
use erp_finance::service::receivable::receipt_capacity::release_receipt;
use erp_identity::AccessTarget;
use erp_permissions::receivable;
use erp_read_finance::finance::dto::CustomerReceiptView;
use erp_read_sales::sales_money_progress::SalesMoneyProgressReader;
use erp_sales::service::sales_order::progress::update_sales_order_money_progress;
use erp_workflow::DocumentRegistryExt;
use erp_workflow::entity::approval_integration::ApprovalSubjectSnapshotPayload;
use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use erp_workflow::entity::document_registry::{BusinessDocument, DocumentType};
use erp_workflow::service::approval::binding::{BindPublishedDefinitionCommand, attach_published_binding};
use erp_workflow::service::approval::business_adapter::BindingRevalidationContext;
use erp_workflow::service::approval::execution::prepare_start;
use erp_workflow::service::document_registry::{find_approval_binding, new_registered_document};
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::adapter::{
    build_customer_receipt_snapshot, customer_receipt_object_readable, customer_receipt_responsible_org_id,
    customer_receipt_subject_ref, ensure_final_approve_posting, execute_customer_receipt_domain_action,
    require_frozen_binding, start_customer_receipt_approval,
};
use super::customer_receipt::{ReceiptCommitRecovery, receipt_command_result};
use super::customer_receipt_command::{
    MongoReceiptCommandWrites, persist_receipt_command_success, receipt_command_context,
    replay_receipt_command,
};
use super::start_approval::{
    CustomerReceiptStartPersistInput, DocumentStartInput, build_document_start_input,
    load_bound_definition_graph_with_executor, load_start_receipt_with_executor,
    persist_customer_receipt_start_apply,
};
use crate::{FinancePostingPorts, Result};

/// 提交事务的已捆绑输入：待提交候选、冻结分配与幂等身份。
pub(super) struct CommitTransactionRequest {
    pub(super) resubmission_reason: Option<String>,
    /// 新建候选或已有草稿身份。
    pub(super) pending: PendingCustomerReceiptCommit,
    /// 冻结核销分配。
    pub(super) allocations: Vec<erp_finance::entity::receivable::PendingReceiptAllocation>,
    /// 幂等键。
    pub(super) idempotency_key: String,
    /// 适配器登记的责任角色。
    pub(super) owner_role: &'static str,
    /// 提交人。
    pub(super) actor: AuditActor,
    /// 提交幂等收据。
    pub(super) command_receipt: CommandReceipt,
}

// 在唯一事务内落盘回款（或读取草稿）并执行启动装配与命令审计。
//
// `request` 为待提交候选、分配与幂等身份。返回在原事务重验提交资格并装配的回款视图。新建冲突、草稿缺失、装配或写入失败时返回错误。
pub(super) async fn run_commit_transaction(
    db: &Database,
    rbac: &FinancePostingPorts,
    request: CommitTransactionRequest,
) -> Result<CustomerReceiptView> {
    let db = db.clone();
    let rbac = rbac.clone();
    let client = db.client().clone();
    client
        .with_transaction(move |executor| {
            Box::pin(async move { commit_receipt_snapshot(&db, &rbac, request, executor).await })
        })
        .await
}

// 首次提交和幂等重放在同一快照完成，回包前重新取得提交资格。
async fn commit_receipt_snapshot(
    db: &Database,
    rbac: &FinancePostingPorts,
    request: CommitTransactionRequest,
    executor: &mut dyn Executor,
) -> Result<CustomerReceiptView> {
    let replay = ReceiptCommitRecovery { db, authorization: &rbac.authorization, actor: &request.actor };
    if let Some(view) = replay_receipt_command(&replay, &request.command_receipt, None, executor).await? {
        return Ok(view);
    }

    let actor = request.actor.clone();
    let receipt = persist_receipt_commit(db, rbac, request, executor).await?;

    receipt_command_result(
        db,
        &rbac.authorization,
        &actor,
        &receipt.base.id,
        &receivable::CUSTOMER_RECEIPT_SUBMIT,
        AccessTarget::record(&receipt.base.id)?,
        executor,
    )
    .await
}

// 仅首次提交准备候选并落盘启动事实，重放不进入该步骤。
async fn persist_receipt_commit(
    db: &Database,
    rbac: &FinancePostingPorts,
    request: CommitTransactionRequest,
    executor: &mut dyn Executor,
) -> Result<CustomerReceipt> {
    let context = receipt_command_context(&request.command_receipt, &request.actor)?;
    let (receipt, binding) = load_commit_receipt(db, rbac, request.pending, &request.actor, executor).await?;
    persist_loaded_commit_start(
        db,
        rbac,
        LoadedCommitStart {
            resubmission_reason: request.resubmission_reason,
            receipt,
            binding,
            allocations: request.allocations,
            idempotency_key: request.idempotency_key,
            owner_role: request.owner_role,
            actor: request.actor,
        },
        &request.command_receipt,
        &context,
        executor,
    )
    .await
}

/// 客户回款最终通过时，在审批原事务写回款核销、应收进度和成功审计，再刷新涉及的销售单回款进度。
/// 回款或应收分录缺失、主体或核销额度不符、任一步写入失败时返回错误；已冲正的回款不得再核销。
pub async fn post_customer_receipt_apply(
    db: &Database,
    receipt_id: &str,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let actor_id = actor.id().to_string();
    let mut receipt = db
        .customer_receipts()
        .find_by_id(receipt_id, executor)
        .await?
        .ok_or_else(crate::errors::messages::finance_posting::load_customer_receipt_customer_not_found)?;
    if receipt.status == CustomerReceiptStatus::Reversed {
        return Err(crate::errors::messages::finance_posting::write_off_disallowed());
    }
    ensure_final_approve_posting(&receipt)?;

    execute_customer_receipt_domain_action(
        &mut receipt,
        erp_workflow::service::approval::policy::ApprovalDomainAction::CustomerReceiptPost,
    )?;
    let mut sales_order_ids =
        erp_finance::service::receivable::customer_receipt_posting::settle_customer_receipt(
            db,
            &mut receipt,
            &actor_id,
            executor,
        )
        .await?;

    let audit =
        actor.clone().resource_log("customer_receipt.post", "customer_receipt", receipt.base.id.clone())?;
    persist_log(db, &audit, executor).await?;

    sales_order_ids.sort();
    sales_order_ids.dedup();
    for sales_order_id in sales_order_ids {
        update_sales_order_money_progress(
            db,
            &SalesMoneyProgressReader::new(db.clone()),
            executor,
            &SalesOrderId::new(sales_order_id),
            actor_id.clone(),
            None,
        )
        .await?;
    }
    Ok(())
}

/// 审批运行时处理回款撤回时，复用当前事务检查回款和撤回动作、恢复草稿并写审计。
/// 回款缺失、动作或状态不符、保存或审计失败时返回错误。
pub async fn cancel_customer_receipt_approval_apply(
    db: &Database,
    receipt_id: &str,
    action: erp_workflow::service::approval::policy::ApprovalDomainAction,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut receipt = db
        .customer_receipts()
        .find_by_id(receipt_id, executor)
        .await?
        .ok_or_else(crate::errors::messages::finance_posting::load_customer_receipt_customer_not_found)?;
    execute_customer_receipt_domain_action(&mut receipt, action)?;
    db.customer_receipts().update(&mut receipt, executor).await?;

    let audit = actor.clone().resource_log(
        "customer_receipt.cancel_approval",
        "customer_receipt",
        receipt_id.to_string(),
    )?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

/// 在审批事务内终态驳回回款，保留内容并释放审批占用。
///
/// `receipt_id` 为当前回款 ID；`expected_subject_version` 为当前被决定的审批实例主题版本；`actor` 为已授权的审批人；`executor`
/// 为审批运行时使用的同一事务。状态及审计成功写入时返回空结果。单据不存在、状态无效或任一写入失败时整笔事务回滚。
pub async fn reject_customer_receipt_approval_apply(
    db: &Database,
    receipt_id: &str,
    expected_subject_version: u32,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut receipt = db
        .customer_receipts()
        .find_by_id(receipt_id, executor)
        .await?
        .ok_or_else(crate::errors::messages::finance_posting::load_customer_receipt_customer_not_found)?;
    if receipt.approval_subject_version != expected_subject_version {
        return Err(crate::errors::messages::finance_posting::approval_revision_changed());
    }

    receipt.reject_approval()?;
    release_receipt(db, &receipt, executor).await?;
    db.customer_receipts().update(&mut receipt, executor).await?;

    let audit =
        actor.clone().resource_log("customer_receipt.reject", "customer_receipt", receipt_id.to_owned())?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

// 在创建事务内写入回款单、绑定发布定义并登记单据。
//
// 绑定失败必须回滚业务实体，不得留下以后补流程的单据。
//
// `receipt` 为新建回款候选；`actor` 为提交人。回款单、绑定、审计及结果视图在同一事务完成后返回。
//
// 责任组织无效、单据或审计构造失败、无发布定义、人员重验失败或事务写入失败时返回错误。
pub(super) async fn persist_created_customer_receipt(
    db: &Database,
    rbac: &FinancePostingPorts,
    receipt: CustomerReceipt,
    actor: AuditActor,
) -> Result<CustomerReceiptView> {
    let organization_id = customer_receipt_responsible_org_id(&receipt)?;
    let bind_command = BindPublishedDefinitionCommand {
        document_type: DocumentType::CustomerReceipt,
        business_object_id: receipt.base.id.clone(),
        business_object_version: receipt.base.version,
        context: BindingRevalidationContext::new(organization_id, actor.id().to_string()),
    };
    let document =
        new_registered_document(&receipt.base.id, DocumentType::CustomerReceipt, receipt.receipt_no.clone())
            .map_err(crate::Error::from)?;
    let audit =
        actor.clone().resource_log("customer_receipt.create", "customer_receipt", receipt.base.id.clone())?;

    let db = db.clone();
    let rbac = rbac.clone();
    let client = db.client().clone();
    client
        .with_transaction(move |executor| {
            Box::pin(async move {
                rbac.authorization
                    .require(&actor, &receivable::CUSTOMER_RECEIPT_CREATE, AccessTarget::Operation, executor)
                    .await?;

                persist_bound_customer_receipt_document(
                    &db,
                    &rbac,
                    document,
                    &bind_command,
                    &actor,
                    executor,
                )
                .await?;
                db.customer_receipts().create(&receipt, executor).await?;
                persist_log(&db, &audit, executor).await?;

                receipt_command_result(
                    &db,
                    &rbac.authorization,
                    &actor,
                    &receipt.base.id,
                    &receivable::CUSTOMER_RECEIPT_CREATE,
                    AccessTarget::Operation,
                    executor,
                )
                .await
            })
        })
        .await
}

// 查询发布定义、写入绑定并持久化注册行。
//
// `document` 为待登记单据；`bind_command` 为绑定命令；`actor` 为提交人；沿用调用方的执行器。返回已冻结的审批定义绑定。
//
// 无发布定义或绑定失败时返回错误。
pub(super) async fn persist_bound_customer_receipt_document(
    db: &Database,
    rbac: &FinancePostingPorts,
    mut document: BusinessDocument,
    bind_command: &BindPublishedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<ApprovalDefinitionBinding> {
    let _ = customer_receipt_object_readable(
        &bind_command.context.organization_id,
        &bind_command.context.creator_id,
    )?;
    let binding = rbac.runtime.bind_document(db, bind_command, actor, executor).await?;
    let binding = binding.ok_or_else(crate::errors::messages::finance_posting::customer_binding_required)?;
    attach_published_binding(&mut document, binding.clone())?;
    db.business_documents().create(&document, executor).await?;
    Ok(binding)
}

/// 待提交的回款候选：新建候选或已有草稿身份。
///
/// 新建与已有分支经此收敛为统一四元组；事务闭包只做顺序写入与审计。
pub(super) struct PendingCustomerReceiptCommit {
    /// 新建回款候选；`None` 表示提交已有草稿。
    new_receipt: Option<CustomerReceipt>,
    /// 已有草稿主键；新建时为 `None`。
    requested_id: Option<String>,
    /// 已有草稿期望版本；新建时为 `None`。
    expected_version: Option<u64>,
    /// 冻结核销分配。
    pub(super) allocations: Vec<erp_finance::entity::receivable::PendingReceiptAllocation>,
}

// 由已校验命令构造新建候选或已有草稿身份。
//
// `prepared` 为已校验的提交命令；`actor_id` 为提交人。返回新建候选或已有草稿身份与冻结分配。新建候选构造或分配校验失败时返回错误。
pub(super) fn prepare_customer_receipt_commit_candidate(
    prepared: PreparedCustomerReceiptCommit,
    actor_id: &str,
) -> Result<PendingCustomerReceiptCommit> {
    match prepared {
        PreparedCustomerReceiptCommit::New { receipt, allocations } => {
            receipt.validate()?;
            let candidate = CustomerReceipt::new(
                CustomerReceiptId::new(next_id()),
                CustomerReceiptData {
                    receipt_no: receipt.receipt_no,
                    counterparty_party_id: receipt.counterparty_party_id,
                    customer_id: receipt.customer_id,
                    received_at: receipt.received_at,
                    amount: receipt.amount,
                    bank_reference: receipt.bank_reference,
                },
                actor_id,
            )?;
            Ok(PendingCustomerReceiptCommit {
                new_receipt: Some(candidate),
                requested_id: None,
                expected_version: None,
                allocations,
            })
        },
        PreparedCustomerReceiptCommit::Existing { receipt_id, expected_version, allocations } => {
            Ok(PendingCustomerReceiptCommit {
                new_receipt: None,
                requested_id: Some(receipt_id),
                expected_version: Some(expected_version),
                allocations,
            })
        },
    }
}

// 在调用方事务内落盘新建回款的注册行、绑定与实体；主命令统一记录成功事件。
//
// `candidate` 为新建回款候选；`actor` 为提交人。返回已落盘回款与冻结绑定。回款单号重复、绑定失败或写入失败时返回错误。
pub(super) async fn create_new_commit_records(
    db: &Database,
    rbac: &FinancePostingPorts,
    candidate: CustomerReceipt,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<(CustomerReceipt, ApprovalDefinitionBinding)> {
    if db.customer_receipts().find_by_receipt_no(&candidate.receipt_no, executor).await?.is_some() {
        return Err(crate::errors::messages::finance_posting::order_no_duplicate());
    }

    let organization_id = customer_receipt_responsible_org_id(&candidate)?;
    let bind_command = BindPublishedDefinitionCommand {
        document_type: DocumentType::CustomerReceipt,
        business_object_id: candidate.base.id.clone(),
        business_object_version: candidate.base.version,
        context: BindingRevalidationContext::new(organization_id, actor.id().to_string()),
    };
    let document = new_registered_document(
        &candidate.base.id,
        DocumentType::CustomerReceipt,
        candidate.receipt_no.clone(),
    )
    .map_err(crate::Error::from)?;

    let binding =
        persist_bound_customer_receipt_document(db, rbac, document, &bind_command, actor, executor).await?;
    db.customer_receipts().create(&candidate, executor).await?;
    Ok((candidate, binding))
}

// 在调用方事务内读取已有草稿并校验期望版本与审批绑定。
//
// `receipt_id` 为已有草稿主键；`expected_version` 为调用方期望版本。返回已有回款与冻结绑定。
//
// 草稿不存在、版本不一致或缺少审批绑定时返回错误。
async fn load_existing_commit_records(
    db: &Database,
    receipt_id: &str,
    expected_version: u64,
    executor: &mut dyn Executor,
) -> Result<(CustomerReceipt, ApprovalDefinitionBinding)> {
    let receipt = db
        .customer_receipts()
        .find_by_id(receipt_id, executor)
        .await?
        .ok_or_else(crate::errors::messages::finance_posting::load_customer_receipt_customer_not_found)?;
    ensure_expected_version(receipt.base.version, expected_version)?;

    let binding = find_approval_binding(db, receipt_id, executor)
        .await?
        .ok_or_else(crate::errors::messages::finance_posting::customer_approval_workflow_conflict)?;
    Ok((receipt, binding))
}

/// 提交启动事务的已加载输入：回款、冻结绑定与冻结分配。
pub(super) struct LoadedCommitStart {
    pub(super) resubmission_reason: Option<String>,
    /// 已落盘或已校验的回款实体。
    pub(super) receipt: CustomerReceipt,
    /// 创建时冻结的定义绑定。
    pub(super) binding: ApprovalDefinitionBinding,
    /// 冻结核销分配。
    pub(super) allocations: Vec<erp_finance::entity::receivable::PendingReceiptAllocation>,
    /// 幂等键。
    pub(super) idempotency_key: String,
    /// 适配器登记的责任角色。
    pub(super) owner_role: &'static str,
    /// 提交人。
    pub(super) actor: AuditActor,
}

// 在调用方事务内落盘新建回款或读取已有草稿，收敛为统一二元组。
//
// `pending` 为待提交的新建候选或已有草稿身份；`actor` 为提交人。返回回款实体与冻结绑定。新建冲突、草稿缺失或版本不一致时返回错误。
pub(super) async fn load_commit_receipt(
    db: &Database,
    rbac: &FinancePostingPorts,
    pending: PendingCustomerReceiptCommit,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<(CustomerReceipt, ApprovalDefinitionBinding)> {
    let PendingCustomerReceiptCommit { new_receipt, requested_id, expected_version, .. } = pending;
    match new_receipt {
        Some(candidate) => create_new_commit_records(db, rbac, candidate, actor, executor).await,
        None => {
            let receipt_id = requested_id
                .as_deref()
                .ok_or_else(crate::errors::messages::finance_posting::submission_draft_missing)?;
            let version = expected_version
                .ok_or_else(crate::errors::messages::finance_posting::submission_draft_revision_missing)?;
            let (receipt, binding) = load_existing_commit_records(db, receipt_id, version, executor).await?;

            super::receipt_access::require_receipt_owner(&rbac.authorization, actor, receipt_id, executor)
                .await?;
            receipt.ensure_draft_editable()?;
            Ok((receipt, binding))
        },
    }
}

// 在调用方事务内执行启动装配、运行事实持久化与命令审计。
//
// `request` 为已加载的回款、绑定、分配与身份；`context` 为业务写入前已校验的命令事件上下文。返回进入审批后的回款实体。
//
// 快照、定义图、启动装配或写入失败时返回错误。
pub(super) async fn persist_loaded_commit_start(
    db: &Database,
    rbac: &FinancePostingPorts,
    mut request: LoadedCommitStart,
    command_receipt: &CommandReceipt,
    context: &BusinessEventContext,
    executor: &mut dyn Executor,
) -> Result<CustomerReceipt> {
    let binding = require_frozen_binding(Some(&request.binding))?.clone();
    start_customer_receipt_approval(&mut request.receipt, request.allocations)?;

    let id = request.receipt.base.id.clone();
    let now = Instant::now();
    let (snapshot, organization_id) = receipt_start_metadata(&request.receipt, &request.actor, now)?;
    let (graph, subject, existing_receipt) = load_receipt_start_graph(
        db,
        rbac,
        &binding,
        &request.receipt,
        &request.actor,
        &request.idempotency_key,
        executor,
    )
    .await?;

    let prepared = prepare_start(build_document_start_input(DocumentStartInput {
        resubmission_reason: request.resubmission_reason.as_deref(),
        document_type: DocumentType::CustomerReceipt,
        graph,
        binding: &binding,
        subject,
        subject_version: request.receipt.approval_subject_version,
        actor_id: request.actor.id(),
        organization_id: &organization_id,
        idempotency_key: &request.idempotency_key,
        receipt: existing_receipt,
        now,
    })?)?;

    let committed = persist_customer_receipt_start_apply(
        db,
        rbac,
        CustomerReceiptStartPersistInput {
            resubmission_reason: request.resubmission_reason,
            receipt: request.receipt,
            actor: request.actor.clone(),
            id,
            snapshot_payload: snapshot,
            prepared,
            owner_role: request.owner_role,
            organization_id,
            now,
        },
        executor,
    )
    .await?;

    let writes = MongoReceiptCommandWrites { db };
    persist_receipt_command_success(&writes, command_receipt, context, &committed, executor).await?;
    Ok(committed)
}

// 在原事务读取冻结定义及启动回执，并解析本次提交的正式审批人员。
async fn load_receipt_start_graph(
    db: &Database,
    rbac: &FinancePostingPorts,
    binding: &ApprovalDefinitionBinding,
    receipt: &CustomerReceipt,
    actor: &AuditActor,
    idempotency_key: &str,
    executor: &mut dyn Executor,
) -> Result<(DefinitionGraph, SubjectRef, Option<ApprovalCommandReceipt>)> {
    let subject = customer_receipt_subject_ref(&receipt.base.id)?;
    let graph = load_bound_definition_graph_with_executor(db, binding, executor).await?;
    let existing = load_start_receipt_with_executor(
        db,
        &subject,
        receipt.approval_subject_version,
        idempotency_key,
        executor,
    )
    .await?;

    let graph =
        resolve_start_approvers(db, &rbac.authorization, graph, actor.id(), existing.as_ref(), executor)
            .await?;
    Ok((graph, subject, existing))
}

// 按原顺序准备提交快照、责任组织和对象可读资格。
fn receipt_start_metadata(
    receipt: &CustomerReceipt,
    actor: &AuditActor,
    now: Instant,
) -> Result<(ApprovalSubjectSnapshotPayload, String)> {
    let snapshot = build_customer_receipt_snapshot(receipt, actor.id(), now)?;
    let organization_id = customer_receipt_responsible_org_id(receipt)?;
    let _ = customer_receipt_object_readable(&organization_id, actor.id())?;
    Ok((snapshot, organization_id))
}

// 由绑定与快照装配分发路径的统一启动输入。
//
// `rbac` 为调用方共享身份与审批能力；`binding` 为创建时冻结的定义绑定；`subject_version` 为冻结提交版本；`organization_id` 为责任组织；`actor_id`
// 为提交人；使用调用方提供的幂等键。返回可交给统一 `prepare_start` 的启动编排输入装配后的待执行。定义图、收据读取或输入装配失败时返回错误。
#[allow(clippy::too_many_arguments)]
pub(super) async fn prepare_dispatch_start(
    db: &Database,
    rbac: &FinancePostingPorts,
    binding: &ApprovalDefinitionBinding,
    subject: &bpm::SubjectRef,
    subject_version: u32,
    organization_id: &str,
    actor_id: &str,
    idempotency_key: &str,
    resubmission_reason: Option<&str>,
    now: Instant,
    executor: &mut dyn Executor,
) -> Result<erp_workflow::service::approval::execution::PreparedExecution> {
    let graph = load_bound_definition_graph_with_executor(db, binding, executor).await?;
    let existing_receipt =
        load_start_receipt_with_executor(db, subject, subject_version, idempotency_key, executor).await?;
    let graph = resolve_start_approvers(
        db,
        &rbac.authorization,
        graph,
        actor_id,
        existing_receipt.as_ref(),
        executor,
    )
    .await?;

    let start_input = build_document_start_input(DocumentStartInput {
        resubmission_reason,
        document_type: DocumentType::CustomerReceipt,
        graph,
        binding,
        subject: subject.clone(),
        subject_version,
        actor_id,
        organization_id,
        idempotency_key,
        receipt: existing_receipt,
        now,
    })?;
    Ok(prepare_start(start_input)?)
}
