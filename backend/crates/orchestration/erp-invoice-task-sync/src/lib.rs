//! 在调用方事务内校验开票额度，并根据申请的剩余授权更新销项开票执行任务。

use erp_core::common::time::Instant;
use erp_core::ids::ReceivableAccountId;
use erp_core::money::Amount;
use erp_finance::entity::receivable::ReceivableAccount;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::WorkItemStatus;
use erp_workflow::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("应收往来子账不存在")]
    ReceivableNotFound,
    #[error("销售变更后的可开票金额不足以覆盖已有申请，请先处理占用额度的开票申请")]
    CapacityInsufficient,
    #[error(transparent)]
    Logic(#[from] erp_core::Error),
    #[error(transparent)]
    Persistence(#[from] persistence_core::Error),
}

impl From<Error> for erp_query_error::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::ReceivableNotFound => Self::NotFound(error.to_string()),
            Error::CapacityInsufficient => Self::ConflictError(error.to_string()),
            Error::Logic(error) => Self::Logic(error),
            Error::Persistence(error) => Self::from(error),
        }
    }
}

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
    db: &Database,
    account_id: &ReceivableAccountId,
    change: SalesInvoiceTaskChange,
    executor: &mut dyn Executor,
) -> Result<()> {
    let account =
        db.receivable_accounts().find_by_id(account_id, executor).await?.ok_or(Error::ReceivableNotFound)?;
    // 只有蓝票登记与应收调减会压缩可开票额度；红冲、应收调增与关闭申请均不阻断退货后遗留超开状态的恢复。
    if change.requires_reserved_capacity() {
        ensure_reserved_capacity(db, &account, executor).await?;
    }
    sync_authorized_tasks(db, &account, executor).await
}

/// 查询在审及已批准未开的占用额度，不读取历史已完成申请。
pub async fn reserved_total(db: &Database, account_id: &str, executor: &mut dyn Executor) -> Result<Amount> {
    Ok(db
        .sales_invoice_requests()
        .reserved_for_account(account_id, executor)
        .await?
        .iter()
        .fold(Amount::zero(), |sum, request| sum.checked_add(request.reserved())))
}
/// 已占用的申请额度不得超过当前可开票金额。
///
/// `account` 为当前应收子账，以其 `open_invoiceable_total` 为上限；沿用调用方的执行器。占用不超过可开票额度时无返回值。
///
/// 占用额度读取失败时返回该错误；已占用额度大于 `open_invoiceable_total` 时返回冲突。
pub async fn ensure_reserved_capacity(
    db: &Database,
    account: &ReceivableAccount,
    executor: &mut dyn Executor,
) -> Result<()> {
    if reserved_total(db, &account.base.id, executor).await? > account.open_invoiceable_total {
        return Err(Error::CapacityInsufficient);
    }
    Ok(())
}

// 开票登记后按每张申请剩余授权更新任务，不按销售单全部余额关闭任务。
//
// `account` 为当前应收子账；沿用原事务的执行器。开放任务已按剩余授权完成或更新摘要时无返回值。没有对应申请的开放任务跳过。
//
// 任务查询、完成、摘要更新或任务写回失败时返回错误。
async fn sync_authorized_tasks(
    db: &Database,
    account: &ReceivableAccount,
    executor: &mut dyn Executor,
) -> Result<()> {
    let tasks = db
        .work_items()
        .list_sales_invoice_execution_by_receivable_newest_first(&account.base.id, executor)
        .await?;

    for mut task in tasks.into_iter().filter(|task| task.status == WorkItemStatus::Open) {
        let Some(request) =
            db.sales_invoice_requests().find_for_task(task.base.id.as_str(), executor).await?
        else {
            continue;
        };

        if request.remaining() == Amount::zero() {
            task.complete_when_fully_invoiced(Instant::now())?;
        } else {
            task.update_impact_summary(Some(format!(
                "申请 {} · 待开票 {} 元",
                request.request_no,
                request.remaining()
            )))?;
        }
        task.subject_version = account.base.version.to_string();
        db.work_items().update(&mut task, executor).await?;
    }
    Ok(())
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
