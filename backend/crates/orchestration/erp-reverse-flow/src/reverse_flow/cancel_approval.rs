//! 客户退款撤回：调用统一 `prepare_cancel`，再执行业务 `cancel_action`。

use application_core::AuditActor;
use bpm::model::{IdempotencyKey, SubjectRef};
use erp_core::AccountKind;
use erp_core::common::time::Instant;
use erp_identity::AccessTarget;
use erp_permissions::returns;
use erp_returns::entity::returns::{
    CustomerRefund, PaymentReversal, PurchaseReturnOrder, ReceiptReversal, SalesReturnCase, SupplierRefund,
};
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use erp_workflow::entity::work_item::WorkItem;
pub(super) use erp_workflow::service::approval::execution::cancel_prepare::DocumentCancelRuntime as LoadedCancelRuntime;
use erp_workflow::service::approval::execution::cancel_prepare::document_cancel_runtime;
use erp_workflow::service::approval::execution::idempotency::{CancelIdentityParams, cancel_identity};
use erp_workflow::service::approval::execution::{
    CancelExecutionInput, PreparedExecution, find_document_cancel_receipt,
};
use mongodb::Database;
use persistence_core::Executor;

use crate::errors::messages::reverse_flow::approval_definition_missing;
use crate::{Result, ReverseFlowPorts};

// 按主体加载 RUNNING/BLOCKED 实例、当前执行与开放任务。
//
// `RUNNING` 必须恰有一个开放任务，`BLOCKED` 必须没有开放任务。
//
// `document_type` 为单据类型；`binding` 为创建时冻结的定义绑定；`subject_version` 为冻结提交版本。返回定义图、实例、当前执行、任务关闭策略与开放任务快照。
//
// 实例或当前执行缺失、状态与开放任务数量不一致或仓储失败时返回错误。
pub(super) async fn load_cancel_runtime(
    db: &Database,
    document_type: DocumentType,
    binding: &ApprovalDefinitionBinding,
    subject: &SubjectRef,
    subject_version: u32,
    executor: &mut dyn Executor,
) -> Result<LoadedCancelRuntime> {
    let missing_message = approval_definition_missing(document_type.label());
    Ok(document_cancel_runtime(db, binding, subject, subject_version, &missing_message, executor).await?)
}

// 按撤回身份查询可能已写入的 BPM 撤回收据，供重试安全回放。
pub(super) async fn load_cancel_receipt(
    db: &Database,
    runtime: &LoadedCancelRuntime,
    reason: &str,
    actor_id: &str,
    idempotency_key: &IdempotencyKey,
    executor: &mut dyn Executor,
) -> Result<Option<bpm::model::ApprovalCommandReceipt>> {
    let identity = cancel_identity(CancelIdentityParams {
        idempotency_key: idempotency_key.clone(),
        instance_id: &runtime.instance.base.id,
        subject_version: runtime.instance.subject_version,
        expected_instance_version: runtime.instance.base.version,
        expected_execution_version: runtime.current.base.version,
        expected_task_version: runtime.open_tasks.first().map(|item| item.base.version),
        reason: reason.trim(),
        actor_id,
    })?;
    Ok(find_document_cancel_receipt(db, &identity, executor).await?)
}

/// 构造统一 `cancel_approval` 输入。
///
/// 人员失效走业务取消；非人员一致性 blocker 必须走受阻取消。
///
/// `runtime` 为已加载运行事实；`reason` 为已校验的非空原因；使用调用方提供的幂等键。返回可交给统一 `prepare_cancel` 的取消编排输入。
///
/// 原因/幂等键非法、审批人引用无效或端口与 blocker 不匹配时返回错误。
pub fn build_customer_refund_cancel_input(
    runtime: &LoadedCancelRuntime,
    reason: &str,
    actor_id: &str,
    idempotency_key: &IdempotencyKey,
    receipt: Option<bpm::model::ApprovalCommandReceipt>,
    now: Instant,
) -> Result<CancelExecutionInput> {
    Ok(runtime.cancel_input(reason, actor_id, idempotency_key, receipt, now)?)
}

/// 客户退款撤回事务写入集合。
///
/// # 用途
/// 收拢取消计划、开放任务、撤回人与审计，供同一事务写入。
///
/// # 参数
/// 无。
///
/// # 返回
/// 无。
///
/// # 错误
/// 无。
///
/// # 关键业务约束
/// 运行事实、任务关闭与单据回写必须同事务；CAS 失败时回滚。
pub(super) struct CustomerRefundCancelPersistInput {
    /// 已执行 `cancel_action` 的退款单。
    pub refund: CustomerRefund,
    /// `prepare_cancel` 结果。
    pub prepared: PreparedExecution,
    /// 待关闭的开放任务。
    pub open_tasks: Vec<WorkItem>,
    /// 撤回人。
    pub actor_id: String,
    /// 撤回原因。
    pub reason: String,
    /// 调用方时间。
    pub now: Instant,
    /// 已构造审计。
    pub audit: erp_audit::AuditLog,
}

// 在同一事务内应用取消计划、关闭任务并写回退款单。
//
// 撤回审批后原子写回运行事实与退款单。
//
// `input` 为退款单、取消计划与开放任务。CAS 冲突或仓储失败时返回错误，事务回滚。
//
// Replay 不得重复关闭任务；Apply 必须关闭开放任务并写回草稿。
pub(super) async fn persist_customer_refund_cancel(
    db: &Database,
    rbac: &ReverseFlowPorts,
    input: CustomerRefundCancelPersistInput,
    executor: &mut dyn Executor,
) -> Result<()> {
    let CustomerRefundCancelPersistInput { mut refund, prepared, open_tasks, actor_id, reason, now, audit } =
        input;

    let actor = AuditActor::new(actor_id.clone(), actor_id.clone(), AccountKind::Admin);
    rbac.identity
        .require(
            &actor,
            &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_CANCEL_APPROVAL,
            AccessTarget::Operation,
            executor,
        )
        .await?;

    super::cancel_write::persist(
        super::cancel_write::MongoCancelWrite {
            db,
            runtime: rbac.runtime.clone(),
            record: super::cancel_write::CancelledReturn::CustomerRefund(&mut refund),
            prepared,
            open_tasks,
            actor_id,
            reason,
            now,
            audit,
            closed_tasks: Vec::new(),
        },
        executor,
    )
    .await
}

/// 构造供应商退款统一 `cancel_approval` 输入。
///
/// 人员失效走业务取消；非人员一致性 blocker 必须走受阻取消。撤回与受阻取消共用同一 `cancel_action`。
///
/// `runtime` 为已加载运行事实；`reason` 为已校验的非空原因；使用调用方提供的幂等键。返回可交给统一 `prepare_cancel` 的取消编排输入。
///
/// 原因/幂等键非法、审批人引用无效或端口与 blocker 不匹配时返回错误。
pub fn build_supplier_refund_cancel_input(
    runtime: &LoadedCancelRuntime,
    reason: &str,
    actor_id: &str,
    idempotency_key: &IdempotencyKey,
    receipt: Option<bpm::model::ApprovalCommandReceipt>,
    now: Instant,
) -> Result<CancelExecutionInput> {
    build_customer_refund_cancel_input(runtime, reason, actor_id, idempotency_key, receipt, now)
}

/// 供应商退款撤回事务写入集合。
///
/// # 用途
/// 收拢取消计划、开放任务、撤回人与审计，供同一事务写入。
///
/// # 参数
/// 无。
///
/// # 返回
/// 无。
///
/// # 错误
/// 无。
///
/// # 关键业务约束
/// 运行事实、任务关闭与单据回写必须同事务；CAS 失败时回滚。
pub(super) struct SupplierRefundCancelPersistInput {
    /// 已执行 `cancel_action` 的退款单。
    pub refund: SupplierRefund,
    /// `prepare_cancel` 结果。
    pub prepared: PreparedExecution,
    /// 待关闭的开放任务。
    pub open_tasks: Vec<WorkItem>,
    /// 撤回人。
    pub actor_id: String,
    /// 撤回原因。
    pub reason: String,
    /// 调用方时间。
    pub now: Instant,
    /// 已构造审计。
    pub audit: erp_audit::AuditLog,
}

// 在同一事务内应用取消计划、关闭任务并写回供应商退款单。
//
// 撤回审批后原子写回运行事实与退款单。
//
// `input` 为退款单、取消计划与开放任务。CAS 冲突或仓储失败时返回错误，事务回滚。
//
// Replay 不得重复关闭任务；Apply 必须关闭开放任务并写回草稿。
pub(super) async fn persist_supplier_refund_cancel(
    db: &Database,
    rbac: &ReverseFlowPorts,
    input: SupplierRefundCancelPersistInput,
    executor: &mut dyn Executor,
) -> Result<()> {
    let SupplierRefundCancelPersistInput { mut refund, prepared, open_tasks, actor_id, reason, now, audit } =
        input;

    let actor = AuditActor::new(actor_id.clone(), actor_id.clone(), AccountKind::Admin);
    rbac.identity
        .require(
            &actor,
            &returns::SUPPLIER_REFUND_SUPPLIER_REFUND_CANCEL_APPROVAL,
            AccessTarget::Operation,
            executor,
        )
        .await?;

    super::cancel_write::persist(
        super::cancel_write::MongoCancelWrite {
            db,
            runtime: rbac.runtime.clone(),
            record: super::cancel_write::CancelledReturn::SupplierRefund(&mut refund),
            prepared,
            open_tasks,
            actor_id,
            reason,
            now,
            audit,
            closed_tasks: Vec::new(),
        },
        executor,
    )
    .await
}

/// 构造回款冲正统一 `cancel_approval` 输入。
///
/// 人员失效走业务取消；非人员一致性 blocker 必须走受阻取消。撤回与受阻取消共用同一 `cancel_action`。
///
/// `runtime` 为已加载运行事实；`reason` 为已校验的非空原因；使用调用方提供的幂等键。返回可交给统一 `prepare_cancel` 的取消编排输入。
///
/// 原因/幂等键非法、审批人引用无效或端口与 blocker 不匹配时返回错误。
pub fn build_receipt_reversal_cancel_input(
    runtime: &LoadedCancelRuntime,
    reason: &str,
    actor_id: &str,
    idempotency_key: &IdempotencyKey,
    receipt: Option<bpm::model::ApprovalCommandReceipt>,
    now: Instant,
) -> Result<CancelExecutionInput> {
    build_customer_refund_cancel_input(runtime, reason, actor_id, idempotency_key, receipt, now)
}

/// 回款冲正撤回事务写入集合。
///
/// # 用途
/// 收拢取消计划、开放任务、撤回人与审计，供同一事务写入。
///
/// # 参数
/// 无。
///
/// # 返回
/// 无。
///
/// # 错误
/// 无。
///
/// # 关键业务约束
/// 运行事实、任务关闭与单据回写必须同事务；CAS 失败时回滚。
pub(super) struct ReceiptReversalCancelPersistInput {
    /// 已执行 `cancel_action` 的冲正单。
    pub reversal: ReceiptReversal,
    /// `prepare_cancel` 结果。
    pub prepared: PreparedExecution,
    /// 待关闭的开放任务。
    pub open_tasks: Vec<WorkItem>,
    /// 撤回人。
    pub actor_id: String,
    /// 撤回原因。
    pub reason: String,
    /// 调用方时间。
    pub now: Instant,
    /// 已构造审计。
    pub audit: erp_audit::AuditLog,
}

// 在同一事务内应用取消计划、关闭任务并写回回款冲正单。
//
// 撤回审批后原子写回运行事实与冲正单。
//
// `input` 为冲正单、取消计划与开放任务。CAS 冲突或仓储失败时返回错误，事务回滚。
//
// Replay 不得重复关闭任务；Apply 必须关闭开放任务并写回草稿。
pub(super) async fn persist_receipt_reversal_cancel(
    db: &Database,
    rbac: &ReverseFlowPorts,
    input: ReceiptReversalCancelPersistInput,
    executor: &mut dyn Executor,
) -> Result<()> {
    let ReceiptReversalCancelPersistInput {
        mut reversal,
        prepared,
        open_tasks,
        actor_id,
        reason,
        now,
        audit,
    } = input;

    let actor = AuditActor::new(actor_id.clone(), actor_id.clone(), AccountKind::Admin);
    rbac.identity
        .require(
            &actor,
            &returns::RECEIPT_REVERSAL_RECEIPT_REVERSAL_CANCEL_APPROVAL,
            AccessTarget::Operation,
            executor,
        )
        .await?;

    super::cancel_write::persist(
        super::cancel_write::MongoCancelWrite {
            db,
            runtime: rbac.runtime.clone(),
            record: super::cancel_write::CancelledReturn::ReceiptReversal(&mut reversal),
            prepared,
            open_tasks,
            actor_id,
            reason,
            now,
            audit,
            closed_tasks: Vec::new(),
        },
        executor,
    )
    .await
}

/// 构造付款冲正统一 `cancel_approval` 输入。
///
/// 人员失效走业务取消；非人员一致性 blocker 必须走受阻取消。撤回与受阻取消共用同一 `cancel_action`。
///
/// `runtime` 为已加载运行事实；`reason` 为已校验的非空原因；使用调用方提供的幂等键。返回可交给统一 `prepare_cancel` 的取消编排输入。
///
/// 原因/幂等键非法、审批人引用无效或端口与 blocker 不匹配时返回错误。
pub fn build_payment_reversal_cancel_input(
    runtime: &LoadedCancelRuntime,
    reason: &str,
    actor_id: &str,
    idempotency_key: &IdempotencyKey,
    receipt: Option<bpm::model::ApprovalCommandReceipt>,
    now: Instant,
) -> Result<CancelExecutionInput> {
    build_customer_refund_cancel_input(runtime, reason, actor_id, idempotency_key, receipt, now)
}

/// 付款冲正撤回事务写入集合。
///
/// # 用途
/// 收拢取消计划、开放任务、撤回人与审计，供同一事务写入。
///
/// # 参数
/// 无。
///
/// # 返回
/// 无。
///
/// # 错误
/// 无。
///
/// # 关键业务约束
/// 运行事实、任务关闭与单据回写必须同事务；CAS 失败时回滚。
pub(super) struct PaymentReversalCancelPersistInput {
    /// 已执行 `cancel_action` 的冲正单。
    pub reversal: PaymentReversal,
    /// `prepare_cancel` 结果。
    pub prepared: PreparedExecution,
    /// 待关闭的开放任务。
    pub open_tasks: Vec<WorkItem>,
    /// 撤回人。
    pub actor_id: String,
    /// 撤回原因。
    pub reason: String,
    /// 调用方时间。
    pub now: Instant,
    /// 已构造审计。
    pub audit: erp_audit::AuditLog,
}

// 在同一事务内应用取消计划、关闭任务并写回付款冲正单。
//
// 撤回审批后原子写回运行事实与冲正单。
//
// `input` 为冲正单、取消计划与开放任务。CAS 冲突或仓储失败时返回错误，事务回滚。
//
// Replay 不得重复关闭任务；Apply 必须关闭开放任务并写回草稿。
pub(super) async fn persist_payment_reversal_cancel(
    db: &Database,
    rbac: &ReverseFlowPorts,
    input: PaymentReversalCancelPersistInput,
    executor: &mut dyn Executor,
) -> Result<()> {
    let PaymentReversalCancelPersistInput {
        mut reversal,
        prepared,
        open_tasks,
        actor_id,
        reason,
        now,
        audit,
    } = input;

    let actor = AuditActor::new(actor_id.clone(), actor_id.clone(), AccountKind::Admin);
    rbac.identity
        .require(
            &actor,
            &returns::PAYMENT_REVERSAL_PAYMENT_REVERSAL_CANCEL_APPROVAL,
            AccessTarget::Operation,
            executor,
        )
        .await?;

    super::cancel_write::persist(
        super::cancel_write::MongoCancelWrite {
            db,
            runtime: rbac.runtime.clone(),
            record: super::cancel_write::CancelledReturn::PaymentReversal(&mut reversal),
            prepared,
            open_tasks,
            actor_id,
            reason,
            now,
            audit,
            closed_tasks: Vec::new(),
        },
        executor,
    )
    .await
}

pub fn build_sales_return_case_cancel_input(
    runtime: &LoadedCancelRuntime,
    reason: &str,
    actor_id: &str,
    idempotency_key: &IdempotencyKey,
    receipt: Option<bpm::model::ApprovalCommandReceipt>,
    now: Instant,
) -> Result<CancelExecutionInput> {
    build_customer_refund_cancel_input(runtime, reason, actor_id, idempotency_key, receipt, now)
}

pub(super) struct SalesReturnCaseCancelPersistInput {
    pub case: SalesReturnCase,
    pub prepared: PreparedExecution,
    pub open_tasks: Vec<WorkItem>,
    pub actor_id: String,
    pub reason: String,
    pub now: Instant,
    pub audit: erp_audit::AuditLog,
}

pub(super) async fn persist_sales_return_case_cancel(
    db: &Database,
    rbac: &ReverseFlowPorts,
    input: SalesReturnCaseCancelPersistInput,
    executor: &mut dyn Executor,
) -> Result<()> {
    let SalesReturnCaseCancelPersistInput { mut case, prepared, open_tasks, actor_id, reason, now, audit } =
        input;

    let actor = AuditActor::new(actor_id.clone(), actor_id.clone(), AccountKind::Admin);
    rbac.identity
        .require(
            &actor,
            &returns::SALES_RETURN_SALES_RETURN_CASE_CANCEL_APPROVAL,
            AccessTarget::Operation,
            executor,
        )
        .await?;

    super::cancel_write::persist(
        super::cancel_write::MongoCancelWrite {
            db,
            runtime: rbac.runtime.clone(),
            record: super::cancel_write::CancelledReturn::SalesReturnCase(&mut case),
            prepared,
            open_tasks,
            actor_id,
            reason,
            now,
            audit,
            closed_tasks: Vec::new(),
        },
        executor,
    )
    .await
}

pub fn build_purchase_return_order_cancel_input(
    runtime: &LoadedCancelRuntime,
    reason: &str,
    actor_id: &str,
    idempotency_key: &IdempotencyKey,
    receipt: Option<bpm::model::ApprovalCommandReceipt>,
    now: Instant,
) -> Result<CancelExecutionInput> {
    build_customer_refund_cancel_input(runtime, reason, actor_id, idempotency_key, receipt, now)
}

pub(super) struct PurchaseReturnOrderCancelPersistInput {
    pub order: PurchaseReturnOrder,
    pub prepared: PreparedExecution,
    pub open_tasks: Vec<WorkItem>,
    pub actor_id: String,
    pub reason: String,
    pub now: Instant,
    pub audit: erp_audit::AuditLog,
}

pub(super) async fn persist_purchase_return_order_cancel(
    db: &Database,
    rbac: &ReverseFlowPorts,
    input: PurchaseReturnOrderCancelPersistInput,
    executor: &mut dyn Executor,
) -> Result<()> {
    let PurchaseReturnOrderCancelPersistInput {
        mut order,
        prepared,
        open_tasks,
        actor_id,
        reason,
        now,
        audit,
    } = input;

    let actor = AuditActor::new(actor_id.clone(), actor_id.clone(), AccountKind::Admin);
    rbac.identity
        .require(
            &actor,
            &returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_CANCEL_APPROVAL,
            AccessTarget::Operation,
            executor,
        )
        .await?;

    super::cancel_write::persist(
        super::cancel_write::MongoCancelWrite {
            db,
            runtime: rbac.runtime.clone(),
            record: super::cancel_write::CancelledReturn::PurchaseReturnOrder(&mut order),
            prepared,
            open_tasks,
            actor_id,
            reason,
            now,
            audit,
            closed_tasks: Vec::new(),
        },
        executor,
    )
    .await
}
