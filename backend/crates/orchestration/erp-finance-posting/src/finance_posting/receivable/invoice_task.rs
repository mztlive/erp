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

pub use erp_invoice_task_sync::SalesInvoiceTaskChange;

/// 在同一业务事务内同步销项开票执行任务，按财务过账合同返回错误。
pub async fn sync_sales_invoice_task(
    db: &mongodb::Database,
    account_id: &ReceivableAccountId,
    change: SalesInvoiceTaskChange,
    executor: &mut dyn Executor,
) -> Result<()> {
    erp_invoice_task_sync::sync_sales_invoice_task(db, account_id, change, executor)
        .await
        .map_err(Error::from)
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
