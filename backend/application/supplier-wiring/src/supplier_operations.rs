//! 供应商消息查证后的目录写入装配。

use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_supplier_catalog::supplier_connection_execution::CatalogMessageWriter;
use erp_supplier_orders::Result;
use erp_supplier_orders::supplier_messages::SupplierMessageCatalog;
use erp_supply::entity::supplier_api::SupplierApiConnection;
use erp_supply::entity::supplier_catalog::SupplierCatalogItem;

use super::SupplierServices;

struct CatalogMessages(CatalogMessageWriter);

#[async_trait]
impl SupplierMessageCatalog for CatalogMessages {
    async fn actor(&self, connection: &str) -> Result<AuditActor> {
        self.0.actor(connection).await
    }

    async fn save(
        &self,
        connection: &SupplierApiConnection,
        item: SupplierCatalogItem,
        actor: &AuditActor,
    ) -> Result<()> {
        self.0.save(connection, item, actor).await
    }
}

impl SupplierServices<'_> {
    // 装配消息补查后的目录写入提供者。
    // 返回消息接收方消费的目录 Port。
    pub(super) fn supplier_message_catalog(&self) -> Arc<dyn SupplierMessageCatalog> {
        Arc::new(CatalogMessages(CatalogMessageWriter::scoped(
            self.application.db(),
            self.application.authorization(),
        )))
    }
}
