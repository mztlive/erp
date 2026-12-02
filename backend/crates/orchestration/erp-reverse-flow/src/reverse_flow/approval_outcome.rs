//! 退款与冲正的审批结果写入；全部读取与写入沿用运行时事务。
use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_returns::repository::ReturnsExt;
use erp_returns::service::ReturnsService;
use erp_returns::service::approval::ensure_approval_subject_version;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::service::approval::policy::ApprovalDomainAction;
use mongodb::Database;
use persistence_core::Executor;

use super::adapter;
use crate::{Error, Result};

/// 审批结果写入动作类型：撤回或驳回均须校验冻结的审批提交版本。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ApprovalOutcomeKind {
    Cancel,
    Reject,
}

/// 绑定同一次审批结果写入的原单身份、动作、版本与审计名称。
pub(super) struct ApprovalOutcome<'a> {
    pub document_type: DocumentType,
    pub id: &'a str,
    pub action: ApprovalDomainAction,
    pub kind: ApprovalOutcomeKind,
    pub expected_subject_version: u32,
    pub audit_action: &'a str,
}

// 按真实单据类型迁移并保存审批结果，沿用调用方事务。
//
// `outcome` 为原单身份、领域动作、冻结提交版本与审计名称；`actor` 为已授权操作人；`executor` 为运行时持有的同一事务。保存状态迁移与审计。
//
// 原单不存在、版本或状态冲突、持久化失败时返回错误。
pub(super) async fn persist_approval_outcome(
    db: &Database,
    outcome: ApprovalOutcome<'_>,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let ApprovalOutcome { document_type, id, action, kind, expected_subject_version, audit_action } = outcome;
    match document_type {
        DocumentType::CustomerRefund => {
            persist_customer_refund(db, id, action, kind, expected_subject_version, executor).await?;
        },
        DocumentType::SupplierRefund => {
            persist_supplier_refund(db, id, action, kind, expected_subject_version, executor).await?;
        },
        DocumentType::ReceiptReversal => {
            persist_receipt_reversal(db, id, action, kind, expected_subject_version, executor).await?;
        },
        DocumentType::PaymentReversal => {
            persist_payment_reversal(db, id, action, kind, expected_subject_version, executor).await?;
        },
        DocumentType::SalesReturnCase => {
            persist_sales_return_case(db, id, action, kind, expected_subject_version, executor).await?;
        },
        DocumentType::PurchaseReturnOrder => {
            persist_purchase_return_order(db, id, action, kind, expected_subject_version, executor).await?;
        },
        other => {
            return Err(Error::ValidationError(crate::errors::formatting::reverse_flow!(
                return_refund_invalid,
                other.label()
            )));
        },
    }

    let audit = actor.clone().resource_log(audit_action, document_type.as_str(), id.to_string())?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

// 结算审批终态时读取客户退款原单，按绑定的提交版本迁移状态并保留原 CAS 保存语义。
async fn persist_customer_refund(
    db: &Database,
    id: &str,
    action: ApprovalDomainAction,
    kind: ApprovalOutcomeKind,
    expected_subject_version: u32,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut refund = db
        .customer_refunds()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::customer_refund_not_found)?;
    match kind {
        ApprovalOutcomeKind::Reject => refund.reject_approval(expected_subject_version)?,
        ApprovalOutcomeKind::Cancel => {
            ensure_approval_subject_version(refund.approval_subject_version, expected_subject_version)?;
            adapter::execute_customer_refund_domain_action(&mut refund, action)?;
        },
    }
    ReturnsService::new(db.clone()).persist_customer_refund(&mut refund, executor).await?;
    Ok(())
}

// 结算审批终态时读取供应商退款原单，按绑定的提交版本迁移状态并保留原 CAS 保存语义。
async fn persist_supplier_refund(
    db: &Database,
    id: &str,
    action: ApprovalDomainAction,
    kind: ApprovalOutcomeKind,
    expected_subject_version: u32,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut refund = db
        .supplier_refunds()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::supplier_refund_not_found)?;
    match kind {
        ApprovalOutcomeKind::Reject => refund.reject_approval(expected_subject_version)?,
        ApprovalOutcomeKind::Cancel => {
            ensure_approval_subject_version(refund.approval_subject_version, expected_subject_version)?;
            adapter::execute_supplier_refund_domain_action(&mut refund, action)?;
        },
    }
    ReturnsService::persist_supplier_refund(db, &mut refund, executor).await?;
    Ok(())
}

// 结算审批终态时读取回款冲正原单，按绑定的提交版本迁移状态并保留原 CAS 保存语义。
async fn persist_receipt_reversal(
    db: &Database,
    id: &str,
    action: ApprovalDomainAction,
    kind: ApprovalOutcomeKind,
    expected_subject_version: u32,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut reversal = db
        .receipt_reversals()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::persist_receipt_reversal_not_found)?;
    match kind {
        ApprovalOutcomeKind::Reject => reversal.reject_approval(expected_subject_version)?,
        ApprovalOutcomeKind::Cancel => {
            ensure_approval_subject_version(reversal.approval_subject_version, expected_subject_version)?;
            adapter::execute_receipt_reversal_domain_action(&mut reversal, action)?;
        },
    }
    ReturnsService::persist_receipt_reversal(db, &mut reversal, executor).await?;
    Ok(())
}

// 结算审批终态时读取付款冲正原单，按绑定的提交版本迁移状态并保留原 CAS 保存语义。
async fn persist_payment_reversal(
    db: &Database,
    id: &str,
    action: ApprovalDomainAction,
    kind: ApprovalOutcomeKind,
    expected_subject_version: u32,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut reversal = db
        .payment_reversals()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::payment_not_found)?;
    match kind {
        ApprovalOutcomeKind::Reject => reversal.reject_approval(expected_subject_version)?,
        ApprovalOutcomeKind::Cancel => {
            ensure_approval_subject_version(reversal.approval_subject_version, expected_subject_version)?;
            adapter::execute_payment_reversal_domain_action(&mut reversal, action)?;
        },
    }
    ReturnsService::persist_payment_reversal(db, &mut reversal, executor).await?;
    Ok(())
}

async fn persist_sales_return_case(
    db: &Database,
    id: &str,
    action: ApprovalDomainAction,
    kind: ApprovalOutcomeKind,
    expected_subject_version: u32,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut case = db.sales_return_cases().find_by_id(id, executor).await?.ok_or_else(
        crate::errors::messages::reverse_flow::persist_sales_return_case_sales_return_handle_not_found,
    )?;
    match kind {
        ApprovalOutcomeKind::Reject => case.reject_approval(expected_subject_version)?,
        ApprovalOutcomeKind::Cancel => {
            ensure_approval_subject_version(case.approval_subject_version, expected_subject_version)?;
            adapter::execute_sales_return_domain_action(&mut case, action)?;
        },
    }
    db.sales_return_cases().update(&mut case, executor).await?;
    Ok(())
}

async fn persist_purchase_return_order(
    db: &Database,
    id: &str,
    action: ApprovalDomainAction,
    kind: ApprovalOutcomeKind,
    expected_subject_version: u32,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut order = db.purchase_return_orders().find_by_id(id, executor).await?.ok_or_else(
        crate::errors::messages::reverse_flow::persist_purchase_return_order_purchase_return_not_found,
    )?;
    match kind {
        ApprovalOutcomeKind::Reject => order.reject_approval(expected_subject_version)?,
        ApprovalOutcomeKind::Cancel => {
            ensure_approval_subject_version(order.approval_subject_version, expected_subject_version)?;
            adapter::execute_purchase_return_domain_action(&mut order, action)?;
        },
    }
    db.purchase_return_orders().update(&mut order, executor).await?;
    Ok(())
}
