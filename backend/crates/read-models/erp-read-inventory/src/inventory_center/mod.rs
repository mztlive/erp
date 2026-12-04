//! 库存调整详情：在调用方快照内组合库存、审批、人员与商品展示事实。

use std::sync::Arc;

use erp_identity::AuthorizationService;
use erp_inventory::InventoryService;
use mongodb::Database;

mod approval;
mod detail;
mod projection;

pub use projection::{RECENT_HISTORY_LIMIT, document_approval_view_with_history};

/// 库存调整跨域只读服务。
#[derive(Clone)]
pub struct InventoryAdjustmentReadService {
    db: Database,
    inventory: Arc<InventoryService>,
    authorization: Arc<AuthorizationService>,
}

impl InventoryAdjustmentReadService {
    /// 装配库存调整详情时，接入领域读取和正式命令共用的审批政策。
    ///
    /// # 参数
    /// * `db` - 各领域共用数据库。
    /// * `inventory` - 已注入仓库范围与展示事实端口的库存服务。
    /// * `authorization` - 与命令共享的授权服务。
    ///
    /// # 返回
    /// 返回未执行 I/O 的读取服务。
    pub fn new(
        db: Database,
        inventory: Arc<InventoryService>,
        authorization: Arc<AuthorizationService>,
    ) -> Self {
        Self { db, inventory, authorization }
    }
}
