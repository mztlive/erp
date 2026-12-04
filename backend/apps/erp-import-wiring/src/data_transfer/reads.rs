use application_core::AuditActor;
use async_trait::async_trait;
use erp_app::wiring::{customer_access, funds_access};
use erp_approval_runtime::sales_materials::revision_materials;
use erp_data_import::data_transfer::{TransferKind, TransferReader};
use erp_permissions::cost;
use erp_procurement::PurchaseDataScope;
use erp_supply::OfferingAccess;
use persistence_core::{Executor, NoTransaction};
mod error;
mod invoice;
mod payment;
use erp_app::wiring::Application;
use erp_read_purchase::purchase_center::PurchaseOrderReadService;
use erp_read_reporting::actual_profit_loss::{ActualProfitLossReadModel, ProfitLossAccess};
use erp_read_reporting::customer_quality::CustomerQualityReadModel;
use erp_read_supplier::supplier_center::{MongoOfferingProcurementOwners, SupplierOfferingReadService};
use error::{ReadError as Error, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

pub struct Reads(pub Application);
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
    .map_err(|_| Error::invalid_task_query())
}
fn output<T: Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|_| Error::task_query_encoding_failed())
}
#[async_trait]
impl TransferReader for Reads {
    async fn page(
        &self,
        kind: TransferKind,
        query: &Value,
        actor: &AuditActor,
    ) -> erp_data_import::Result<Value> {
        self.read_page(kind, query, actor).await.map_err(Into::into)
    }
    async fn page_with(
        &self,
        kind: TransferKind,
        query: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> erp_data_import::Result<Value> {
        self.read_page_with(kind, query, actor, executor).await.map_err(Into::into)
    }
    async fn linked_invoice_request(
        &self,
        work_item_id: &str,
        receivable_account_id: &str,
        reveal: bool,
        actor: &AuditActor,
    ) -> erp_data_import::Result<Option<Value>> {
        invoice::linked_request(&self.0, work_item_id, receivable_account_id, reveal, actor)
            .await
            .map_err(Into::into)
    }
    async fn invoice_request_enrichment(
        &self,
        request_id: &str,
        reveal: bool,
        actor: &AuditActor,
    ) -> erp_data_import::Result<Option<Value>> {
        invoice::request_enrichment(&self.0, request_id, reveal, actor).await.map_err(Into::into)
    }
    async fn payment_task_detail(
        &self,
        task: &Value,
        reveal: bool,
        actor: &AuditActor,
    ) -> erp_data_import::Result<Value> {
        payment::task_detail(&self.0, task, reveal, actor).await.map_err(Into::into)
    }
    async fn report(
        &self,
        kind: TransferKind,
        query: &Value,
        actor: &AuditActor,
    ) -> erp_data_import::Result<Value> {
        self.read_report(kind, query, actor).await.map_err(Into::into)
    }
}
impl Reads {
    async fn read_page(&self, kind: TransferKind, query: &Value, actor: &AuditActor) -> Result<Value> {
        use TransferKind::*;
        let state = &self.0;
        match kind {
            SalesOrders => sales(state, query, actor).await,
            PurchaseOrders => output(
                PurchaseOrderReadService::new(
                    state.db(),
                    state.authorization(),
                    PurchaseDataScope::shared(state.db(), state.authorization()),
                    revision_materials,
                    state.procurement_coverage(),
                )
                .purchase_order_list(&input(query)?, actor)
                .await?,
            ),
            Contracts => output(state.contract_service().contract_list(&input(query)?, actor).await?),
            Customers => output(state.customer_service().customer_list(&input(query)?, actor).await?),
            InventoryBalance => {
                output(state.inventory_service().stock_balance_list(&input(query)?, actor).await?)
            },
            InventoryMovement => {
                output(state.inventory_service().stock_movement_list(&input(query)?, actor).await?)
            },
            InventoryAdjustment => {
                output(state.inventory_service().stock_adjustment_list(&input(query)?, actor).await?)
            },
            InventoryReservation => {
                output(state.inventory_service().stock_reservation_list(&input(query)?, actor).await?)
            },
            SupplierOrders => output(
                state
                    .supplier_fulfillment_list_read_service()
                    .supplier_fulfillment_order_list(&input(query)?, actor)
                    .await?,
            ),
            InvoiceRequests => output(
                funds_access(state.db(), state.authorization())
                    .request_list_scoped(&input(query)?, actor)
                    .await?,
            ),
            InvoiceRequestsExcel => invoice::request_page(state, query, actor).await,
            WorkbenchInvoiceExecutionExcel => invoice::task_page(state, query, actor).await,
            WorkbenchPaymentExecutionExcel => payment::task_page(state, query, actor).await,
            Receivables | SupplierPayables => funds(state, kind, query, actor).await,
            SupplierQuoteArchive | SupplierQuotePreview | ProductPoolExcel => {
                Err(Error::task_scope_required())
            },
            MasterData => master(state, query, actor).await,
            _ => Err(Error::task_not_list_query()),
        }
    }
    async fn read_report(&self, kind: TransferKind, query: &Value, actor: &AuditActor) -> Result<Value> {
        let state = &self.0;
        match kind {
            TransferKind::ProfitLoss => {
                let can_drill_cost = state
                    .authorization()
                    .has_permission(actor, &cost::ENTRY_DETAIL, &mut NoTransaction)
                    .await?;
                output(
                    ActualProfitLossReadModel::new(state.db(), state.authorization())
                        .export(input(query)?, ProfitLossAccess { can_drill_cost }, actor)
                        .await?,
                )
            },
            TransferKind::CustomerQualityCurrent => {
                output(quality(state).export_current(input(query)?, actor).await?)
            },
            TransferKind::CustomerQualityHistory => {
                output(quality(state).export_history(input(query)?, actor).await?)
            },
            _ => Err(Error::task_not_business_report()),
        }
    }
}
fn quality(state: &Application) -> CustomerQualityReadModel {
    CustomerQualityReadModel::new(
        state.db(),
        state.authorization(),
        customer_access(state.db(), state.authorization()),
    )
}
async fn master(state: &Application, query: &Value, actor: &AuditActor) -> Result<Value> {
    match query["resource"].as_str() {
        Some("supplier") => output(state.supplier_service().supplier_list(&input(query)?, actor).await?),
        Some("product") => output(state.catalog_center().product_list(&input(query)?, actor).await?),
        Some("sellable") => Err(Error::product_pool_task_scope_required()),
        _ => Err(Error::unknown_master_data_directory()),
    }
}
async fn funds(state: &Application, kind: TransferKind, query: &Value, actor: &AuditActor) -> Result<Value> {
    let service = funds_access(state.db(), state.authorization());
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
        _ => Err(Error::unknown_funds_view()),
    }
}

impl Reads {
    // 为商品池和报价任务导出沿原功能资格快照分页，继续执行对应业务数据范围校验。
    async fn read_page_with(
        &self,
        kind: TransferKind,
        query: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Value> {
        match kind {
            TransferKind::ProductPoolExcel => output(
                self.0
                    .catalog_center()
                    .sellable_sku_export_page_with(&input(query)?, actor, executor)
                    .await?,
            ),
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
            _ => Err(Error::task_scope_pagination_unsupported()),
        }
    }

    // 导出商品页时在同一次业务读取中检查商品资格并取得分页、总数及供应商编号。
    async fn product_page(
        &self,
        query: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Value> {
        output(self.0.catalog_center().sellable_sku_list_with(&input(query)?, actor, executor).await?)
    }

    // 导出报价时在原授权快照读取相关供给，保持成本字段按既有资格脱敏。
    async fn quote_page(
        &self,
        query: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Value> {
        let state = &self.0;
        let mut page = SupplierOfferingReadService::new(
            state.db(),
            OfferingAccess::new(state.db(), state.authorization()),
            MongoOfferingProcurementOwners::shared(state.db()),
        )
        .list_with(&input(query)?, actor, executor)
        .await?;
        for item in &mut page.data.page.items {
            item.redact_costs();
        }
        output(page)
    }
}

async fn sales(state: &Application, query: &Value, actor: &AuditActor) -> Result<Value> {
    output(state.sales_order_read().sales_order_export_page(&input(query)?, actor).await?)
}
