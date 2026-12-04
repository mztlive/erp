//! 按调用方执行器提供销售结案所需的逐应收子账余额和售后状态。

use async_trait::async_trait;
use erp_core::ids::SalesOrderId;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::SalesReturnCaseRepositoryExt;
use erp_sales::ports::sales_order::{ReceivableBalanceFact, SalesMoneyProgressPort};
use mongodb::Database;
use persistence_core::Executor;

/// 提供销售资金进度和结案所需的外部事实。
pub struct SalesMoneyProgressReader {
    db: Database,
}
impl SalesMoneyProgressReader {
    /// 装配销售资金进度时，绑定提供方数据库，不执行任何读取。
    ///
    /// # 参数
    /// * `db` - 财务与售后事实所在数据库。
    ///
    /// # 返回
    /// 返回未发起读取的适配器。
    pub fn new(db: Database) -> Self {
        Self { db }
    }
}
#[async_trait]
impl SalesMoneyProgressPort for SalesMoneyProgressReader {
    async fn receivable_balances(
        &self,
        id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> erp_sales::Result<Vec<ReceivableBalanceFact>> {
        Ok(self
            .db
            .receivable_accounts()
            .money_progress_facts(id, executor)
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
            .collect())
    }

    async fn has_open_sales_returns(
        &self,
        id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> erp_sales::Result<bool> {
        Ok(self.db.sales_return_cases().has_open_by_sales_order(id, executor).await?)
    }
}
