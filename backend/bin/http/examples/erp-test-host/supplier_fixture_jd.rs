//! Loopback vendor endpoints for the production JD VOP OAuth exchange.
use axum::Router;
use axum::extract::{Form, Query};
use axum::http::header::LOCATION;
use axum::routing::{get, post};
use erp_connector_jd_vop::JdVopRuntime;
use erp_connector_jd_vop::http_transport::JdVopHttpTransport;
use erp_core::common::time::Instant;
use erp_supply::ports::jd_vop::token::{JdVopAccessToken, JdVopTokenProvider, token_error};

use super::*;

const APP: &str = "erp-it-jd-vop-app";
const APP_SECRET: &str = "erp-it-jd-vop-app-secret";
const REGISTERED_REDIRECT: &str = "https://erp-it.example.invalid/jd/authorized?tenant=test";
const GRANT_CODE: &str = "erp-it-loopback-code";
const ADDRESS_TOKEN: &str = "erp-it-jd-address-access";
const CREDENTIAL: &str = "erp-it-jd-vop-credential";
const ACCOUNT_SCOPE: &str = "erp-it-jd-account";
const FOURTH_PARTY_VECTOR: &str = include_str!(
    "../../../../crates/adapters/erp-connector-jd-vop/src/authorization_protocol/rsa_offline_fixture.json"
);

#[derive(Default)]
struct Counts {
    authorize: AtomicUsize,
    exchange: AtomicUsize,
    rejected: AtomicUsize,
    address_reads: AtomicUsize,
    address_checks: AtomicUsize,
}

pub(super) struct OAuthFixture {
    task: tokio::task::JoinHandle<()>,
    counts: Arc<Counts>,
}

impl Drop for OAuthFixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl OAuthFixture {
    pub(super) fn observations(&self) -> Value {
        json!({
            "authorize_calls": self.counts.authorize.load(Ordering::Relaxed),
            "exchange_calls": self.counts.exchange.load(Ordering::Relaxed),
            "rejected_calls": self.counts.rejected.load(Ordering::Relaxed),
            "registered_redirect": REGISTERED_REDIRECT,
            "address_reads": self.counts.address_reads.load(Ordering::Relaxed),
            "address_checks": self.counts.address_checks.load(Ordering::Relaxed),
        })
    }
}

struct AddressToken;

#[async_trait]
impl JdVopTokenProvider for AddressToken {
    async fn access_token(&self, reference: &str) -> ConnectorResult<JdVopAccessToken> {
        if reference != CREDENTIAL {
            return Err(token_error());
        }
        JdVopAccessToken::new(
            ADDRESS_TOKEN.into(),
            "1".into(),
            ACCOUNT_SCOPE.into(),
            Instant::from_unix_secs(Instant::now().unix_secs() + 3600),
        )
    }
}

async fn address_router(
    State(counts): State<Arc<Counts>>,
    Form(mut form): Form<std::collections::BTreeMap<String, String>>,
) -> Response {
    let signature = form.remove("sign");
    let mut signed = APP_SECRET.to_owned();
    for (key, value) in &form {
        signed.push_str(key);
        signed.push_str(value);
    }
    signed.push_str(APP_SECRET);
    if signature != Some(format!("{:X}", md5::compute(signed)))
        || form.get("access_token").map(String::as_str) != Some(ADDRESS_TOKEN)
        || form.get("app_key").map(String::as_str) != Some(APP)
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let method = form.get("method").map_or("", String::as_str);
    let payload: Value =
        form.get("360buy_param_json").and_then(|body| serde_json::from_str(body).ok()).unwrap_or_default();
    let result = match method {
        "jingdong.vop.goods.getSkuDetailInfo" if payload["skuId"] == 1011 => json!({
            "skuId":1011,"skuName":"本地京东标准规格","spuId":1001,"spuName":"本地京东商品",
            "saleUnit":"个","lowestBuy":"1","taxRatePercentage":"13","skuState":"1"
        }),
        "jingdong.vop.goods.getSellPrice" if payload["sku"] == "1011" => {
            json!([{"skuId":1011,"salePrice":"1.00","taxRatePercentage":"13","hasPromotion":false}])
        },
        "jingdong.vop.goods.getSkuImageList" if payload["skuId"] == json!([1011]) => json!([]),
        "jingdong.vop.address.queryJdAreaIdList" => {
            counts.address_reads.fetch_add(1, Ordering::Relaxed);
            let area = match (payload["areaLevel"].as_u64(), payload["jdAreaId"].as_u64()) {
                (Some(1), None) => (1, "北京市"),
                (Some(2), Some(1)) => (2, "北京市区"),
                (Some(3), Some(2)) => (3, "东城区"),
                (Some(4), Some(3)) => (4, "东华门街道"),
                _ => return StatusCode::BAD_REQUEST.into_response(),
            };
            json!({"areaInfoList":[{"areaId":area.0,"areaName":area.1}]})
        },
        "jingdong.vop.address.verifyAreaFourIdOpenReq" => {
            counts.address_checks.fetch_add(1, Ordering::Relaxed);
            json!(payload == json!({"provinceId":1,"cityId":2,"countyId":3,"townId":4,"sourceType":3}))
        },
        _ => return StatusCode::BAD_REQUEST.into_response(),
    };
    let key = format!("{}_responce", method.replace('.', "_"));
    Json(json!({key:{"openRpcResult":{"success":true,"resultCode":"0000","result":result}}})).into_response()
}

#[derive(Deserialize)]
struct AuthorizeQuery {
    app_key: String,
    response_type: String,
    redirect_uri: String,
    username: String,
    password: String,
    scope: String,
}

async fn authorize(State(counts): State<Arc<Counts>>, Query(query): Query<AuthorizeQuery>) -> Response {
    counts.authorize.fetch_add(1, Ordering::Relaxed);
    let vector: Value = serde_json::from_str(FOURTH_PARTY_VECTOR).expect("checked-in offline RSA vector");
    if query.app_key != APP
        || query.response_type != "code"
        || query.redirect_uri != REGISTERED_REDIRECT
        || query.username != "erp-it-jd-buyer"
        || vector["signature_base64"] != query.password
        || query.scope != "snsapi_base"
    {
        counts.rejected.fetch_add(1, Ordering::Relaxed);
        return (StatusCode::BAD_REQUEST, Json(json!({"code":"10001"}))).into_response();
    }
    (StatusCode::FOUND, [(LOCATION, format!("{REGISTERED_REDIRECT}&code={GRANT_CODE}"))]).into_response()
}

#[derive(Deserialize)]
struct ExchangeQuery {
    app_key: String,
    app_secret: String,
    grant_type: String,
    code: String,
}

async fn exchange(State(counts): State<Arc<Counts>>, Query(query): Query<ExchangeQuery>) -> Response {
    counts.exchange.fetch_add(1, Ordering::Relaxed);
    if query.app_key != APP
        || query.app_secret != APP_SECRET
        || query.grant_type != "authorization_code"
        || query.code != GRANT_CODE
    {
        counts.rejected.fetch_add(1, Ordering::Relaxed);
        return StatusCode::BAD_REQUEST.into_response();
    }
    Json(json!({"code":"0","access_token":"erp-it-jd-loopback-access","refresh_token":"erp-it-jd-loopback-refresh","expires_in":"3600","uid":"erp-it-jd-loopback-account"})).into_response()
}

pub(super) async fn prepare(
    state: &HostState,
    db: mongodb::Database,
    input: Setup,
) -> Result<(Fixture, erp_server::IntegrationApp)> {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let port = listener.local_addr()?.port();
    let counts = Arc::new(Counts::default());
    let vendor = Router::new()
        .route("/oauth2/authorizeForVOP", get(authorize))
        .route("/oauth2/access_token", get(exchange))
        .route("/routerjson", post(address_router))
        .with_state(counts.clone());
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, vendor).await;
    });
    let oauth = Arc::new(OAuthFixture { task, counts });
    let settings: config::JdVopConfig = serde_json::from_value(json!({
        "enabled":true,"gateway_url":"https://127.0.0.1:1/routerjson","app_key":APP,
        "app_secret":APP_SECRET,"credential_id":CREDENTIAL,"account_scope":ACCOUNT_SCOPE,
        "credential_encryption_key":"erp-it-only-credential-key-for-isolated-jd-vop","timeout_seconds":4,
    }))?;
    let address_mode = matches!(input.mode, Mode::JdAddresses);
    let runtime = if address_mode {
        let transport = JdVopHttpTransport::with_read_fixture(settings.clone(), Arc::new(AddressToken), port)
            .map_err(|error| error.code)?;
        JdVopRuntime::with_verified_transport(settings.clone(), Arc::new(transport))
    } else {
        JdVopRuntime::new(settings.clone())
    }
    .map_err(|error| error.code)?;
    let runtime = Arc::new(runtime);
    let wiring = if address_mode {
        SupplierWiring::jd_vop_read_fixture(runtime.clone()).map_err(|error| error.code)?
    } else {
        SupplierWiring::fail_closed()
    }
    .with_jd_vop_oauth_fixture(port);
    let connection_id = id_generator::next_id();
    let mut connection = SupplierApiConnection::new(
        SupplierApiConnectionId::new(&connection_id),
        SupplierApiConnectionData {
            supplier_id: SupplierAccountId::new(input.supplier_id),
            connection_code: "erp-it-jd-vop-fixture".into(),
            connector_type: SupplierConnectorType::JdVop,
            endpoint_reference: String::new(),
            credential_reference: None,
            rate_limit_policy: None,
            status: if address_mode {
                SupplierApiConnectionStatus::Active
            } else {
                SupplierApiConnectionStatus::Disabled
            },
        },
        &input.actor_id,
    )?;
    let references =
        runtime.deployment_config(&SupplierReferenceTarget::from(&connection)).map_err(|error| error.code)?;
    connection.apply_deployment(&references, &input.actor_id)?;
    db.supplier_api_connections().create(&connection, &mut NoTransaction).await?;
    if address_mode {
        let connector = runtime.tracking_connector(&connection).map_err(|error| error.summary)?;
        catalog::seed_members(&db, &connection, &input.actor_id, &connector, &[("spu:1001", "1011")]).await?;
    }
    let app = erp_server::build_jd_fixture_app(
        db,
        &state.mongo_uri,
        &state.admin_password,
        state.storage.port,
        settings,
        wiring,
    )?;
    Ok((Fixture { connection_id, calls: Arc::new(Calls { jd_oauth: Some(oauth), ..Calls::default() }) }, app))
}
