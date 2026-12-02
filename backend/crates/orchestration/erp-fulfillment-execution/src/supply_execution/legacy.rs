//! 旧动作入口的 API 执行排除检查，沿授权事务读取。
use erp_supply::api_order::ApiOrderExt;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

// 在当前授权事务中排除新采购 API 执行对象。
//
// db、id 和 executor 为已完成当前动作授权的原订单与执行器。订单没有 API 自动执行记录时成功。存在 API 执行记录或仓储读取失败时拒绝旧入口。
pub(super) async fn ensure(db: &Database, id: &str, executor: &mut dyn Executor) -> Result<()> {
    if db.supplier_api_order_executions().find_by_id(id, executor).await?.is_some() {
        return Err(crate::errors::messages::supply_execution::source_procurement_blocked());
    }
    Ok(())
}
