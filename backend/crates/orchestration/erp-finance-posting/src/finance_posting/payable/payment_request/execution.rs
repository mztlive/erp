//! 只有已批准申请专属任务可执行付款，逐应付授权不可移用。
use std::collections::BTreeMap;

use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::time::Instant;
use erp_core::ids::{PayableAccountId, WorkItemId};
use erp_finance::entity::payable::{
    PayableAccount, PayableEntry, PaymentRequestAllocation, PendingPaymentAllocation, SupplierPayment,
};
use erp_finance::repository::PurchasePaymentRequestSnapshotExt;
use erp_identity::AccessControlExt;
use erp_read_workbench::work_item_links;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::{
    FinanceResponsibilityOperation, SupplierPaymentTaskReason, SupplierPaymentTaskSpec, WorkItem,
    WorkItemStatus, matches_purchase_payment_request_identity, new_approved_purchase_payment_request_task,
    payment_due_at,
};
use id_generator::next_id;

use super::*;
use crate::finance_posting::task_access::{TaskPurpose, require_task};
use crate::{FinancePostingPorts, FinanceTaskPort};

/// 采购付款申请最终审批通过时，在审批原事务中复验来源、授予原逐行额度，
/// 并按供应商财务责任为冻结提交版本派发指定出纳任务。申请人不得审批本人申请；
/// 来源、账户、余额、状态或责任人不合法时拒绝，不单独提交申请、任务或审计。
pub async fn approve(
    db: &Database,
    rbac: &FinancePostingPorts,
    context: &ApprovalActionContext,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let id = context.business_object_id();
    let mut request = load_approval_request(db, context, executor).await?;
    if request.created_by == actor.id() {
        return Err(Error::Forbidden(
            crate::errors::messages::finance_posting::PAYMENT_APPROVAL_DISALLOWED.into(),
        ));
    }
    source::revalidate(db, &request, executor).await?;
    request.approve()?;

    let responsibility = rbac
        .tasks
        .resolve_finance_responsibility(
            FinanceResponsibilityOperation::SupplierPayment,
            &request.supplier_id,
            executor,
        )
        .await?;
    let mut task = new_approved_purchase_payment_request_task(
        WorkItemId::new(next_id()),
        SupplierPaymentTaskSpec {
            account_id: request.base.id.clone(),
            subject_version: request.submission_version.to_string(),
            owner_organization_id: business_org(&request)?.to_owned(),
            owner_user_id: responsibility.owner_user_id,
            reason: SupplierPaymentTaskReason::Initial,
            due_at: payment_due_at(request.data.desired_payment_date)?,
            open_total: request.remaining(),
        },
        &responsibility.responsibility_key,
        &request.base.id,
        &request.request_no,
    )?;
    request.work_item_id = Some(task.base.id.clone());
    task.set_links(
        work_item_links::capture(db, "purchase_payment_request", &request.base.id, executor).await?,
    )?;

    db.work_items().create(&task, executor).await?;
    db.purchase_payment_requests().update(&mut request, executor).await?;

    let audit = actor.clone().resource_log(
        "purchase_payment_request.approve",
        "purchase_payment_request",
        id.to_owned(),
    )?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

pub(crate) struct PaymentRequestExecutionFacts {
    pub accounts: Vec<PayableAccount>,
    pub entries: Vec<PayableEntry>,
}

/// 同一付款命令的精确申请、任务、实际付款与分配事实。
pub(crate) struct PaymentRequestExecutionInput<'a> {
    pub request_id: &'a str,
    pub version: u64,
    pub task_id: &'a WorkItemId,
    pub task_version: u64,
    pub payment: &'a mut SupplierPayment,
    pub allocations: &'a [PendingPaymentAllocation],
    pub actor: &'a AuditActor,
}

// 回读原付款时，在同一查询事务核对申请、付款经办人、原任务和任务对应的冻结申请版本，
// 并校验经办人的当前读取资格。已终止的原任务仍可作为已完成付款的依据；
// 账号或角色失效、任务责任改变、冻结依据缺失或付款关系不符时拒绝交付结果。
pub(crate) async fn authorize_payment_result(
    db: &Database,
    rbac: &FinancePostingPorts,
    request_id: &str,
    task_id: &WorkItemId,
    payment: &SupplierPayment,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    if payment.payment_request_id.as_deref() != Some(request_id) || payment.created_by != actor.id() {
        return Err(Error::Forbidden(
            crate::errors::messages::finance_posting::HANDLER_PAYMENT_DISALLOWED.into(),
        ));
    }

    let task = db.work_items().find_by_id(task_id, executor).await?.ok_or_else(|| {
        Error::NotFound(
            crate::errors::messages::finance_posting::AUTHORIZE_PAYMENT_RESULT_PAYMENT_TASK_NOT_FOUND.into(),
        )
    })?;
    if !matches_payment_result_task(&task, request_id) {
        return Err(Error::Forbidden(
            crate::errors::messages::finance_posting::AUTHORIZE_PAYMENT_RESULT_PAYMENT_TASK_CHANGED.into(),
        ));
    }
    require_task(rbac, actor, &task, TaskPurpose::Payment, executor).await?;

    let version = task.subject_version.parse::<u32>().map_err(|_| {
        Error::ConflictError(crate::errors::messages::finance_posting::PAYMENT_WORK_ITEM_NOT_FOUND.into())
    })?;
    let snapshot = db
        .purchase_payment_request_snapshots()
        .find_for_version(request_id, version, executor)
        .await?
        .ok_or_else(|| {
            Error::ConflictError(
                crate::errors::messages::finance_posting::AUTHORIZE_PAYMENT_RESULT_PAYMENT_NOT_FOUND.into(),
            )
        })?;
    basis::validate_snapshot(payment, &snapshot)
}

pub(super) fn matches_payment_result_task(task: &WorkItem, request_id: &str) -> bool {
    matches_purchase_payment_request_identity(task, request_id)
}

// 登记实际付款前，在原付款事务校验申请和任务的页面版本，重验指定出纳、真实来源、冻结账户和金额范围。
// 按原申请各采购行扣减实际登记金额，返回已在该执行器复验的应付子账和分录。
// 任务未经批准、责任人不符、冻结账户或金额范围变动时拒绝。
pub(crate) async fn record_payment_execution(
    db: &Database,
    rbac: &FinancePostingPorts,
    input: PaymentRequestExecutionInput<'_>,
    executor: &mut dyn Executor,
) -> Result<PaymentRequestExecutionFacts> {
    let PaymentRequestExecutionInput {
        request_id,
        version,
        task_id,
        task_version,
        payment,
        allocations,
        actor,
    } = input;

    let mut request = load(db, request_id, executor).await?;
    ensure_version(&request, version)?;
    let mut task = authorize_task(db, rbac, &request, task_id, task_version, actor, executor).await?;
    source::revalidate(db, &request, executor).await?;

    let snapshot = request.payee_account.as_ref().ok_or_else(|| {
        Error::ConflictError(
            crate::errors::messages::finance_posting::RECORD_PAYMENT_EXECUTION_ACCOUNT_MISSING.into(),
        )
    })?;
    if payment.supplier_id.as_ref() != request.supplier_id
        || payment.payee_bank_account_id.as_ref().map(AsRef::as_ref) != Some(snapshot.account_id.as_str())
    {
        return Err(Error::ConflictError(
            crate::errors::messages::finance_posting::PAYMENT_SUPPLIER_MISMATCH.into(),
        ));
    }

    let ids = request.lines.iter().map(|l| PayableAccountId::new(&l.payable_account_id)).collect::<Vec<_>>();
    let entries = db.payable_entries().find_entries_by_accounts(&ids, executor).await?;
    let request_allocations = allocations_by_account(&entries, allocations)?;
    request.record_payment(&request_allocations)?;
    for allocation in &request_allocations {
        if !db
            .payable_accounts()
            .consume_payment_request(&allocation.payable_account_id, &allocation.amount, actor.id(), executor)
            .await?
        {
            return Err(Error::ConflictError(
                crate::errors::messages::finance_posting::RESERVATION_AMOUNT_CHANGED.into(),
            ));
        }
    }
    let accounts = db.payable_accounts().find_accounts_by_ids(&ids, executor).await?;

    payment.payment_request_id = Some(request.base.id.clone());
    payment.payer_party_id = Some(request.payer_party_id.clone());
    payment.payer_party_name = Some(request.payer_party_name.clone());
    payment.request_allocations = request_allocations;

    task.record_activity(Instant::now())?;
    db.work_items().update(&mut task, executor).await?;
    db.purchase_payment_requests().update(&mut request, executor).await?;

    audit_payment(db, &request.base.id, actor, executor).await?;
    Ok(PaymentRequestExecutionFacts { accounts, entries })
}

async fn audit_payment(
    db: &Database,
    id: &str,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let audit = actor.clone().resource_log(
        "purchase_payment_request.pay",
        "purchase_payment_request",
        id.to_owned(),
    )?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

// 读取当前申请指定的付款任务并证明其正式办理资格。
//
// db、rbac、executor 为原事务能力；request、task_id、version、actor 为当前命令事实。
//
// 返回已校验申请关联、版本、责任人和工作流资格的任务。任务不存在、申请关联或资格失效及读取失败时拒绝。
pub(super) async fn authorize_task(
    db: &Database,
    rbac: &FinancePostingPorts,
    request: &PurchasePaymentRequest,
    task_id: &WorkItemId,
    version: u64,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<WorkItem> {
    let task = db.work_items().find_by_id(task_id, executor).await?.ok_or_else(|| {
        Error::NotFound(
            crate::errors::messages::finance_posting::AUTHORIZE_TASK_PAYMENT_TASK_NOT_FOUND.into(),
        )
    })?;
    authorize_loaded_task(rbac.tasks.as_ref(), request, &task, version, actor, executor).await?;
    require_task(rbac, actor, &task, TaskPurpose::Payment, executor).await?;
    Ok(task)
}

// 复用调用方已读取的精确付款任务，在原执行器中重验正式办理资格。
//
// tasks、request、task 为原能力与已读事实，version、actor 为当前命令身份，executor 为原事务。
//
// 任务、申请、责任人和正式工作流资格均有效时成功。任务版本、申请关联或状态失效、责任人不符及资格读取失败时拒绝。
pub(super) async fn authorize_loaded_task(
    tasks: &dyn FinanceTaskPort,
    request: &PurchasePaymentRequest,
    task: &WorkItem,
    version: u64,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    if task.base.version != version {
        return Err(Error::ConflictError(
            crate::errors::messages::finance_posting::PAYMENT_TASK_CHANGED.into(),
        ));
    }
    if !matches_purchase_payment_request_identity(task, &request.base.id)
        || request.work_item_id.as_deref() != Some(task.base.id.as_str())
        || task.subject_version != request.submission_version.to_string()
        || task.status != WorkItemStatus::Open
        || !matches!(
            request.status,
            PurchasePaymentRequestStatus::Approved | PurchasePaymentRequestStatus::PartiallyPaid
        )
    {
        return Err(Error::ConflictError(
            crate::errors::messages::finance_posting::TASK_PAYMENT_CONFLICT.into(),
        ));
    }

    tasks.ensure_domain_decision_access(actor, task, executor).await?;
    Ok(())
}

fn allocations_by_account(
    entries: &[PayableEntry],
    allocations: &[PendingPaymentAllocation],
) -> Result<Vec<PaymentRequestAllocation>> {
    let mut amounts = BTreeMap::<String, Amount>::new();
    for allocation in allocations {
        let entry =
            entries.iter().find(|e| e.base.id == allocation.payable_entry_id.as_ref()).ok_or_else(|| {
                Error::ConflictError(
                    crate::errors::messages::finance_posting::PAYMENT_PROCUREMENT_CONFLICT.into(),
                )
            })?;
        let total = amounts.entry(entry.payable_account_id.to_string()).or_insert(Amount::zero());
        *total = Amount::try_from(
            total.to_decimal().checked_add(allocation.allocated_amount.to_decimal()).ok_or_else(|| {
                Error::Logic(crate::errors::messages::finance_posting::PAYMENT_HANDLE_OUT_OF_RANGE.into())
            })?,
        )?;
    }

    Ok(amounts
        .into_iter()
        .map(|(payable_account_id, amount)| PaymentRequestAllocation { payable_account_id, amount })
        .collect())
}

/// 按申请剩余待付金额与状态同步出纳执行任务；若因退回押金导致已完毕/已关闭任务重新产生待付余额，则重新打开任务。
pub async fn sync_or_reopen_task(
    db: &Database,
    rbac: &FinancePostingPorts,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut request = load(db, id, executor).await?;
    let should_reopen = if let Some(task_id) = request.work_item_id.as_ref()
        && let Some(task) = db.work_items().find_by_id(task_id, executor).await?
    {
        needs_task_reopen(request.status, request.remaining(), task.status)
    } else {
        request.remaining() > Amount::zero()
            && matches!(
                request.status,
                PurchasePaymentRequestStatus::Approved | PurchasePaymentRequestStatus::PartiallyPaid
            )
    };
    if should_reopen {
        return reopen_task(db, rbac, &mut request, executor).await;
    }
    sync_task(db, id, executor).await
}

fn needs_task_reopen(
    status: PurchasePaymentRequestStatus,
    remaining: Amount,
    task_status: WorkItemStatus,
) -> bool {
    remaining > Amount::zero()
        && matches!(
            status,
            PurchasePaymentRequestStatus::Approved | PurchasePaymentRequestStatus::PartiallyPaid
        )
        && task_status != WorkItemStatus::Open
}

/// 同步原批准付款申请的指定执行任务，不创建或重放付款。
///
/// `db` 为原付款申请与工作项数据库；`id` 为已持久化的原申请身份；`executor` 为调用方资金调查或执行事务的同一执行器。
///
/// 原任务的剩余金额摘要或完成状态更新成功时返回。申请或任务不存在、版本竞争或持久化失败时返回原错误。
pub async fn sync_task(db: &Database, id: &str, executor: &mut dyn Executor) -> Result<()> {
    let request = load(db, id, executor).await?;
    let task_id = request.work_item_id.as_ref().ok_or_else(|| {
        Error::ConflictError(
            crate::errors::messages::finance_posting::SYNC_TASK_PAYMENT_TASK_NOT_FOUND.into(),
        )
    })?;
    let mut task = db.work_items().find_by_id(task_id, executor).await?.ok_or_else(|| {
        Error::NotFound(
            crate::errors::messages::finance_posting::AUTHORIZE_TASK_PAYMENT_TASK_NOT_FOUND.into(),
        )
    })?;
    if task.status != WorkItemStatus::Open {
        return Ok(());
    }

    if request.remaining() == Amount::zero() {
        task.complete_when_payment_request_paid(Instant::now())?;
    } else {
        task.update_impact_summary(Some(format!(
            "申请 {} · 待付款 {} 元",
            request.request_no,
            request.remaining()
        )))?;
    }
    task.subject_version = request.submission_version.to_string();
    db.work_items().update(&mut task, executor).await?;
    Ok(())
}

/// 付款冲正后仅在原批准申请尚未关闭时恢复占用与执行任务。
///
/// `payment` 为原付款及逐申请采购分配；`allocations` 为本次冲正按应付汇总的金额；`actor` 为已授权冲正操作人；`executor` 为冲正事务。
///
/// 原申请净付款、占用与任务保持一致。超原付款、来源或账户变化、责任规则失效时拒绝恢复。
pub async fn restore_reversed_payment(
    db: &Database,
    rbac: &FinancePostingPorts,
    payment: &SupplierPayment,
    allocations: &[PaymentRequestAllocation],
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let id =
        payment.require_payment_request_basis().map_err(|error| Error::ConflictError(error.to_string()))?;
    let mut request = load(db, id, executor).await?;
    basis::revalidate(db, payment, &request, allocations, executor).await?;

    let was_closed = request.status == PurchasePaymentRequestStatus::Closed;
    request.reverse_payment(allocations)?;
    if !was_closed {
        source::revalidate(db, &request, executor).await?;
        for allocation in allocations {
            if !db
                .payable_accounts()
                .restore_payment_request(
                    &allocation.payable_account_id,
                    &allocation.amount,
                    actor.id(),
                    executor,
                )
                .await?
            {
                return Err(Error::ConflictError(
                    crate::errors::messages::finance_posting::RESTORE_RESERVATION_UNAVAILABLE.into(),
                ));
            }
        }
    }

    db.purchase_payment_requests().update(&mut request, executor).await?;
    if !was_closed {
        reopen_task(db, rbac, &mut request, executor).await?;
    }
    Ok(())
}

async fn reopen_task(
    db: &Database,
    rbac: &FinancePostingPorts,
    request: &mut PurchasePaymentRequest,
    executor: &mut dyn Executor,
) -> Result<()> {
    if let Some(id) = &request.work_item_id
        && let Some(task) = db.work_items().find_by_id(id, executor).await?
        && task.status == WorkItemStatus::Open
    {
        if !restored_task_matches(&task, &request.base.id, request.submission_version) {
            return Err(Error::ConflictError(
                crate::errors::messages::finance_posting::REOPEN_TASK_PAYMENT_CHANGED.into(),
            ));
        }
        require_current_task_owner(db, rbac, &task, executor).await?;
        return sync_task(db, &request.base.id, executor).await;
    }
    create_reopened_task(db, rbac, request, executor).await
}

async fn require_current_task_owner(
    db: &Database,
    rbac: &FinancePostingPorts,
    task: &WorkItem,
    executor: &mut dyn Executor,
) -> Result<()> {
    let owner_id = task.owner_user_id.as_deref().ok_or_else(|| {
        Error::ConflictError(crate::errors::messages::finance_posting::PAYMENT_TASK_MISSING.into())
    })?;
    let owner = db
        .accounts()
        .find_by_id(owner_id, executor)
        .await?
        .filter(|account| account.is_active_backoffice())
        .ok_or_else(|| {
            Error::Forbidden(crate::errors::messages::finance_posting::PAYMENT_TASK_FORBIDDEN.into())
        })?;

    // 仅作为当前任务责任人的资格事实；冲正审计仍使用真实冲正操作人。
    let actor = AuditActor::new(owner.base.id, owner.secret.account().to_string(), owner.kind);
    rbac.tasks.ensure_domain_decision_access(&actor, task, executor).await?;
    Ok(())
}

async fn create_reopened_task(
    db: &Database,
    rbac: &FinancePostingPorts,
    request: &mut PurchasePaymentRequest,
    executor: &mut dyn Executor,
) -> Result<()> {
    let responsibility = rbac
        .tasks
        .resolve_finance_responsibility(
            FinanceResponsibilityOperation::SupplierPayment,
            &request.supplier_id,
            executor,
        )
        .await?;
    let mut task = new_approved_purchase_payment_request_task(
        WorkItemId::new(next_id()),
        SupplierPaymentTaskSpec {
            account_id: request.base.id.clone(),
            subject_version: request.submission_version.to_string(),
            owner_organization_id: business_org(request)?.to_owned(),
            owner_user_id: responsibility.owner_user_id,
            reason: SupplierPaymentTaskReason::ReopenedByReversal,
            due_at: payment_due_at(request.data.desired_payment_date)?,
            open_total: request.remaining(),
        },
        &responsibility.responsibility_key,
        &request.base.id,
        &request.request_no,
    )?;
    request.work_item_id = Some(task.base.id.clone());
    task.set_links(
        work_item_links::capture(db, "purchase_payment_request", &request.base.id, executor).await?,
    )?;

    db.work_items().create(&task, executor).await?;
    db.purchase_payment_requests().update(request, executor).await?;
    Ok(())
}

fn restored_task_matches(task: &WorkItem, request_id: &str, submission_version: u32) -> bool {
    task.status == WorkItemStatus::Open
        && task.owner_user_id.as_deref().is_some_and(|id| !id.trim().is_empty())
        && matches_purchase_payment_request_identity(task, request_id)
        && task.subject_version == submission_version.to_string()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use erp_core::AccountKind;
    use erp_core::common::time::BusinessDate;
    use erp_core::ids::{PayableAccountId, PayableEntryId};
    use erp_finance::entity::payable::{
        EntryDirection, PayableEntryData, PayableEntryType, PaymentRequestLineData,
        PurchasePaymentRequestData,
    };
    use erp_workflow::entity::work_item::{WorkItemCloseData, WorkItemType};
    use erp_workflow::ports::FinanceResponsibilityPort;
    use erp_workflow::service::work_item::ResolvedFinanceResponsibility;
    use erp_workflow::{Error as WorkflowError, Result as WorkflowResult};
    use persistence_core::NoTransaction;

    use super::*;

    fn request_task() -> WorkItem {
        new_approved_purchase_payment_request_task(
            WorkItemId::new("task-1"),
            SupplierPaymentTaskSpec {
                account_id: "request-1".into(),
                subject_version: "2".into(),
                owner_organization_id: "finance-org".into(),
                owner_user_id: "cashier-1".into(),
                reason: SupplierPaymentTaskReason::Initial,
                due_at: Instant::from_unix_secs(100),
                open_total: "10".parse().unwrap(),
            },
            "finance:SUPPLIER_PAYMENT:rule-1",
            "request-1",
            "FKSQ-1",
        )
        .unwrap()
    }

    struct Tasks {
        calls: AtomicUsize,
        deny: bool,
    }

    #[async_trait]
    impl FinanceResponsibilityPort for Tasks {
        async fn resolve_finance_responsibility(
            &self,
            _: FinanceResponsibilityOperation,
            _: &str,
            _: &mut dyn Executor,
        ) -> WorkflowResult<ResolvedFinanceResponsibility> {
            panic!("付款任务资格检查不得重新分配负责人")
        }

        async fn resolve_return_finance_responsibility(
            &self,
            _: WorkItemType,
            _: &str,
            _: &mut dyn Executor,
        ) -> WorkflowResult<ResolvedFinanceResponsibility> {
            panic!("付款任务资格检查不得解析退货责任")
        }
    }

    #[async_trait]
    impl FinanceTaskPort for Tasks {
        async fn ensure_domain_decision_access(
            &self,
            actor: &AuditActor,
            task: &WorkItem,
            _: &mut dyn Executor,
        ) -> WorkflowResult<()> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            assert_eq!(actor.id(), "cashier-1");
            assert_eq!(task.base.id, "task-1");
            if self.deny {
                return Err(WorkflowError::Forbidden("付款资格已撤销".into()));
            }
            Ok(())
        }

        async fn ensure_item_access(
            &self,
            _: &AuditActor,
            _: &WorkItem,
            _: &mut dyn Executor,
        ) -> WorkflowResult<()> {
            panic!("付款任务办理资格不得替换为任务读取资格")
        }
    }

    fn approved_request() -> PurchasePaymentRequest {
        let mut request = PurchasePaymentRequest::new(
            "request-1".into(),
            PurchasePaymentRequestData {
                supplier_id: "supplier-1".into(),
                payee_bank_account_id: "bank-1".into(),
                execution_method: Default::default(),
                lines: vec![PaymentRequestLineData {
                    payable_account_id: "account-1".into(),
                    amount: "10".parse().unwrap(),
                }],
                desired_payment_date: BusinessDate::from_ymd(2026, 11, 11).unwrap(),
                reason: "支付已核对采购款".into(),
                attachment_ids: vec![],
            },
            "buyer-1",
        )
        .unwrap();
        request.status = PurchasePaymentRequestStatus::Approved;
        request.submission_version = 2;
        request.work_item_id = Some("task-1".into());
        request
    }

    #[tokio::test]
    async fn loaded_payment_task_keeps_the_formal_workflow_qualification_check() {
        let task = request_task();
        let actor = AuditActor::new("cashier-1".into(), "cashier".into(), AccountKind::Admin);
        for deny in [false, true] {
            let tasks = Tasks { calls: AtomicUsize::new(0), deny };
            let result = authorize_loaded_task(
                &tasks,
                &approved_request(),
                &task,
                task.base.version,
                &actor,
                &mut NoTransaction,
            )
            .await;
            assert_eq!(result.is_ok(), !deny);
            assert_eq!(tasks.calls.load(Ordering::Relaxed), 1);
        }
    }

    #[tokio::test]
    async fn loaded_payment_task_rejects_stale_or_unrelated_facts_before_workflow_reads() {
        let actor = AuditActor::new("cashier-1".into(), "cashier".into(), AccountKind::Admin);
        let tasks = Tasks { calls: AtomicUsize::new(0), deny: false };
        for mutation in 0..6 {
            let mut request = approved_request();
            let mut task = request_task();
            let mut version = task.base.version;
            match mutation {
                0 => request.work_item_id = Some("other-task".into()),
                1 => request.submission_version += 1,
                2 => request.status = PurchasePaymentRequestStatus::Draft,
                3 => task.business_object_id = "other-request".into(),
                4 => task.status = WorkItemStatus::Completed,
                _ => version += 1,
            }
            assert!(
                authorize_loaded_task(&tasks, &request, &task, version, &actor, &mut NoTransaction,)
                    .await
                    .is_err(),
                "mutation {mutation}"
            );
        }

        assert_eq!(tasks.calls.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn completed_or_closed_original_task_keeps_the_payment_request_identity() {
        let mut completed = request_task();
        assert!(completed.is_owned_by("cashier-1"));
        completed.complete_when_payment_request_paid(Instant::from_unix_secs(200)).unwrap();
        assert!(!completed.is_owned_by("cashier-1"));
        assert!(matches_payment_result_task(&completed, "request-1"));
        assert!(!matches_payment_result_task(&completed, "request-2"));

        let mut closed = request_task();
        closed
            .close(
                "buyer-1",
                WorkItemCloseData { close_reason: "关闭未付申请".into() },
                Instant::from_unix_secs(200),
            )
            .unwrap();
        assert!(matches_payment_result_task(&closed, "request-1"));
        closed.reason_code = Some("INITIAL".into());
        assert!(!matches_payment_result_task(&closed, "request-1"));
    }

    #[test]
    fn restoring_open_task_keeps_legitimate_reassignment_and_original_request_key() {
        let mut task = request_task();
        assert_eq!(task.responsibility_key(), Some("finance:SUPPLIER_PAYMENT:rule-1:request:request-1"));
        assert!(restored_task_matches(&task, "request-1", 2));

        task.reassign("cashier-2", Instant::from_unix_secs(150)).unwrap();
        assert!(restored_task_matches(&task, "request-1", 2));
        assert_eq!(task.owner_user_id.as_deref(), Some("cashier-2"));
        assert_eq!(task.responsibility_key(), Some("finance:SUPPLIER_PAYMENT:rule-1:request:request-1"));

        for (request, version) in [("request-2", 2), ("request-1", 3)] {
            assert!(!restored_task_matches(&task, request, version));
        }

        let mut completed = task;
        completed.complete_when_payment_request_paid(Instant::from_unix_secs(200)).unwrap();
        assert!(!restored_task_matches(&completed, "request-1", 2));
    }

    #[test]
    fn restoring_open_task_rejects_missing_owner_and_nonrequest_execution_identity() {
        let original = request_task();
        for mutation in 0..5 {
            let mut task = original.clone();
            match mutation {
                0 => task.owner_user_id = None,
                1 => task.owner_user_id = Some(" ".into()),
                2 => task.reason_code = Some("INITIAL".into()),
                3 => task.business_object_type = "PAYABLE_ACCOUNT".into(),
                _ => task.owner_role = "sales".into(),
            }
            assert!(!restored_task_matches(&task, "request-1", 2), "mutation {mutation}");
        }
    }

    fn entry(id: &str, account: &str) -> PayableEntry {
        PayableEntry::new(
            PayableEntryId::new(id),
            PayableEntryData {
                payable_account_id: PayableAccountId::new(account),
                entry_type: PayableEntryType::Original,
                direction: EntryDirection::Increase,
                amount: Amount::from_str("100.00").unwrap(),
                due_date: BusinessDate::from_ymd(2026, 10, 10).unwrap(),
                source_fact_type: "purchase_order".into(),
                source_document_id: "purchase-1".into(),
                source_revision_id: "revision-1".into(),
                source_sequence: 1,
                posted_at: Instant::from_unix_secs(1),
            },
        )
        .unwrap()
    }
    fn allocation(id: &str, amount: &str) -> PendingPaymentAllocation {
        PendingPaymentAllocation::new(PayableEntryId::new(id), Amount::from_str(amount).unwrap()).unwrap()
    }
    #[test]
    fn execution_aggregates_real_entry_amounts_without_transferring_purchase_authorization() {
        let entries =
            vec![entry("entry-1", "account-1"), entry("entry-2", "account-1"), entry("entry-3", "account-2")];
        let result = allocations_by_account(
            &entries,
            &[allocation("entry-1", "10.01"), allocation("entry-2", "20.02"), allocation("entry-3", "0.07")],
        )
        .unwrap();
        assert_eq!(
            result,
            vec![
                PaymentRequestAllocation {
                    payable_account_id: "account-1".into(),
                    amount: Amount::from_str("30.03").unwrap()
                },
                PaymentRequestAllocation {
                    payable_account_id: "account-2".into(),
                    amount: Amount::from_str("0.07").unwrap()
                }
            ]
        );
    }
    #[test]
    fn execution_rejects_an_entry_outside_the_approved_purchase_scope() {
        let error =
            allocations_by_account(&[entry("authorized", "account-1")], &[allocation("unrelated", "1.00")])
                .unwrap_err();
        assert!(matches!(error,Error::ConflictError(message) if message.contains("不在批准申请采购范围")));
    }

    #[test]
    fn needs_task_reopen_only_when_payable_request_has_remaining_balance_and_non_open_task() {
        assert!(needs_task_reopen(
            PurchasePaymentRequestStatus::Approved,
            Amount::from_str("10.00").unwrap(),
            WorkItemStatus::Completed,
        ));
        assert!(needs_task_reopen(
            PurchasePaymentRequestStatus::PartiallyPaid,
            Amount::from_str("5.00").unwrap(),
            WorkItemStatus::Closed,
        ));
        assert!(!needs_task_reopen(
            PurchasePaymentRequestStatus::Approved,
            Amount::from_str("10.00").unwrap(),
            WorkItemStatus::Open,
        ));
        assert!(!needs_task_reopen(
            PurchasePaymentRequestStatus::Paid,
            Amount::zero(),
            WorkItemStatus::Completed,
        ));
        assert!(!needs_task_reopen(
            PurchasePaymentRequestStatus::Closed,
            Amount::from_str("10.00").unwrap(),
            WorkItemStatus::Closed,
        ));
    }
}
