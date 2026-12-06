//! Per-lease supplier boundary substitutes. ERP requests still use the production router.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use erp_connector_dangaoshushu::DangaoshushuRuntime;
use erp_connector_dangaoshushu::transport::{Request as VendorRequest, Transport};
use erp_core::ids::{SupplierAccountId, SupplierApiConnectionId};
use erp_integration::repository::SupplierCallbackExt;
use erp_supplier_wiring::SupplierWiring;
use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::entity::supplier_api::{
    SupplierApiCapabilityCode, SupplierApiConnection, SupplierApiConnectionData, SupplierApiConnectionStatus,
    SupplierConnectorType, SupplierHealthCheckType,
};
use erp_supply::entity::supplier_fulfillment::{
    SupplierFulfillmentOrder, SupplierOrderAction, SupplierOrderActionType,
};
use erp_supply::ports::connector::common::{ConnectorError, ConnectorResult};
use erp_supply::ports::supplier_api_gateway::{ClassifiedError, SupplierApiGateway};
use erp_supply::ports::supplier_gateway::{DispatchOutcome, InvestigationOutcome, SupplierGateway};
use erp_supply::ports::supplier_reference_registry::{
    ResolvedSupplierReference, SupplierReferenceKind, SupplierReferenceRegistry, SupplierReferenceTarget,
};
use erp_supply::repository::SupplierApiExt;
use mongodb::bson::doc;
use persistence_core::NoTransaction;
use serde::Deserialize;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use super::{HostState, JsonError, Result, json_response};

#[path = "supplier_fixture_catalog.rs"]
pub(super) mod catalog;

#[path = "supplier_fixture_jd.rs"]
mod jd;

#[path = "supplier_fixture_order_transport.rs"]
mod order_transport;

const CHANNEL: &str = "erp-it-dgss-channel";
const TEST_KEY: &str = "erp-it-dgss-test-signing-key";
const EXTERNAL_ORDER: &str = "ERP-IT-VENDOR-ORDER";

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Mode {
    Legacy,
    LegacyUnknown,
    LegacyRecoverable,
    LegacyUnconfigured,
    Callbacks,
    Healthy,
    Catalog,
    CatalogVariants,
    PurchaseOrders,
    JdVop,
    JdAddresses,
    BusinessProfile,
}

#[derive(Deserialize)]
pub(super) struct Setup {
    mode: Mode,
    supplier_id: String,
    actor_id: String,
}

#[derive(Clone)]
pub(super) struct Fixture {
    connection_id: String,
    calls: Arc<Calls>,
}

#[derive(Default)]
struct Calls {
    place: AtomicUsize,
    cancel: AtomicUsize,
    refund: AtomicUsize,
    query: AtomicUsize,
    callback_reads: AtomicUsize,
    catalog_price_cents: AtomicUsize,
    catalog_failed: std::sync::atomic::AtomicBool,
    legacy_unknown: bool,
    legacy_recoverable: bool,
    authentication_succeeds: bool,
    health_auth_failure: std::sync::atomic::AtomicBool,
    catalog_variants: bool,
    catalog_attributes_updated: std::sync::atomic::AtomicBool,
    catalog_unavailable: std::sync::atomic::AtomicBool,
    catalog_city: AtomicUsize,
    orders: Option<order_transport::Orders>,
    jd_oauth: Option<Arc<jd::OAuthFixture>>,
    profile_reference: Option<ProfileReference>,
}

struct ProfileReference {
    connection_id: String,
    supplier_id: String,
    ticket: String,
    expires_at: i64,
}

impl SupplierGateway for Calls {
    fn dispatch<'a>(
        &'a self,
        action: &'a SupplierOrderAction,
        order: &'a SupplierFulfillmentOrder,
        _connection: &'a SupplierApiConnection,
    ) -> Pin<Box<dyn Future<Output = DispatchOutcome> + Send + 'a>> {
        Box::pin(async move {
            let counter = match action.action_type {
                SupplierOrderActionType::Place => &self.place,
                SupplierOrderActionType::Cancel => &self.cancel,
                SupplierOrderActionType::Refund => &self.refund,
                SupplierOrderActionType::Query => &self.query,
            };
            let original_calls = counter.fetch_add(1, Ordering::Relaxed);
            if action.action_type == SupplierOrderActionType::Place
                && (self.legacy_unknown || (self.legacy_recoverable && original_calls == 0))
            {
                return DispatchOutcome::ResultUnknown {
                    summary: "本地测试替身保留原派单待核实".into()
                };
            }
            DispatchOutcome::Succeeded {
                external_request_id: format!("ERP-IT-REQUEST-{}", action.base.id),
                external_order_no: (action.action_type == SupplierOrderActionType::Place).then(|| {
                    if order.fulfillment_order_no == "ERP-IT-FULFILLMENT-ORDER" {
                        EXTERNAL_ORDER.to_owned()
                    } else {
                        format!("{EXTERNAL_ORDER}-{}", order.fulfillment_order_no)
                    }
                }),
            }
        })
    }

    fn investigate<'a>(
        &'a self,
        _action: &'a SupplierOrderAction,
        _order: &'a SupplierFulfillmentOrder,
        _connection: &'a SupplierApiConnection,
    ) -> Pin<Box<dyn Future<Output = InvestigationOutcome> + Send + 'a>> {
        Box::pin(async move {
            self.query.fetch_add(1, Ordering::Relaxed);
            if self.legacy_recoverable && self.place.load(Ordering::Relaxed) == 1 {
                return InvestigationOutcome::VerifiedNoResult {
                    summary: "本地测试供应商确认原派单未形成订单".into(),
                };
            }
            InvestigationOutcome::ResultUnknown { summary: "本地测试原结果待核实".into() }
        })
    }
}

impl SupplierApiGateway for Calls {
    fn health_check<'a>(
        &'a self,
        _connection: &'a SupplierApiConnection,
        _check_type: SupplierHealthCheckType,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<(), ClassifiedError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
}

impl SupplierReferenceRegistry for Calls {
    fn is_available(&self) -> bool {
        true
    }

    fn capabilities(
        &self,
        _target: &SupplierReferenceTarget,
    ) -> std::result::Result<Vec<SupplierApiCapabilityCode>, ClassifiedError> {
        Ok(vec![
            SupplierApiCapabilityCode::Order,
            SupplierApiCapabilityCode::Query,
            SupplierApiCapabilityCode::Cancel,
            SupplierApiCapabilityCode::Refund,
        ])
    }

    fn resolve<'a>(
        &'a self,
        kind: SupplierReferenceKind,
        reference: &'a str,
        target: &'a SupplierReferenceTarget,
    ) -> Pin<
        Box<dyn Future<Output = std::result::Result<ResolvedSupplierReference, ClassifiedError>> + Send + 'a>,
    > {
        Box::pin(async move {
            if let Some(profile) = self.profile_reference.as_ref()
                && kind == SupplierReferenceKind::BusinessProfile
                && target.connector_type == Some(SupplierConnectorType::Dangaoshushu)
                && target.connection_id.as_ref() == profile.connection_id
                && target.supplier_id.as_ref() == profile.supplier_id
                && reference == profile.ticket
                && erp_core::common::time::Instant::now().unix_secs() < profile.expires_at
            {
                return Ok(ResolvedSupplierReference {
                    internal_reference: "config://erp-it/business-profile".into(),
                });
            }
            Err(ClassifiedError {
                class: SupplierFailureClass::CapabilityGap,
                code: "IT_NO_REFERENCE_LOOKUP".into(),
                summary: "传统履约夹具不提供配置目录".into(),
            })
        })
    }
}

#[async_trait]
impl Transport for Calls {
    async fn send(&self, request: VendorRequest) -> ConnectorResult<Value> {
        self.callback_reads.fetch_add(1, Ordering::Relaxed);
        if let Some(orders) = &self.orders
            && let Some(response) = orders.response(&request)
        {
            return response;
        }
        if let VendorRequest::Read { path, parameters } = request {
            let parameter =
                |key| parameters.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str());
            match path {
                "/dsapi/brand/brand_city_lists" if self.authentication_succeeds => {
                    if self.health_auth_failure.load(Ordering::Relaxed) {
                        return Err(ConnectorError {
                            class: SupplierFailureClass::AuthSignature,
                            code: "IT_VENDOR_AUTH_SIGNATURE".into(),
                            summary: "隔离测试供应商拒绝签名校验".into(),
                            retry_after: None,
                        });
                    }
                    return Ok(json!([]));
                },
                "/dsapi/product/get_product_hot_lists" if self.authentication_succeeds => {
                    return Ok(
                        json!({"page":parameter("page"),"size":parameter("size"),"items":[{"id":"product-1","title":"本地目录商品"}]}),
                    );
                },
                "/dsapi/product/get_product_cities_info" if parameter("product_id") == Some("product-1") => {
                    let city = self.catalog_city.load(Ordering::Relaxed).to_string();
                    return Ok(json!([{"city_id":city}]));
                },
                "/dsapi/product/get_product_details" if !self.catalog_failed.load(Ordering::Relaxed) => {
                    let product = parameter("product_id").unwrap_or_default();
                    if product == "product-1" || (product == "product-2" && self.catalog_variants) {
                        let cents = self.catalog_price_cents.load(Ordering::Relaxed);
                        let price = format!("{}.{:02}", cents / 100, cents % 100);
                        let updated = self.catalog_attributes_updated.load(Ordering::Relaxed);
                        let enabled =
                            if self.catalog_unavailable.load(Ordering::Relaxed) { "0" } else { "1" };
                        let spec = |id, name| json!({"id":id,"name":name,"clearing_price":price,"deleted":"0","can_buy":enabled,"stock":if self.orders.is_some() { "500" } else { "5" }});
                        let specs = if product == "product-2" {
                            vec![spec("spec-3", "其他规格")]
                        } else if self.catalog_variants {
                            vec![
                                spec("spec-1", if updated { "补查标准规格" } else { "标准规格" }),
                                spec("spec-2", if updated { "补查加大规格" } else { "加大规格" }),
                            ]
                        } else {
                            vec![spec("spec-1", if updated { "补查标准规格" } else { "标准规格" })]
                        };
                        return Ok(json!({
                            "brand":{"status":"1","id":"it-brand","distribution_rule_id":"it-distribution"},
                            "product":{"id":product,"title":if updated {"补查来源商品"} else {"本地目录商品"},"status":"1","can_buy":"1"},
                            "specs":specs,
                        }));
                    }
                },
                _ => {},
            }
        }
        Err(ConnectorError {
            class: SupplierFailureClass::TransientFailure,
            code: "IT_VENDOR_READ_UNEXPECTED".into(),
            summary: "本地供应商替身没有已登记补查结果".into(),
            retry_after: None,
        })
    }
}

async fn prepare(
    state: &HostState,
    db: mongodb::Database,
    input: Setup,
) -> Result<(Fixture, erp_server::IntegrationApp)> {
    if matches!(input.mode, Mode::JdVop | Mode::JdAddresses) {
        return jd::prepare(state, db, input).await;
    }
    let connection_id = id_generator::next_id();
    let calls = Arc::new(Calls {
        legacy_unknown: matches!(input.mode, Mode::LegacyUnknown),
        legacy_recoverable: matches!(input.mode, Mode::LegacyRecoverable),
        authentication_succeeds: matches!(
            input.mode,
            Mode::Healthy | Mode::CatalogVariants | Mode::PurchaseOrders
        ),
        catalog_variants: matches!(input.mode, Mode::CatalogVariants),
        catalog_city: AtomicUsize::new(2),
        orders: matches!(input.mode, Mode::PurchaseOrders).then(order_transport::Orders::default),
        profile_reference: matches!(input.mode, Mode::BusinessProfile).then(|| ProfileReference {
            connection_id: connection_id.clone(),
            supplier_id: input.supplier_id.clone(),
            ticket: id_generator::next_id(),
            expires_at: erp_core::common::time::Instant::now().unix_secs() + 600,
        }),
        ..Calls::default()
    });
    calls.catalog_price_cents.store(if calls.orders.is_some() { 100 } else { 1000 }, Ordering::Relaxed);
    let wiring = match input.mode {
        Mode::Legacy | Mode::LegacyUnknown | Mode::LegacyRecoverable | Mode::BusinessProfile => {
            SupplierWiring::configured(calls.clone(), calls.clone(), calls.clone())
        },
        Mode::LegacyUnconfigured => SupplierWiring::configured(
            calls.clone(),
            calls.clone(),
            SupplierWiring::fail_closed().fulfillment_gateway(),
        ),
        Mode::Callbacks | Mode::Healthy | Mode::Catalog | Mode::CatalogVariants | Mode::PurchaseOrders => {
            let config: config::DangaoshushuConfig = serde_json::from_value(json!({
                "enabled": true, "base_url": "https://127.0.0.1", "channel_no": CHANNEL,
                "private_key": TEST_KEY, "user_id": "erp-it-dgss-user",
                "spec_units": {"spec-1": "个", "spec-2": "个", "spec-3": "个"}, "city_regions": {"2": if calls.orders.is_some() {"110101"} else {"110100"}, "3": "310100"},
            }))?;
            let runtime =
                DangaoshushuRuntime::with_transport(config, calls.clone()).map_err(|error| error.code)?;
            SupplierWiring::dangaoshushu_fixture(Arc::new(runtime)).map_err(|error| error.code)?
        },
        Mode::JdVop | Mode::JdAddresses => unreachable!(),
    };
    let mut connection = SupplierApiConnection::new(
        SupplierApiConnectionId::new(&connection_id),
        SupplierApiConnectionData {
            supplier_id: SupplierAccountId::new(input.supplier_id),
            connection_code: "erp-it-supplier-fixture".into(),
            connector_type: SupplierConnectorType::Dangaoshushu,
            endpoint_reference: "erp-it-local-vendor".into(),
            credential_reference: None,
            rate_limit_policy: None,
            status: match input.mode {
                Mode::Legacy
                | Mode::LegacyUnknown
                | Mode::LegacyRecoverable
                | Mode::LegacyUnconfigured
                | Mode::Catalog
                | Mode::CatalogVariants
                | Mode::PurchaseOrders => SupplierApiConnectionStatus::Active,
                Mode::Callbacks | Mode::Healthy | Mode::BusinessProfile => {
                    SupplierApiConnectionStatus::Disabled
                },
                Mode::JdVop | Mode::JdAddresses => unreachable!(),
            },
        },
        &input.actor_id,
    )?;
    if matches!(
        input.mode,
        Mode::Callbacks | Mode::Healthy | Mode::Catalog | Mode::CatalogVariants | Mode::PurchaseOrders
    ) {
        let deployment = wiring
            .reference_registry()
            .deployment_config(&SupplierReferenceTarget::from(&connection))
            .map_err(|error| error.code)?;
        connection.apply_deployment(&deployment, &input.actor_id)?;
    }
    db.supplier_api_connections().create(&connection, &mut NoTransaction).await?;
    if matches!(input.mode, Mode::Catalog | Mode::CatalogVariants | Mode::PurchaseOrders) {
        catalog::seed(&db, &wiring, &connection, &input.actor_id, calls.catalog_variants).await?;
        calls.callback_reads.store(0, Ordering::Relaxed);
    }
    let app = erp_server::build_supplier_fixture_app(
        db,
        &state.mongo_uri,
        &state.admin_password,
        state.storage.port,
        wiring,
    )?;
    Ok((Fixture { connection_id, calls }, app))
}

pub(super) async fn setup(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
    Json(input): Json<Setup>,
) -> Response {
    if let Some(response) = state.unauthorized_control(&headers) {
        return response;
    }
    state.touch();
    let slot = {
        let mut leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
        let Some(lease) = leases.get_mut(&lease_id) else {
            return (StatusCode::NOT_FOUND, JsonError("unknown lease")).into_response();
        };
        if lease.supplier_fixture.is_some() {
            return (StatusCode::CONFLICT, JsonError("supplier fixture already initialized")).into_response();
        }
        lease.last_active = std::time::Instant::now();
        lease.slot_idx
    };
    let db = state.client.database(&state.trackers[slot].db_name);
    let (fixture, app) = match prepare(&state, db, input).await {
        Ok(bundle) => bundle,
        Err(error) => {
            return json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"ok":false,"error":error.to_string()}),
            );
        },
    };
    let connection_id = fixture.connection_id.clone();
    let old = {
        let mut leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
        let Some(lease) = leases.get_mut(&lease_id) else {
            return (StatusCode::NOT_FOUND, JsonError("unknown lease")).into_response();
        };
        lease.router = app.router.clone();
        lease.resource_grants = app.resource_grants.clone();
        lease.notification_feed_started = false;
        lease.supplier_fixture = Some(fixture);
        std::mem::replace(&mut lease.app, app)
    };
    old.drain().await;
    json_response(
        StatusCode::OK,
        json!({"ok":true,"connection_id":connection_id,"external_order":EXTERNAL_ORDER}),
    )
}

pub(super) async fn status(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
) -> Response {
    if let Some(response) = state.unauthorized_control(&headers) {
        return response;
    }
    state.touch();
    let (slot, fixture) = {
        let mut leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
        let Some(lease) = leases.get_mut(&lease_id) else {
            return (StatusCode::NOT_FOUND, JsonError("unknown lease")).into_response();
        };
        let Some(fixture) = lease.supplier_fixture.clone() else {
            return (StatusCode::NOT_FOUND, JsonError("supplier fixture not initialized")).into_response();
        };
        lease.last_active = std::time::Instant::now();
        (lease.slot_idx, fixture)
    };
    let db = state.client.database(&state.trackers[slot].db_name);
    let receipts = match db
        .supplier_callback_receipts()
        .find_many(doc! {"connection_id":&fixture.connection_id}, &mut NoTransaction)
        .await
    {
        Ok(receipts) => receipts,
        Err(error) => {
            return json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"ok":false,"error":error.to_string()}),
            );
        },
    };
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let receipts = receipts
        .into_iter()
        .map(|receipt| {
            json!({
                "id":receipt.base.id,"status":receipt.status,"route_kind":receipt.route_kind,
                "hints":receipt.refresh_hints,"processed_at":receipt.processed_at,
                "error":receipt.processing_error,"next_attempt_at":receipt.next_attempt_at,
            })
        })
        .collect::<Vec<_>>();
    let calls = fixture.calls;
    let oauth = calls.jd_oauth.as_ref().map(|fixture| fixture.observations());
    let profile_reference = calls.profile_reference.as_ref().map(|profile| profile.ticket.as_str());
    json_response(
        StatusCode::OK,
        json!({"ok":true,"receipts":receipts,"place_calls":calls.place.load(Ordering::Relaxed),
        "cancel_calls":calls.cancel.load(Ordering::Relaxed),"refund_calls":calls.refund.load(Ordering::Relaxed),
        "query_calls":calls.query.load(Ordering::Relaxed),"callback_reads":calls.callback_reads.load(Ordering::Relaxed),
        "callback_envelope":callback_envelope(timestamp),"prior_callback_envelope":callback_envelope(timestamp - 30),
        "jd_oauth":oauth,"business_profile_reference":profile_reference}),
    )
}

fn callback_envelope(timestamp: u64) -> Value {
    let input = format!("channel_no{CHANNEL}timestamp{timestamp}{TEST_KEY}");
    let digest = Sha1::digest(input).iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    let signature = format!("{:x}", md5::compute(digest));
    json!({"timestamp":timestamp,"channel_no":CHANNEL,"sign":signature})
}
