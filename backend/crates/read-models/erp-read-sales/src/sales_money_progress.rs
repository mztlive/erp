//! 在销售进度刷新所在的读取边界内，依次取得销售单、应收余额与未结售后状态。
use async_trait::async_trait;
use erp_core::ids::SalesOrderId;
use erp_finance::entity::receivable::money_progress_facts::ReceivableMoneyProgressFact;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::SalesReturnCaseRepositoryExt;
use erp_sales::entity::sales_order::SalesOrder;
use erp_sales::repository::SalesOrderExt;
use erp_sales::service::sales_order::progress::{MoneyProgressInput, ReceivableBalanceFact};
use erp_sales::{Error, Result};
use mongodb::Database;
use persistence_core::Executor;

/// 为销售进度更新读取整张销售单及每个应收账户的余额，沿用调用方的执行器。
pub async fn load(
    db: &Database,
    id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<MoneyProgressInput> {
    load_from(db, id, executor).await
}

async fn load_from(
    sources: &impl ProgressSources,
    id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<MoneyProgressInput> {
    let order = sources.order(id, executor).await?.ok_or_else(Error::order_not_found)?;
    let accounts = sources
        .balances(id, executor)
        .await?
        .into_iter()
        .map(|fact| ReceivableBalanceFact {
            open_total: fact.open_total,
            settled_total: fact.settled_total,
            over_settled_total: fact.over_settled_total,
            open_invoiceable_total: fact.open_invoiceable_total,
            invoiced_total: fact.invoiced_total,
            over_invoiced_total: fact.over_invoiced_total,
        })
        .collect();
    let has_open_sales_returns = sources.open_returns(id, executor).await?;
    Ok(MoneyProgressInput { order, accounts, has_open_sales_returns })
}

#[async_trait]
trait ProgressSources: Sync {
    async fn order(&self, id: &SalesOrderId, executor: &mut dyn Executor) -> Result<Option<SalesOrder>>;
    async fn balances(
        &self,
        id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ReceivableMoneyProgressFact>>;
    async fn open_returns(&self, id: &SalesOrderId, executor: &mut dyn Executor) -> Result<bool>;
}

#[async_trait]
impl ProgressSources for Database {
    async fn order(&self, id: &SalesOrderId, executor: &mut dyn Executor) -> Result<Option<SalesOrder>> {
        Ok(self.sales_orders().find_by_id(id.as_ref(), executor).await?)
    }
    async fn balances(
        &self,
        id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ReceivableMoneyProgressFact>> {
        Ok(self.receivable_accounts().money_progress_facts(id, executor).await?)
    }
    async fn open_returns(&self, id: &SalesOrderId, executor: &mut dyn Executor) -> Result<bool> {
        Ok(self.sales_return_cases().has_open_by_sales_order(id, executor).await?)
    }
}

#[cfg(test)]
mod tests;
