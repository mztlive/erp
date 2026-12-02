//! 应收子账与 W11 销项开票执行任务的原子生命周期编排。
//!
//! 任务身份、摘要与终态口径唯一来源为 `erp_workflow::entity::work_item::finance_task`；
//! 本文件只解析责任人/组织、调用 factory 并持久化（FIN-E06）。

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_core::ids::{PartyId, ReceivableAccountId, WorkItemId};
use erp_finance::entity::receivable::ReceivableAccount;
use erp_finance::repository::ReceivableExt;
use erp_workflow::entity::work_item::{WorkItem, matches_sales_invoice_identity};
use erp_workflow::{WorkItemExt, WorkItemStatus};
use persistence_core::Executor;

use crate::finance_posting::task_access::{TaskPurpose, require_task};
use crate::{Error, FinancePostingPorts, Result};

/// 触发应收可开票额度变化的正式业务事实。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SalesInvoiceTaskChange {
    /// 蓝票登记减少可开票额度。
    InvoicePosted,
    /// 红票登记冲减净已开票额，并恢复额度或减少超开金额。
    RedInvoiceIssued,
    /// 销售变更调增可开票总额，不减少现有可开票额度。
    ReceivableIncreased,
    /// 销售变更调减可开票总额，须覆盖既有申请占用。
    ReceivableDecreased,
    /// 显式关闭已批准开票申请，释放占用额度。
    RequestClosed,
}

impl SalesInvoiceTaskChange {
    fn requires_reserved_capacity(self) -> bool {
        matches!(self, Self::InvoicePosted | Self::ReceivableDecreased)
    }
}

/// 在开票、红冲、关闭申请或应收金额变更事务内同步销项开票执行任务。
///
/// 蓝票登记与应收调减要求当前额度覆盖已有申请；红票登记、应收调增和关闭申请不会降低可开票额度覆盖能力，按原事务中的子账版本同步任务。
///
/// 子账不存在、任务同步失败，或需要校验的占用超过可开票额度时返回错误。
pub async fn sync_sales_invoice_task(
    db: &mongodb::Database,
    account_id: &ReceivableAccountId,
    change: SalesInvoiceTaskChange,
    executor: &mut dyn Executor,
) -> Result<()> {
    let account =
        db.receivable_accounts().find_by_id(account_id, executor).await?.ok_or_else(
            crate::errors::messages::finance_posting::sync_sales_invoice_task_receivable_not_found,
        )?;
    // 只有蓝票登记与应收调减会压缩可开票额度；红冲、应收调增与关闭申请均不阻断退货后遗留超开状态的恢复。
    if change.requires_reserved_capacity() {
        super::invoice_request::ensure_reserved_capacity(db, &account, executor).await?;
    }
    super::invoice_request::sync_authorized_tasks(db, &account, executor).await
}

/// 同一次开票的任务身份、来源和额度，必须由外层正式提交命令提供。
pub(crate) struct InvoiceExecutionInput<'a> {
    pub work_item_id: &'a WorkItemId,
    pub expected_task_version: u64,
    pub party_id: &'a PartyId,
    pub account_ids: &'a [ReceivableAccountId],
    pub invoice_amount: erp_core::money::Amount,
}

// 在销项发票正式提交事务内校验并记录当前开票执行任务活动。
//
// `input` 为本次开票的任务身份、来源和金额；`actor` 为当前操作人，必须是任务责任人；`executor` 为正式提交事务执行器。
//
// 返回本次消耗的开票申请 ID。任务或子账不存在、版本已变化、责任身份不符、非当前责任人、往来主体或分配目标不一致、授权消耗或任务活动写入失败时返回错误。
pub(crate) async fn record_invoice_execution(
    db: &mongodb::Database,
    rbac: &FinancePostingPorts,
    input: InvoiceExecutionInput<'_>,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<String> {
    let InvoiceExecutionInput { work_item_id, expected_task_version, party_id, account_ids, invoice_amount } =
        input;
    let mut task = db.work_items().find_by_id(work_item_id, executor).await?.ok_or_else(
        crate::errors::messages::finance_posting::record_invoice_execution_invoicing_task_not_found,
    )?;
    if task.base.version != expected_task_version {
        return Err(crate::errors::messages::finance_posting::invoicing_task_changed());
    }

    let account = db
        .receivable_accounts()
        .find_by_id(&task.business_object_id, executor)
        .await?
        .ok_or_else(crate::errors::messages::finance_posting::invoicing_task_not_found)?;
    ensure_task_identity(&task, &account)?;
    if task.status != WorkItemStatus::Open {
        return Err(crate::errors::messages::finance_posting::invoicing_task_already_closed());
    }
    require_task(rbac, actor, &task, TaskPurpose::Invoice, executor).await?;
    rbac.tasks.ensure_domain_decision_access(actor, &task, executor).await?;

    if &account.counterparty_party_id != party_id {
        return Err(crate::errors::messages::finance_posting::invoice_task_mismatch());
    }
    if account_ids.iter().any(|account_id| account_id.as_ref() != task.business_object_id) {
        return Err(crate::errors::messages::finance_posting::invoicing_work_item_restricted());
    }

    let request_id = super::invoice_request::consume_authorization(
        db,
        work_item_id.as_ref(),
        &account.base.id,
        party_id,
        invoice_amount,
        executor,
    )
    .await?;

    task.record_activity(Instant::now()).map_err(Error::Logic)?;
    db.work_items().update(&mut task, executor).await?;
    Ok(request_id)
}

// 任务责任身份与应收子账不一致时失败关闭。
fn ensure_task_identity(task: &WorkItem, account: &ReceivableAccount) -> Result<()> {
    if matches_sales_invoice_identity(task, &account.base.id) {
        return Ok(());
    }
    Err(crate::errors::messages::finance_posting::invoicing_task_mismatch())
}

#[cfg(test)]
mod tests {
    use super::SalesInvoiceTaskChange;

    #[test]
    fn red_invoice_and_non_shrinking_changes_skip_reserved_capacity_block() {
        assert!(!SalesInvoiceTaskChange::RedInvoiceIssued.requires_reserved_capacity());
        assert!(!SalesInvoiceTaskChange::ReceivableIncreased.requires_reserved_capacity());
        assert!(!SalesInvoiceTaskChange::RequestClosed.requires_reserved_capacity());
        assert!(SalesInvoiceTaskChange::InvoicePosted.requires_reserved_capacity());
        assert!(SalesInvoiceTaskChange::ReceivableDecreased.requires_reserved_capacity());
    }
}
