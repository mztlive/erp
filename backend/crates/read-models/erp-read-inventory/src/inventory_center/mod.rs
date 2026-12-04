//! 库存调整详情：在调用方快照内组合库存、审批、人员与商品展示事实。

use std::sync::Arc;

use application_core::AuditActor;
use erp_identity::AuthorizationService;
use erp_inventory::{InventoryAction, InventoryService, Result as InventoryResult};
use mongodb::Database;
use persistence_core::Executor;

mod adjustment_display;
mod adjustment_list;
mod approval;
mod balance;
mod detail;
mod facts;
mod movement;
mod people;
pub(crate) mod people_facts;
mod projection;
mod reservation;
mod search;
mod sources;

use facts::{CatalogFactsPort, FulfillmentFactsPort, InventoryLedgerAuthorization, WarehouseFactsPort};
use people_facts::AdjustmentPeopleFactsPort;

pub use projection::{RECENT_HISTORY_LIMIT, document_approval_view_with_history};

/// 库存调整跨域只读服务。
#[derive(Clone)]
pub struct InventoryAdjustmentReadService {
    db: Database,
    inventory: Arc<InventoryService>,
    ledger: InventoryLedgerReadService,
    authorization: Arc<AuthorizationService>,
}

impl InventoryAdjustmentReadService {
    /// 装配库存调整详情时，接入领域读取和正式命令共用的审批政策。
    ///
    /// # 参数
    /// * `db` - 各领域共用数据库。
    /// * `authorization` - 与命令共享的授权服务。
    ///
    /// # 返回
    /// 返回未执行 I/O 的读取服务。
    pub fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        let inventory = Arc::new(InventoryService::new(db.clone(), authorization.clone()));
        let ledger = InventoryLedgerReadService::new(db.clone(), authorization.clone());
        Self { db, inventory, ledger, authorization }
    }
}

/// 库存台账读取，在同一库存授权快照内分页、补齐跨域展示事实并复验。
#[derive(Clone)]
pub struct InventoryLedgerReadService {
    db: Database,
    authorization: Arc<dyn InventoryLedgerAuthorization>,
    warehouse_facts: Arc<dyn WarehouseFactsPort>,
    catalog_facts: Arc<dyn CatalogFactsPort>,
    fulfillment_facts: Arc<dyn FulfillmentFactsPort>,
    people_facts: Arc<dyn AdjustmentPeopleFactsPort>,
}

impl InventoryLedgerReadService {
    /// 绑定共享授权服务和业务数据库。查询时使用调用方快照。
    pub fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        Self {
            db: db.clone(),
            authorization: Arc::new(sources::MongoInventoryAuthorization::new(db.clone(), authorization)),
            warehouse_facts: sources::MongoInventoryWarehouseFacts::shared(db.clone()),
            catalog_facts: sources::MongoInventoryCatalogFacts::shared(db.clone()),
            fulfillment_facts: sources::MongoInventoryFulfillmentFacts::shared(db.clone()),
            people_facts: people::MongoInventoryPeopleFacts::shared(db),
        }
    }
}

// 只把普通对象拒绝转换为当前入口的不可见结果，设施错误继续失败。
async fn warehouse_allowed(
    port: &dyn InventoryLedgerAuthorization,
    actor: &AuditActor,
    action: InventoryAction,
    warehouse: &str,
    executor: &mut dyn Executor,
) -> InventoryResult<bool> {
    match port.require_warehouse(actor, action, warehouse, executor).await {
        Ok(()) => Ok(true),
        Err(erp_inventory::Error::Forbidden(_) | erp_inventory::Error::NotFound(_)) => Ok(false),
        Err(error) => Err(error),
    }
}
