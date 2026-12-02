//! 消息只触发当前事实查询；目录复用原同步应用，订单复用原跟踪事实。

use std::future::Future;
use std::sync::Arc;

use async_trait::async_trait;
use erp_core::common::time::Instant;
use erp_integration::entity::supplier_callback::SupplierRefreshHint;
use erp_integration::entity::supplier_message::SupplierPulledMessage;
use erp_supply::api_order::{ApiOrderExecution, ApiOrderExt, for_external_order};
use erp_supply::connector_registry::SupplierConnectorRegistry;
use erp_supply::entity::supplier_api::SupplierApiConnection;
use erp_supply::entity::supplier_catalog::SupplierCatalogItem;
use erp_supply::entity::supplier_fulfillment::SupplierFulfillmentOrder;
use erp_supply::order_tracking::TrackingState;
use erp_supply::order_tracking::repository::OrderTrackingExt;
use erp_supply::ports::connector::SupplierConnector;
use erp_supply::ports::connector::common::{Lookup, SupplierSku};
use erp_supply::ports::connector::messages::SupplierMessageSource;
use erp_supply::ports::connector::order::OrderKey;
use erp_supply::ports::supplier_api_gateway::SupplierApiGateway;
use erp_supply::repository::supplier_catalog::{self, CatalogMessageTarget};
use erp_supply::repository::{SupplierFulfillmentExt, SupplierFulfillmentOrderRepositoryExt};
use erp_supply::service::supplier_api::SupplierApiService;
use mongodb::Database;
use persistence_core::{Executor, NoTransaction, Transactional};

use super::address::refresh_address_notice;
use super::{SupplierMessageCatalog, SupplierMessageFundsInvestigation, SupplierMessageRefreshApplier};
use crate::{Error, Result};

pub(super) struct SupplierMessageRefresh {
    db: Database,
    registry: Arc<SupplierConnectorRegistry>,
    connection: SupplierApiConnection,
    funds: Option<Arc<dyn SupplierMessageFundsInvestigation>>,
    catalog: Arc<dyn SupplierMessageCatalog>,
}

impl SupplierMessageRefresh {
    pub(super) fn new(
        db: Database,
        registry: Arc<SupplierConnectorRegistry>,
        connection: SupplierApiConnection,
        funds: Option<Arc<dyn SupplierMessageFundsInvestigation>>,
        catalog: Arc<dyn SupplierMessageCatalog>,
    ) -> Self {
        Self { db, registry, connection, funds, catalog }
    }

    async fn refresh_catalog(
        &self,
        message: &SupplierPulledMessage,
        hint: &SupplierRefreshHint,
        connector: &dyn SupplierConnector,
    ) -> Result<()> {
        if !matches!(hint.topic.as_str(), "product" | "price" | "availability") {
            return Err(crate::errors::messages::supplier_messages::source_incomplete());
        }
        let offers = connector
            .offers()
            .ok_or_else(crate::errors::messages::supplier_messages::source_product_unsupported)?;
        let skus = self.catalog_targets(hint).await?;
        let actor = self.catalog.actor(&self.connection.base.id).await?;

        for sku in skus {
            let Lookup::Found(snapshot) =
                offers.offer(&sku).await.map_err(|error| Error::BusinessLogicError(error.summary))?
            else {
                return Err(crate::errors::messages::supplier_messages::product_blocked());
            };
            if snapshot.value.sku.spec_id != sku.spec_id
                || sku
                    .product_id
                    .as_ref()
                    .is_some_and(|id| snapshot.value.sku.product_id.as_ref() != Some(id))
                || snapshot.stamp.observed_at < message.received_at
            {
                return Err(crate::errors::messages::supplier_messages::product_time_mismatch());
            }

            let mut item = SupplierCatalogItem::observed(
                &self.connection.base.id,
                self.connection.supplier_id.as_ref(),
                &message.base.id,
                snapshot,
            )?;
            item.availability_valid_until = self
                .registry
                .catalog_availability_validity(&self.connection)
                .and_then(|seconds| i64::try_from(seconds).ok())
                .and_then(|seconds| item.observed_at.unix_secs().checked_add(seconds))
                .map(Instant::from_unix_secs);
            if item.images.as_ref().is_some_and(|images| !images.is_empty())
                || item.detail_images.as_ref().is_some_and(|images| !images.is_empty())
            {
                item.media_retry_at = Some(Instant::now().unix_secs());
            }
            self.catalog.save(&self.connection, item, &actor).await?;
        }
        Ok(())
    }

    async fn catalog_targets(&self, hint: &SupplierRefreshHint) -> Result<Vec<SupplierSku>> {
        let target = match hint.target_kind.as_str() {
            "sku" => {
                return Ok(vec![SupplierSku {
                    product_id: hint.product_id.clone(),
                    spec_id: hint.object_id.clone(),
                }]);
            },
            "product" => CatalogMessageTarget::Product(&hint.object_id),
            "brand" => CatalogMessageTarget::Brand(&hint.object_id),
            _ => return Err(crate::errors::messages::supplier_messages::catalog_blocked()),
        };
        let items =
            supplier_catalog::message_targets(&self.db, &self.connection.base.id, target, &mut NoTransaction)
                .await?;
        if items.is_empty() || items.len() > 50 {
            return Err(crate::errors::messages::supplier_messages::catalog_scope_blocked());
        }
        Ok(items
            .into_iter()
            .map(|item| SupplierSku { product_id: Some(item.product_id), spec_id: item.spec_id })
            .collect())
    }

    async fn refresh_order(
        &self,
        source: &dyn SupplierMessageSource,
        message: &SupplierPulledMessage,
        hint: &SupplierRefreshHint,
    ) -> Result<()> {
        let key = match hint.target_kind.as_str() {
            "merchant_order" => OrderKey::Merchant(hint.object_id.clone()),
            "external_order" => OrderKey::External(hint.object_id.clone()),
            _ => return Err(crate::errors::messages::supplier_messages::refresh_order_blocked()),
        };

        let (db, received) = (self.db.clone(), message.clone());
        let refresh = async {
            self.db
                .client()
                .clone()
                .with_transaction(move |executor| {
                    Box::pin(async move { refresh_order_intent(&db, &received, &key, executor).await })
                })
                .await
        };

        let funds = async {
            self.funds
                .as_ref()
                .ok_or_else(crate::errors::messages::supplier_messages::refresh_blocked)?
                .investigate(message, hint)
                .await
        };
        apply_order_refresh(source, message, hint, refresh, funds).await
    }
}

#[async_trait]
impl SupplierMessageRefreshApplier for SupplierMessageRefresh {
    async fn refresh(&self, message: &SupplierPulledMessage) -> Result<()> {
        if message.connection_id.as_ref() != self.connection.base.id || message.refresh_hints.is_empty() {
            return Err(crate::errors::messages::supplier_messages::source_connection_missing());
        }
        let connection = SupplierApiService::new(self.db.clone())
            .load_connection(&self.connection.base.id, &mut NoTransaction)
            .await?;
        let connector = self
            .registry
            .fulfillment_connector(&connection)
            .map_err(|error| Error::BusinessLogicError(error.summary))?;
        let source = connector
            .messages()
            .filter(|source| source.account_scope() == message.account_scope)
            .ok_or_else(crate::errors::messages::supplier_messages::source_mismatch)?;

        for hint in &message.refresh_hints {
            if hint.topic == "address" {
                let source = connector
                    .address_source()
                    .ok_or_else(crate::errors::messages::supplier_messages::supplier_address_query_blocked)?;
                refresh_address_notice(source, hint, message.received_at).await?;
            } else if matches!(hint.topic.as_str(), "order" | "refund") {
                self.refresh_order(source, message, hint).await?;
            } else {
                self.refresh_catalog(message, hint, connector.as_ref()).await?;
            }
        }
        Ok(())
    }
}

// 按来源协议恢复原单提示；旧资金提示不能跳过原单应用或真实资金身份核验。
//
// 原账号消息能力、可靠接收证据、原提示以及原单和资金应用步骤。
//
// 原单已补查应用，且适用的资金步骤已经结束时返回成功。
//
// 原单未完成或必要资金步骤失败时停止，保留消息及原资金证据。
pub(super) async fn apply_order_refresh(
    source: &dyn SupplierMessageSource,
    message: &SupplierPulledMessage,
    hint: &SupplierRefreshHint,
    refresh: impl Future<Output = Result<bool>>,
    funds: impl Future<Output = Result<()>>,
) -> Result<()> {
    if !refresh.await? {
        return Err(crate::errors::messages::supplier_messages::refresh_await_errors_blocked());
    }
    if hint.topic == "refund"
        && (hint.funds_transaction_id.is_some() || !source.order_only_notice(&message.message_type))
    {
        funds.await?;
    }
    Ok(())
}

async fn refresh_order_intent(
    db: &Database,
    message: &SupplierPulledMessage,
    key: &OrderKey,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let (order, execution) = resolve_execution(db, message, key, executor).await?;
    if execution.connection_id != message.connection_id.as_ref()
        || execution.supplier_id != order.supplier_id.as_ref()
    {
        return Err(crate::errors::messages::supplier_messages::execution_connection_id_message_conflict());
    }
    if execution.superseded_by_purchase_revision_id.is_some() {
        return Ok(true);
    }

    let mut tracking = db
        .supplier_order_tracking()
        .find_by_id(&order.base.id, executor)
        .await?
        .ok_or_else(crate::errors::messages::supplier_messages::refresh_order_intent_not_found)?;
    if tracking.connection_id != message.connection_id.as_ref()
        || tracking.purchase_order_id != execution.purchase_order_id
    {
        return Err(crate::errors::messages::supplier_messages::tracking_connection_id_message_forbidden());
    }
    if tracking.applied_since(message.received_at) {
        return Ok(true);
    }

    if tracking.can_refresh(false, Instant::now()) {
        tracking.poll_after = Instant::now();
        tracking.state = TrackingState::Polling;
        db.supplier_order_tracking().update(&mut tracking, executor).await?;
    }
    Ok(false)
}

async fn resolve_execution(
    db: &Database,
    message: &SupplierPulledMessage,
    key: &OrderKey,
    executor: &mut dyn Executor,
) -> Result<(SupplierFulfillmentOrder, ApiOrderExecution)> {
    if let Some(order) =
        db.supplier_fulfillment_orders().find_for_connection(&message.connection_id, key, executor).await?
    {
        let execution =
            db.supplier_api_order_executions().find_by_id(&order.base.id, executor).await?.ok_or_else(
                crate::errors::messages::supplier_messages::order_db_supplier_fulfillment_orders_not_found,
            )?;
        return Ok((order, execution));
    }

    if let OrderKey::External(external) = key
        && let Some(execution) =
            for_external_order(db, message.connection_id.as_ref(), external, executor).await?
    {
        let order = db
            .supplier_fulfillment_orders()
            .find_by_id(&execution.base.id, executor)
            .await?
            .filter(|order| order.connection_id == message.connection_id)
            .ok_or_else(crate::errors::messages::supplier_messages::external_key_execution_not_found)?;
        return Ok((order, execution));
    }
    Err(crate::errors::messages::supplier_messages::resolve_execution_blocked())
}
