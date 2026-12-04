//! 库存授权与外部事实 adapter。

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_catalog::CatalogExt;
use erp_catalog::repository::prelude::*;
use erp_core::ids::SkuId;
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::{AuthorizationService, Error as IdentityError};
use erp_inventory::{InventoryAction, InventoryAuthorization, Result as InventoryResult};
use erp_warehouse::WarehouseExt;
use erp_warehouse::authorization::WarehouseAuthorization;
use mongodb::Database;
use persistence_core::Executor;

use super::facts::{
    CatalogFactsPort, FulfillmentFactsPort, InventoryLedgerAuthorization, ReceiptNoFact, SkuFact,
    SkuRevisionFact, WarehouseFact, WarehouseFactsPort, WarehouseRevisionFact,
};

/// 使用共享统一授权服务检查库存对象及真实仓库。
#[derive(Clone)]
pub struct MongoInventoryAuthorization {
    db: Database,
    authorization: Arc<AuthorizationService>,
}

impl MongoInventoryAuthorization {
    /// 绑定业务库与完整统一授权服务。
    /// 不执行 I/O 的库存授权 adapter。
    pub fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        Self { db, authorization }
    }
}

#[async_trait]
impl erp_inventory::ports::WarehouseAvailability for MongoInventoryAuthorization {
    async fn has_warehouse(
        &self,
        actor: &AuditActor,
        action: InventoryAction,
        executor: &mut dyn Executor,
    ) -> erp_identity::Result<bool> {
        warehouse_authorization(&self.db, &self.authorization, action).has_any(actor, executor).await
    }
}

#[async_trait]
impl InventoryLedgerAuthorization for MongoInventoryAuthorization {
    async fn authorize(
        &self,
        actor: &AuditActor,
        action: InventoryAction,
        executor: &mut dyn Executor,
    ) -> InventoryResult<InventoryAuthorization> {
        InventoryAuthorization::for_read(&self.authorization, actor, action, executor, self).await
    }

    async fn require_warehouse(
        &self,
        actor: &AuditActor,
        action: InventoryAction,
        warehouse: &str,
        executor: &mut dyn Executor,
    ) -> InventoryResult<()> {
        warehouse_authorization(&self.db, &self.authorization, action)
            .require(actor, warehouse, executor)
            .await
            .map_err(Into::into)
    }

    async fn allowed_warehouses(
        &self,
        actor: &AuditActor,
        action: InventoryAction,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> InventoryResult<BTreeSet<String>> {
        match warehouse_authorization(&self.db, &self.authorization, action)
            .ids_in(actor, ids, executor)
            .await
        {
            Ok(ids) => Ok(ids.into_iter().collect()),
            Err(IdentityError::Forbidden(_)) => Ok(BTreeSet::new()),
            Err(error) => Err(error.into()),
        }
    }
}

// 为库存接线提供固定的仓库授权入口；范围复用和资格判断仍交给身份服务，不在接线时授权。
fn warehouse_authorization(
    db: &Database,
    authorization: &Arc<AuthorizationService>,
    action: InventoryAction,
) -> WarehouseAuthorization {
    WarehouseAuthorization::new(db.clone(), Arc::clone(authorization), action.warehouse_permission())
}

/// 供库存列表与详情补齐仓库身份的 adapter。
#[derive(Clone)]
pub struct MongoInventoryWarehouseFacts {
    db: Database,
}

impl MongoInventoryWarehouseFacts {
    /// 绑定仓库集合所在数据库，构造时不读取。
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// 包装为库存域可注入的仓库事实 Port。
    /// 返回共享的仓库事实 Port。
    pub fn shared(db: Database) -> Arc<dyn WarehouseFactsPort> {
        Arc::new(Self::new(db))
    }
}

#[async_trait]
impl WarehouseFactsPort for MongoInventoryWarehouseFacts {
    async fn warehouses_by_ids(
        &self,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_inventory::Result<HashMap<String, WarehouseFact>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let warehouses = self
            .db
            .warehouses()
            .list_active_by_ids(ids, executor)
            .await
            .map_err(erp_inventory::Error::from)?;
        Ok(warehouses
            .into_iter()
            .map(|warehouse| {
                (
                    warehouse.base.id.clone(),
                    WarehouseFact {
                        id: warehouse.base.id,
                        warehouse_code: warehouse.warehouse_code,
                        current_revision_id: warehouse.stable.current_revision_id,
                    },
                )
            })
            .collect())
    }

    async fn warehouse_revisions_by_ids(
        &self,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_inventory::Result<HashMap<String, WarehouseRevisionFact>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let revisions = self
            .db
            .warehouse_revisions()
            .list_active_by_ids(ids, executor)
            .await
            .map_err(erp_inventory::Error::from)?;
        Ok(revisions
            .into_iter()
            .map(|revision| {
                (
                    revision.base.id.clone(),
                    WarehouseRevisionFact { id: revision.base.id, name: revision.name },
                )
            })
            .collect())
    }
}

/// 供库存列表与详情补齐 SKU 身份的 adapter。
#[derive(Clone)]
pub struct MongoInventoryCatalogFacts {
    db: Database,
}

impl MongoInventoryCatalogFacts {
    /// 绑定商品 SKU 集合所在数据库，构造时不读取。
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// 包装为库存域可注入的商品事实 Port。
    /// 返回共享的商品事实 Port。
    pub fn shared(db: Database) -> Arc<dyn CatalogFactsPort> {
        Arc::new(Self::new(db))
    }
}

#[async_trait]
impl CatalogFactsPort for MongoInventoryCatalogFacts {
    async fn matching_sku_ids(
        &self,
        q: &str,
        executor: &mut dyn Executor,
    ) -> erp_inventory::Result<Vec<SkuId>> {
        self.db.catalog().inventory_sku_ids(q, executor).await.map_err(erp_inventory::Error::from)
    }

    async fn skus_by_ids(
        &self,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_inventory::Result<HashMap<String, SkuFact>> {
        let sku_ids = ids.iter().map(|id| SkuId::new(id.clone())).collect::<Vec<_>>();
        let skus =
            self.db.skus().find_by_ids(&sku_ids, executor).await.map_err(erp_inventory::Error::from)?;
        Ok(skus
            .into_iter()
            .map(|sku| {
                (
                    sku.base.id.clone(),
                    SkuFact {
                        id: sku.base.id,
                        sku_no: sku.sku_no,
                        current_revision_id: sku.stable.current_revision_id,
                    },
                )
            })
            .collect())
    }

    async fn sku_revisions_by_ids(
        &self,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_inventory::Result<HashMap<String, SkuRevisionFact>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let revisions = self
            .db
            .sku_revisions()
            .list_active_by_ids(ids, executor)
            .await
            .map_err(erp_inventory::Error::from)?;
        Ok(revisions
            .into_iter()
            .map(|revision| {
                (
                    revision.base.id.clone(),
                    SkuRevisionFact {
                        id: revision.base.id,
                        name: revision.name,
                        specification: revision.specification,
                    },
                )
            })
            .collect())
    }
}

/// 供库存流水视图读取采购收货单号的 adapter。
#[derive(Clone)]
pub struct MongoInventoryFulfillmentFacts {
    db: Database,
}

impl MongoInventoryFulfillmentFacts {
    /// 绑定采购收货集合所在数据库，构造时不读取。
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// 包装为库存域可注入的履约事实 Port。
    /// 返回共享的履约事实 Port。
    pub fn shared(db: Database) -> Arc<dyn FulfillmentFactsPort> {
        Arc::new(Self::new(db))
    }
}

#[async_trait]
impl FulfillmentFactsPort for MongoInventoryFulfillmentFacts {
    async fn receipt_nos_by_ids(
        &self,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_inventory::Result<HashMap<String, ReceiptNoFact>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let receipts = self
            .db
            .purchase_receipts()
            .list_active_by_ids(ids, executor)
            .await
            .map_err(erp_inventory::Error::from)?;
        Ok(receipts
            .into_iter()
            .map(|receipt| {
                (
                    receipt.base.id.clone(),
                    ReceiptNoFact { id: receipt.base.id, receipt_no: receipt.receipt_no },
                )
            })
            .collect())
    }
}
