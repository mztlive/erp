//! 开票申请正式用例；应收写锁串行化提交、撤回、审批与开票额度变更。
mod authorization;
mod cancel;
mod close;
mod command;
mod execution;
mod submit;
mod update;
pub use cancel::{cancel, reject};
use erp_core::money::Amount;
use erp_finance::entity::receivable::{ReceivableAccount, SalesInvoiceRequest};
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_invoice_task_sync::{ensure_reserved_capacity, reserved_total};
pub use execution::approve;
pub(crate) use execution::consume_authorization;
use mongodb::Database;
use persistence_core::Executor;

use crate::{Error, Result};

// 加载指定申请，不存在时返回可处理的业务错误。
async fn load(db: &Database, id: &str, executor: &mut dyn Executor) -> Result<SalesInvoiceRequest> {
    db.sales_invoice_requests()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::errors::messages::finance_posting::invoicing_not_found)
}
// 写锁应收并加载占用额度；所有竞争写入在同一账户上产生写冲突。应收缺失或 CAS 写入失败时整笔业务事务回滚。
async fn lock_account(db: &Database, id: &str, executor: &mut dyn Executor) -> Result<ReceivableAccount> {
    let mut account = db
        .receivable_accounts()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::errors::messages::finance_posting::lock_account_receivable_not_found)?;
    db.receivable_accounts().update(&mut account, executor).await?;
    Ok(account)
}
