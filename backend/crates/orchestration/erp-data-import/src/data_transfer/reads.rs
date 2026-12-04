use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_permissions::cost;
use erp_procurement::PurchaseDataScope;
use erp_supply::OfferingAccess;
use persistence_core::{Executor, NoTransaction};

use crate::data_transfer::{TransferKind, TransferReader};
mod error;
mod invoice;
mod payment;

use erp_query_error::{Error, Result};
use erp_read_purchase::purchase_center::PurchaseOrderReadService;
use erp_read_reporting::actual_profit_loss::{ActualProfitLossReadModel, ProfitLossAccess};
use erp_read_reporting::customer_quality::CustomerQualityReadModel;
use erp_read_supplier::supplier_center::{MongoOfferingProcurementOwners, SupplierOfferingReadService};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// 已绑定客户范围的敏感导出资料，克隆后随同一事务快照交付。
#[derive(Clone)]
pub struct ExportProfileAccess {
    pub db: mongodb::Database,
    pub authorization: Arc<erp_identity::AuthorizationService>,
    pub sensitive_data: Arc<erp_party::SensitiveDataCodec>,
    pub customer: erp_customer::CustomerAccess,
}

/// 文件导出调度与任务快照复核所使用的正式服务。
pub struct TransferReads {
    pub profile: ExportProfileAccess,
    pub funds: erp_read_finance::finance::funds_scope::FundsAccess,
    pub payments: erp_finance_posting::finance_posting::payable::PurchasePaymentRequestProcess,
    pub work_item_auth: Arc<dyn erp_workflow::ports::work_item_authorization::WorkItemAuthorizationReadPort>,
    pub sales: erp_read_sales_order::sales_center::order::SalesOrderReadService,
    pub contracts: erp_contract::ContractService,
    pub customers: erp_customer::CustomerService,
    pub inventory: erp_inventory::InventoryService,
    pub suppliers: erp_supplier::SupplierService,
    pub supplier_orders: erp_read_supplier::supplier_center::SupplierFulfillmentListReadService,
    pub catalog: erp_read_catalog::catalog_center::CatalogCenterReadService,
}
fn input<T: DeserializeOwned>(value: &Value) -> Result<T> {
    serde_json::from_value({
        let mut value = value.clone();
        if let Some(map) = value.as_object_mut() {
            for key in ["source", "resource", "_filters", "work_item_ids"] {
                map.remove(key);
            }
        }
        value
    })
    .map_err(|_| error::invalid_task_query())
}
fn output<T: Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|_| error::task_query_encoding_failed())
}
#[async_trait]
impl TransferReader for TransferReads {
    async fn page(&self, kind: TransferKind, query: &Value, actor: &AuditActor) -> crate::Result<Value> {
        self.read_page(kind, query, actor).await.map_err(Into::into)
    }
    async fn page_with(
        &self,
        kind: TransferKind,
        query: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> crate::Result<Value> {
        self.read_page_with(kind, query, actor, executor).await.map_err(Into::into)
    }
    async fn linked_invoice_request(
        &self,
        work_item_id: &str,
        receivable_account_id: &str,
        reveal: bool,
        actor: &AuditActor,
    ) -> crate::Result<Option<Value>> {
        invoice::linked_request(self, work_item_id, receivable_account_id, reveal, actor)
            .await
            .map_err(Into::into)
    }
    async fn invoice_request_enrichment(
        &self,
        request_id: &str,
        reveal: bool,
        actor: &AuditActor,
    ) -> crate::Result<Option<Value>> {
        invoice::request_enrichment(self, request_id, reveal, actor).await.map_err(Into::into)
    }
    async fn payment_task_detail(
        &self,
        task: &Value,
        reveal: bool,
        actor: &AuditActor,
    ) -> crate::Result<Value> {
        payment::task_detail(self, task, reveal, actor).await.map_err(Into::into)
    }
    async fn report(&self, kind: TransferKind, query: &Value, actor: &AuditActor) -> crate::Result<Value> {
        self.read_report(kind, query, actor).await.map_err(Into::into)
    }
}
impl TransferReads {
    async fn read_page(&self, kind: TransferKind, query: &Value, actor: &AuditActor) -> Result<Value> {
        use TransferKind::*;
        match kind {
            SalesOrders => output(self.sales.sales_order_export_page(&input(query)?, actor).await?),
            PurchaseOrders => output(
                PurchaseOrderReadService::new(
                    self.profile.db.clone(),
                    self.profile.authorization.clone(),
                    PurchaseDataScope::shared(self.profile.db.clone(), self.profile.authorization.clone()),
                )
                .purchase_order_list(&input(query)?, actor)
                .await?,
            ),
            Contracts => output(self.contracts.contract_list(&input(query)?, actor).await?),
            Customers => output(self.customers.customer_list(&input(query)?, actor).await?),
            InventoryBalance => output(self.inventory.stock_balance_list(&input(query)?, actor).await?),
            InventoryMovement => output(self.inventory.stock_movement_list(&input(query)?, actor).await?),
            InventoryAdjustment => output(self.inventory.stock_adjustment_list(&input(query)?, actor).await?),
            InventoryReservation => {
                output(self.inventory.stock_reservation_list(&input(query)?, actor).await?)
            },
            SupplierOrders => {
                output(self.supplier_orders.supplier_fulfillment_order_list(&input(query)?, actor).await?)
            },
            InvoiceRequests => output(self.funds.request_list_scoped(&input(query)?, actor).await?),
            InvoiceRequestsExcel => invoice::request_page(self, query, actor).await,
            WorkbenchInvoiceExecutionExcel => invoice::task_page(self, query, actor).await,
            WorkbenchPaymentExecutionExcel => payment::task_page(self, query, actor).await,
            Receivables | SupplierPayables => funds(self, kind, query, actor).await,
            SupplierQuoteArchive | SupplierQuotePreview | ProductPoolExcel => {
                Err(error::task_scope_required())
            },
            MasterData => master(self, query, actor).await,
            _ => Err(error::task_not_list_query()),
        }
    }
    async fn read_report(&self, kind: TransferKind, query: &Value, actor: &AuditActor) -> Result<Value> {
        match kind {
            TransferKind::ProfitLoss => {
                let can_drill_cost = self
                    .profile
                    .authorization
                    .has_permission(actor, &cost::ENTRY_DETAIL, &mut NoTransaction)
                    .await?;
                output(
                    ActualProfitLossReadModel::new(
                        self.profile.db.clone(),
                        self.profile.authorization.clone(),
                    )
                    .export(input(query)?, ProfitLossAccess { can_drill_cost }, actor)
                    .await?,
                )
            },
            TransferKind::CustomerQualityCurrent => {
                output(quality(self).export_current(input(query)?, actor).await?)
            },
            TransferKind::CustomerQualityHistory => {
                output(quality(self).export_history(input(query)?, actor).await?)
            },
            _ => Err(error::task_not_business_report()),
        }
    }
}
fn quality(state: &TransferReads) -> CustomerQualityReadModel {
    CustomerQualityReadModel::new(
        state.profile.db.clone(),
        state.profile.authorization.clone(),
        state.profile.customer.clone(),
    )
}
async fn master(state: &TransferReads, query: &Value, actor: &AuditActor) -> Result<Value> {
    match query["resource"].as_str() {
        Some("supplier") => output(state.suppliers.supplier_list(&input(query)?, actor).await?),
        Some("product") => output(state.catalog.product_list(&input(query)?, actor).await?),
        Some("sellable") => Err(error::product_pool_task_scope_required()),
        _ => Err(error::unknown_master_data_directory()),
    }
}
async fn funds(
    state: &TransferReads,
    kind: TransferKind,
    query: &Value,
    actor: &AuditActor,
) -> Result<Value> {
    let service = &state.funds;
    let view = query["view"].as_str();
    let mut filtered = query.clone();
    if let Some(map) = filtered.as_object_mut() {
        map.remove("view");
    }
    let query = &filtered;
    match (kind, view) {
        (TransferKind::Receivables, Some("receivable")) => {
            output(service.receivable_account_list_scoped(&input(query)?, actor).await?)
        },
        (TransferKind::Receivables, Some("receipt")) => {
            output(service.customer_receipt_list_scoped(&input(query)?, actor).await?)
        },
        (TransferKind::Receivables, Some("sales_invoice")) => {
            output(service.invoice_list_scoped(&input(query)?, actor).await?)
        },
        (TransferKind::SupplierPayables, Some("payable")) => {
            output(service.payable_account_list_scoped(&input(query)?, actor).await?)
        },
        (TransferKind::SupplierPayables, Some("payment")) => {
            output(service.supplier_payment_list_scoped(&input(query)?, actor).await?)
        },
        (TransferKind::SupplierPayables, Some("allocation")) => {
            output(service.purchase_invoice_allocation_list_scoped(&input(query)?, actor).await?)
        },
        _ => Err(error::unknown_funds_view()),
    }
}

impl TransferReads {
    // 为商品池和报价任务导出沿原功能资格快照分页，继续执行对应业务数据范围校验。
    async fn read_page_with(
        &self,
        kind: TransferKind,
        query: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Value> {
        match kind {
            TransferKind::ProductPoolExcel => {
                output(self.catalog.sellable_sku_export_page_with(&input(query)?, actor, executor).await?)
            },
            TransferKind::MasterData if query["resource"] == "sellable" => {
                self.product_page(query, actor, executor).await
            },
            TransferKind::SupplierQuoteArchive | TransferKind::SupplierQuotePreview => {
                if query["source"] == "products" {
                    self.product_page(query, actor, executor).await
                } else {
                    self.quote_page(query, actor, executor).await
                }
            },
            _ => Err(error::task_scope_pagination_unsupported()),
        }
    }

    // 导出商品页时在同一次业务读取中检查商品资格并取得分页、总数及供应商编号。
    async fn product_page(
        &self,
        query: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Value> {
        output(self.catalog.sellable_sku_list_with(&input(query)?, actor, executor).await?)
    }

    // 导出报价时在原授权快照读取相关供给，保持成本字段按既有资格脱敏。
    async fn quote_page(
        &self,
        query: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Value> {
        let mut page = SupplierOfferingReadService::new(
            self.profile.db.clone(),
            OfferingAccess::new(self.profile.db.clone(), self.profile.authorization.clone()),
            MongoOfferingProcurementOwners::shared(self.profile.db.clone()),
        )
        .list_with(&input(query)?, actor, executor)
        .await?;
        for item in &mut page.data.page.items {
            item.redact_costs();
        }
        output(page)
    }
}
