//! 域 D17 `inventory` 查询与事务内库存写入。
//!
//! 跨域审批绑定、WorkItem 与审计编排由 `erp-fulfillment-execution::inventory_adjustment` 持有。

use std::sync::Arc;

use mongodb::Database;

use crate::ports::AuthorizationPort;

mod adjustment_query;
mod mapping;
mod stock_write;
mod update;

pub use adjustment_query::readable_stock_adjustment;
pub use mapping::build_adjustment_line_updates;
pub use stock_write::apply_posted_adjustment;

/// 库存查询与本域事务内命令。
#[derive(Clone)]
pub struct InventoryService {
    pub(crate) db: Database,
    pub(crate) authorization: Arc<dyn AuthorizationPort>,
}

impl InventoryService {
    /// 创建库存服务实例。
    /// `authorization` 为使用原执行器检查库存命令权限的端口。
    pub fn new(db: Database, authorization: Arc<dyn AuthorizationPort>) -> Self {
        Self { db, authorization }
    }
}
