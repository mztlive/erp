//! Catalog baseline and deterministic worker scheduling for signed callback tests.

use super::*;
#[path = "supplier_fixture_refund.rs"]
mod refund;
use erp_approval_runtime::workflow::work_item_service;
use erp_core::common::time::{BusinessDate, Instant};
use erp_identity::repository::portal::{PortalBindingRepositoryExt, PortalIdentityExt};
use erp_supply::api_order::{ApiOrderExt, for_purchase};
use erp_supply::catalog_adoption::BatchAdoptionExt;
use erp_supply::entity::supplier_catalog::{SourceServiceRegions, SupplierCatalogItem};
use erp_supply::entity::supplier_fulfillment::FulfillmentStatus;
use erp_supply::ports::connector::SupplierConnector;
use erp_supply::ports::connector::common::{Lookup, SupplierSku};
use erp_supply::repository::supplier_catalog::SupplierCatalogExt;
use erp_supply::repository::{SupplierFulfillmentExt, SupplierOfferingExt};
use erp_support::{
    BackgroundJob, BackgroundJobData, BackgroundJobId, BulkJobExt, JobType, SUPPLIER_CATALOG_SYNC_JOB_TYPE,
};

const PRODUCT: &str = "product-1";
const SPEC: &str = "spec-1";

pub(super) async fn seed(
    db: &mongodb::Database,
    wiring: &SupplierWiring,
    conn: &SupplierApiConnection,
    actor: &str,
    variants: bool,
) -> Result<()> {
    let runtime = wiring.dangaoshushu_runtime().ok_or("fixture needs configured Dangaoshushu runtime")?;
    let connector = runtime.tracking_connector(conn).map_err(|error| error.summary)?;
    let members = if variants {
        &[(PRODUCT, SPEC), (PRODUCT, "spec-2"), ("product-2", "spec-3")][..]
    } else {
        &[(PRODUCT, SPEC)][..]
    };
    seed_members(db, conn, actor, &connector, members).await
}

pub(super) async fn seed_members(
    db: &mongodb::Database,
    conn: &SupplierApiConnection,
    actor: &str,
    connector: &dyn SupplierConnector,
    members: &[(&str, &str)],
) -> Result<()> {
    let job = BackgroundJob::new(
        BackgroundJobId::new(id_generator::next_id()),
        BackgroundJobData {
            job_no: "IT-SUPPLIER-CATALOG-ORIGINAL".into(),
            job_type: JobType::Sync,
            domain_job_type: Some(SUPPLIER_CATALOG_SYNC_JOB_TYPE.into()),
            domain_job_id: Some(conn.base.id.clone()),
            selection_snapshot_id: None,
            requested_by: actor.into(),
            request_id: "it-original-catalog-observation".into(),
            input_file_asset_id: None,
            result_file_asset_id: None,
            total_count: 1,
        },
    )?;
    db.background_jobs().create(&job, &mut NoTransaction).await?;
    let source = connector.offers().ok_or("fixture connector has no catalog offer port")?;
    for (product, spec) in members {
        let lookup = source
            .offer(&SupplierSku { product_id: Some((*product).into()), spec_id: (*spec).into() })
            .await
            .map_err(|error| error.summary)?;
        let Lookup::Found(snapshot) = lookup else {
            return Err("initial upstream fixture quote omitted".into());
        };
        let item =
            SupplierCatalogItem::observed(&conn.base.id, conn.supplier_id.as_ref(), &job.base.id, snapshot)?;
        db.supplier_catalog_items().create(&item, &mut NoTransaction).await?;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AdoptionPhase {
    Prepare,
    Work,
    Execute,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ApiOrderPhase {
    Read,
    Execute,
    Tracking,
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub(crate) enum CatalogCommand {
    Link { offering_id: String, sku_no: String, product_id: String },
    Tick { price_cents: usize, fail: bool, due: bool },
    PrepareAdoption { batch_id: String, phase: Option<AdoptionPhase> },
    VendorCatalog { attributes_updated: bool, unavailable: bool, city: usize },
    SeedCatalogRegions,
    ReceiptStore { fails: bool },
    RecordCompletedOrder { order_id: String },
    SettlementPayable { order_id: String, item_id: String, statement_id: String },
    ApiOrderTransport { options: order_transport::Options },
    HealthAuthentication { fails: bool, job_id: String },
    AgePortalBinding { account_id: String },
    ApiOrderWorker { purchase_id: String, phase: ApiOrderPhase, due: bool },
}

pub(crate) async fn fixture_command(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
    Json(command): Json<CatalogCommand>,
) -> Response {
    if let Some(response) = state.unauthorized_control(&headers) {
        return response;
    }
    state.touch();
    let (slot, state_app, wiring, fixture) = {
        let mut leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
        let Some(lease) = leases.get_mut(&lease_id) else {
            return (StatusCode::NOT_FOUND, JsonError("unknown lease")).into_response();
        };
        let Some(fixture) = lease.supplier_fixture.clone() else {
            return (StatusCode::NOT_FOUND, JsonError("supplier fixture not initialized")).into_response();
        };
        lease.last_active = std::time::Instant::now();
        (lease.slot_idx, lease.app.worker_state(), lease.app.supplier_wiring(), fixture)
    };
    let db = state.client.database(&state.trackers[slot].db_name);
    let result = match command {
        CatalogCommand::Link { offering_id, sku_no, product_id } => {
            link(&db, &fixture, &offering_id, sku_no, product_id).await
        },
        CatalogCommand::Tick { price_cents, fail, due } => {
            fixture.calls.catalog_price_cents.store(price_cents, Ordering::Relaxed);
            fixture.calls.catalog_failed.store(fail, Ordering::Relaxed);
            async {
                if due {
                    make_due(&db, &fixture).await?;
                }
                let process = wiring
                    .services(state_app.application())
                    .supplier_catalog_callback_process()
                    .ok_or("catalog callback consumer not configured")?;
                Ok(json!({"processed":process.run_once().await?}))
            }
            .await
        },
        CatalogCommand::PrepareAdoption { batch_id, phase } => {
            async {
                let batch = db
                    .catalog_adoption_batches()
                    .find_by_id(&batch_id, &mut NoTransaction)
                    .await?
                    .ok_or("catalog adoption batch missing")?;
                if batch.connection_id != fixture.connection_id {
                    return Err("catalog adoption batch does not belong to the test connection".into());
                }
                let app = state_app.application();
                let work_items = work_item_service(app.db(), app.rbac(), app.authorization());
                let services = erp_supplier_catalog::wiring::catalog_services(
                    app.db(),
                    app.authorization(),
                    Arc::new(work_items),
                );
                let process = wiring.services(app).supplier_catalog_adoption_process(services)?;
                match phase.unwrap_or(AdoptionPhase::Prepare) {
                    AdoptionPhase::Prepare => process.prepare_batch(&batch_id).await?,
                    AdoptionPhase::Work => process.process_batch_work(&batch_id).await?,
                    AdoptionPhase::Execute => { process.process_batch(&batch_id).await?; },
                }
                Ok(json!({"prepared":true}))
            }
            .await
        },
        CatalogCommand::VendorCatalog { attributes_updated, unavailable, city } => {
            fixture.calls.catalog_attributes_updated.store(attributes_updated, Ordering::Relaxed);
            fixture.calls.catalog_unavailable.store(unavailable, Ordering::Relaxed);
            fixture.calls.catalog_city.store(city, Ordering::Relaxed);
            Ok(json!({"configured":true}))
        },
        CatalogCommand::SeedCatalogRegions => {
            async {
                let connection = db.supplier_api_connections().find_by_id(&fixture.connection_id,&mut NoTransaction).await?
                    .ok_or("supplier connection fixture missing")?;
                let runtime = wiring.dangaoshushu_runtime().ok_or("source regions fixture requires Dangaoshushu")?;
                let connector = runtime.tracking_connector(&connection).map_err(|error| error.summary)?;
                let areas = connector.service_areas().ok_or("supplier source region capability is absent")?;
                let requested_at = Instant::now();
                let snapshot = areas.regions(&SupplierSku {product_id:Some(PRODUCT.into()),spec_id:SPEC.into()}).await.map_err(|error| error.summary)?;
                let regions = SourceServiceRegions::queried(snapshot, requested_at)?;
                let repo = db.supplier_catalog_items();
                let id = SupplierCatalogItem::source_id(&fixture.connection_id, PRODUCT, SPEC);
                let mut item = repo.find_by_id(&id,&mut NoTransaction).await?.ok_or("expected configured supplier catalog item")?;
                if item.source_service_regions.is_some() {
                    return Err("the original source-region observation is already present".into());
                }
                item.apply_service_regions(regions)?;
                repo.update(&mut item,&mut NoTransaction).await?;
                Ok(json!({"source_service_regions":item.source_service_regions}))
            }.await
        },
        CatalogCommand::ReceiptStore { fails } => {
            async {
                let validator = if fails { doc! {"__erp_it_ignored_validation_marker":true} } else { doc! {} };
                db.run_command(doc! {"collMod":"supplier_callback_receipts","validator":validator,"validationLevel":"strict","validationAction":"error"}).await?;
                Ok(json!({"configured":true}))
            }.await
        },
        CatalogCommand::HealthAuthentication { fails, job_id } => {
            async {
                let run = db.supplier_api().health_run_for_job(&job_id,&mut NoTransaction).await?
                    .ok_or("missing queued authentication check for this lease")?;
                if run.connection_id.as_ref() != fixture.connection_id || run.check_type != SupplierHealthCheckType::Authentication {
                    return Err("health fixture may only advance the current connection authentication run".into());
                }
                fixture.calls.health_auth_failure.store(fails,Ordering::Relaxed);
                wiring.services(state_app.application()).supplier_connection_execution_process().process_due_health_job().await?;
                let result = db.supplier_api().health_run_for_job(&job_id,&mut NoTransaction).await?
                    .ok_or("authentication run disappeared")?;
                Ok(json!({"run_id":result.base.id,"status":result.status,"error_code":result.error_code}))
            }.await
        },
        CatalogCommand::AgePortalBinding { account_id } => {
            async {
                let connection = db.supplier_api_connections().find_by_id(&fixture.connection_id,&mut NoTransaction).await?
                    .ok_or("supplier connection fixture missing")?;
                let repo = db.portal_bindings();
                let mut binding = repo.binding_for_account(&account_id,&mut NoTransaction).await?
                    .ok_or("expected an existing test portal binding")?;
                if binding.supplier_id != connection.supplier_id.as_ref() || !binding.active || binding.base.version != 1 {
                    return Err("portal binding fixture must belong to the current test supplier and start at version one".into());
                }
                binding.update(binding.base.version,binding.role,binding.active,binding.created_by.clone())?;
                repo.update(&mut binding,&mut NoTransaction).await?;
                Ok(json!({"binding_version":binding.base.version}))
            }.await
        },
        CatalogCommand::ApiOrderTransport { options } => {
            if let Some(orders) = &fixture.calls.orders {
                *orders.options.lock().unwrap_or_else(|error| error.into_inner()) = options;
                Ok(json!({"configured":true}))
            } else {
                Err("local API orders transport is not enabled for this lease".into())
            }
        },
        CatalogCommand::ApiOrderWorker { purchase_id, phase, due } => {
            async {
                let orders = fixture.calls.orders.as_ref();
                if orders.is_none() && fixture.calls.jd_oauth.is_none() {
                    return Err("local API orders transport is not enabled for this lease".into());
                }
                let rows = for_purchase(&db,&purchase_id,None,&mut NoTransaction).await?;
                if rows.is_empty() || rows.iter().any(|order| order.connection_id != fixture.connection_id) {
                    return Err("no authoritative execution rows for the test purchase and connection".into());
                }
                let services = wiring.services(state_app.application());
                let processed = match phase {
                    ApiOrderPhase::Read => 0,
                    ApiOrderPhase::Execute => {
                        if due {
                            for mut row in rows {
                                row.next_run_at = Instant::now();
                                db.supplier_api_order_executions().update(&mut row,&mut NoTransaction).await?;
                            }
                        }
                        services.supplier_api_order_process().ok_or("API order worker is not configured")?.run_once().await?
                    },
                    ApiOrderPhase::Tracking => {
                        let process = services.supplier_order_tracking_process().ok_or("tracking worker is not configured")?;
                        if due {
                            make_due(&db, &fixture).await?;
                        }
                        process.run_callbacks().await?;
                        let tracked = process.poll_due().await?;
                        if due {
                            make_due(&db, &fixture).await?;
                        }
                        process.run_callbacks().await?;
                        tracked
                    },

                };
                let current = for_purchase(&db,&purchase_id,None,&mut NoTransaction).await?;
                let projection = current.iter().map(|row| json!({
                    "order_id":row.base.id,"version":row.base.version,"stage":row.stage,
                    "blocker":row.blocker,"next_run_at":row.next_run_at.unix_secs(),
                    "source_lines":row.source_lines,
                })).collect::<Vec<_>>();
                Ok(json!({"executions":projection,"processed":processed,
                    "create_calls":orders.map_or(0, |calls| calls.calls.load(Ordering::Relaxed)),
                    "query_calls":orders.map_or(0, |calls| calls.queries.load(Ordering::Relaxed))}))
            }.await
        },
        CatalogCommand::RecordCompletedOrder { order_id } => {
            async {
                let mut order = db.supplier_fulfillment_orders().find_by_id(&order_id, &mut NoTransaction).await?.ok_or("supplier order fixture missing")?;
                if order.connection_id.as_ref() != fixture.connection_id {
                    return Err("supplier order does not belong to the test connection".into());
                }
                for status in [FulfillmentStatus::Fulfilling, FulfillmentStatus::Shipped, FulfillmentStatus::Completed] {
                    order.advance_fulfillment(status)?;
                }
                db.supplier_fulfillment_orders().update(&mut order, &mut NoTransaction).await?;
                Ok(json!({"completed_at":order.confirmed_completed_at()?.map(|at| at.unix_secs()),"completed_date":BusinessDate::today().to_string()}))
            }.await
        },
        CatalogCommand::SettlementPayable { order_id, item_id, statement_id } => {
            refund::read_payable(&db,&fixture,&order_id,&item_id,&statement_id).await
        },
    };
    match result {
        Ok(value) => json_response(StatusCode::OK, json!({"ok":true,"data":value})),
        Err(error) => {
            json_response(StatusCode::INTERNAL_SERVER_ERROR, json!({"ok":false,"error":error.to_string()}))
        },
    }
}

async fn link(
    db: &mongodb::Database,
    fixture: &Fixture,
    offering_id: &str,
    sku_no: String,
    product_id: String,
) -> Result<Value> {
    let offering = db
        .supplier_offerings()
        .find_by_id(offering_id, &mut NoTransaction)
        .await?
        .ok_or("offering fixture missing")?;
    if offering.source_connection_id.as_ref().is_none_or(|id| id.as_ref() != fixture.connection_id) {
        return Err("offering does not belong to the test supplier connection".into());
    }
    let id = SupplierCatalogItem::source_id(&fixture.connection_id, PRODUCT, SPEC);
    let mut item = db
        .supplier_catalog_items()
        .find_by_id(&id, &mut NoTransaction)
        .await?
        .ok_or("initial catalog fixture missing")?;
    item.record_adoption(
        item.base.version,
        offering.sku_id.to_string(),
        sku_no,
        product_id,
        offering_id.into(),
    )?;
    db.supplier_catalog_items().update(&mut item, &mut NoTransaction).await?;
    Ok(json!({"catalog_id":id}))
}

async fn make_due(db: &mongodb::Database, fixture: &Fixture) -> Result<()> {
    let mut receipts = db
        .supplier_callback_receipts()
        .find_many(doc! {"connection_id":&fixture.connection_id,"status":"received"}, &mut NoTransaction)
        .await?;
    for receipt in &mut receipts {
        if receipt.processing_error.is_some() {
            receipt.next_attempt_at = Some(Instant::now());
            db.supplier_callback_receipts().update(receipt, &mut NoTransaction).await?;
        }
    }
    Ok(())
}
