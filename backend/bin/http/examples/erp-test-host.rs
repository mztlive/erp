//! 多槽位进程内生产路由测试宿主。
//!
//! 单个宿主进程复用一个 MongoDB 连接池与至多 N 个预建索引槽位：
//! - 首次租用槽位时建立全部领域索引、初始化根角色/管理员/内建公司并抓取基础数据快照；
//! - 通过 MongoDB `EventHandler` 自动追踪租约期间实际写入的脏集合；
//! - 归还租约时先排空 `HttpState` 异步任务，再仅重置脏集合并同步重建全新 `IntegrationApp`（清空 RBAC 等内存快照）。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs::File;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use erp_resource_grants::ResourceGrantRuntime;
use erp_server::IntegrationApp;
use futures_util::TryStreamExt;
use mongodb::Client;
use mongodb::bson::{Bson, Document, doc};
use mongodb::event::EventHandler;
use mongodb::event::command::CommandEvent;
use mongodb::options::{ClientOptions, WriteConcern};
use serde::Deserialize;
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::{Mutex as AsyncMutex, OwnedSemaphorePermit, Semaphore, watch};
use tower::ServiceExt;

type BoxError = Box<dyn std::error::Error + Send + Sync>;
type Result<T> = std::result::Result<T, BoxError>;

const LEASE_HEADER: &str = "x-erp-it-lease";
const CONTROL_HEADER: &str = "x-erp-it-control";
const DEFAULT_LEASE_TTL_SECS: u64 = 60;

struct HostArgs {
    mongo_uri: String,
    bind: SocketAddr,
    slots: usize,
    lease_ttl: Duration,
    idle_timeout: Option<Duration>,
    fingerprint: String,
}

impl HostArgs {
    fn parse() -> Result<Self> {
        let mut args = env::args().skip(1);
        let mut mongo_uri = None;
        let mut bind: SocketAddr = "127.0.0.1:0".parse()?;
        let default_slots = std::thread::available_parallelism().map_or(2, usize::from).clamp(2, 8);
        let mut slots = default_slots;
        let mut lease_ttl = Duration::from_secs(DEFAULT_LEASE_TTL_SECS);
        let mut idle_timeout = None;
        let mut fingerprint = String::new();

        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--mongo-uri" => mongo_uri = args.next(),
                "--bind" => {
                    let raw = args.next().ok_or("--bind requires an address")?;
                    bind = raw.parse()?;
                },
                "--slots" => {
                    let raw = args.next().ok_or("--slots requires a count")?;
                    slots = raw.parse::<usize>()?;
                    if !(1..=32).contains(&slots) {
                        return Err("--slots must be between 1 and 32".into());
                    }
                },
                "--lease-ttl-secs" => {
                    let secs: u64 = args.next().ok_or("--lease-ttl-secs requires seconds")?.parse()?;
                    lease_ttl = Duration::from_secs(secs.max(5));
                },
                "--idle-timeout-secs" => {
                    let secs: u64 = args.next().ok_or("--idle-timeout-secs requires seconds")?.parse()?;
                    idle_timeout = (secs > 0).then(|| Duration::from_secs(secs));
                },
                "--fingerprint" => {
                    fingerprint = args.next().ok_or("--fingerprint requires a value")?;
                },
                other => return Err(format!("unknown option: {other}").into()),
            }
        }

        if !bind.ip().is_loopback() {
            return Err("erp-test-host must bind to a loopback address".into());
        }
        let mongo_uri = mongo_uri.ok_or("--mongo-uri is required")?;
        erp_server::validate_integration_target(&mongo_uri, "erp_it")?;
        Ok(Self { mongo_uri, bind, slots, lease_ttl, idle_timeout, fingerprint })
    }
}

#[derive(Default)]
struct DirtyState {
    collections: BTreeSet<String>,
    tainted: bool,
}

struct SlotTracker {
    db_name: String,
    recording: AtomicBool,
    dirty: Mutex<DirtyState>,
}

impl SlotTracker {
    fn new(db_name: String) -> Self {
        Self { db_name, recording: AtomicBool::new(false), dirty: Mutex::new(DirtyState::default()) }
    }

    fn start_recording(&self) {
        let mut guard = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
        guard.collections.clear();
        guard.tainted = false;
        drop(guard);
        self.recording.store(true, Ordering::SeqCst);
    }

    fn stop_and_take(&self) -> DirtyState {
        self.recording.store(false, Ordering::SeqCst);
        let mut guard = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *guard)
    }

    fn record_command(&self, command_name: &str, command: &Document) {
        if matches!(
            command_name,
            "find"
                | "count"
                | "distinct"
                | "getMore"
                | "killCursors"
                | "explain"
                | "listCollections"
                | "listIndexes"
                | "listDatabases"
                | "hello"
                | "ismaster"
                | "isMaster"
                | "ping"
                | "buildInfo"
                | "getParameter"
                | "serverStatus"
                | "saslStart"
                | "saslContinue"
                | "startSession"
                | "endSessions"
                | "commitTransaction"
                | "abortTransaction"
        ) {
            return;
        }

        if command_name == "aggregate"
            && let Ok(stages) = command.get_array("pipeline")
            && stages.iter().all(is_readonly_stage)
        {
            return;
        }

        let mut guard = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(command_name, "insert" | "update" | "delete" | "findAndModify" | "findandmodify")
            && let Ok(collection) = command.get_str(command_name)
            && !collection.is_empty()
            && !collection.starts_with("system.")
        {
            guard.collections.insert(collection.to_owned());
        } else {
            guard.tainted = true;
        }
    }
}

fn is_readonly_stage(stage: &Bson) -> bool {
    stage.as_document().is_some_and(|doc| !doc.contains_key("$out") && !doc.contains_key("$merge"))
}

struct ReadySlot {
    slot_idx: usize,
    initial_collections: Arc<BTreeSet<String>>,
    foundation_snapshot: Arc<BTreeMap<String, Vec<Document>>>,
    app: IntegrationApp,
}

enum IdleSlot {
    Uninitialized(usize),
    Ready(Box<ReadySlot>),
}

struct ActiveLease {
    slot_idx: usize,
    initial_collections: Arc<BTreeSet<String>>,
    foundation_snapshot: Arc<BTreeMap<String, Vec<Document>>>,
    router: Router,
    resource_grants: ResourceGrantRuntime,
    app: IntegrationApp,
    permit: OwnedSemaphorePermit,
    last_active: Instant,
}

struct HostState {
    client: Client,
    mongo_uri: String,
    admin_password: String,
    control_token: String,
    fingerprint: String,
    slots_total: usize,
    lease_ttl: Duration,
    trackers: Arc<Vec<SlotTracker>>,
    semaphore: Arc<Semaphore>,
    idle_slots: AsyncMutex<Vec<IdleSlot>>,
    active_leases: Mutex<HashMap<String, ActiveLease>>,
    created_slots: Mutex<BTreeSet<usize>>,
    last_activity_ms: AtomicU64,
    started_at: Instant,
    shutdown_tx: watch::Sender<bool>,
}

impl HostState {
    fn touch(&self) {
        let elapsed = self.started_at.elapsed().as_millis() as u64;
        self.last_activity_ms.store(elapsed, Ordering::Relaxed);
    }

    fn idle_duration(&self) -> Duration {
        let last = self.last_activity_ms.load(Ordering::Relaxed);
        let now = self.started_at.elapsed().as_millis() as u64;
        Duration::from_millis(now.saturating_sub(last))
    }

    fn unauthorized_control(&self, headers: &HeaderMap) -> Option<Response> {
        let valid = headers
            .get(CONTROL_HEADER)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|token| token == self.control_token);
        (!valid).then(|| {
            (StatusCode::FORBIDDEN, JsonError("invalid or missing X-Erp-It-Control token")).into_response()
        })
    }

    async fn prepare_slot(&self, slot_idx: usize) -> Result<ReadySlot> {
        let tracker = &self.trackers[slot_idx];
        tracker.recording.store(false, Ordering::SeqCst);
        let db = self.client.database(&tracker.db_name);
        db.drop().write_concern(WriteConcern::majority()).await?;
        self.created_slots.lock().unwrap_or_else(|e| e.into_inner()).insert(slot_idx);

        let app = erp_server::prepare_slot_database(&db, &self.mongo_uri, &self.admin_password).await?;
        let mut collections = BTreeSet::new();
        let mut snapshot = BTreeMap::new();
        for name in db.list_collection_names().await? {
            if name.starts_with("system.") {
                continue;
            }
            let docs: Vec<Document> =
                db.collection::<Document>(&name).find(doc! {}).await?.try_collect().await?;
            if !docs.is_empty() {
                snapshot.insert(name.clone(), docs);
            }
            collections.insert(name);
        }

        Ok(ReadySlot {
            slot_idx,
            initial_collections: Arc::new(collections),
            foundation_snapshot: Arc::new(snapshot),
            app,
        })
    }

    async fn finish_lease(&self, lease: ActiveLease) -> Result<(usize, bool, f64)> {
        let started = Instant::now();
        let ActiveLease { slot_idx, initial_collections, foundation_snapshot, app, permit, .. } = lease;

        app.drain().await;
        let dirty = self.trackers[slot_idx].stop_and_take();
        let db = self.client.database(&self.trackers[slot_idx].db_name);
        let dirty_count = dirty.collections.len();

        let next_slot = if dirty.tainted {
            let _ = db.drop().write_concern(WriteConcern::majority()).await;
            IdleSlot::Uninitialized(slot_idx)
        } else if dirty.collections.is_empty() {
            match erp_server::build_slot_app(db.clone(), &self.mongo_uri, &self.admin_password) {
                Ok(fresh_app) => IdleSlot::Ready(Box::new(ReadySlot {
                    slot_idx,
                    initial_collections,
                    foundation_snapshot,
                    app: fresh_app,
                })),
                Err(error) => {
                    let _ = db.drop().write_concern(WriteConcern::majority()).await;
                    self.return_slot(IdleSlot::Uninitialized(slot_idx), permit).await;
                    return Err(error);
                },
            }
        } else {
            match reset_dirty_collections(&db, &dirty.collections, &initial_collections, &foundation_snapshot)
                .await
                .and_then(|()| erp_server::build_slot_app(db.clone(), &self.mongo_uri, &self.admin_password))
            {
                Ok(fresh_app) => IdleSlot::Ready(Box::new(ReadySlot {
                    slot_idx,
                    initial_collections,
                    foundation_snapshot,
                    app: fresh_app,
                })),
                Err(error) => {
                    let _ = db.drop().write_concern(WriteConcern::majority()).await;
                    self.return_slot(IdleSlot::Uninitialized(slot_idx), permit).await;
                    return Err(error);
                },
            }
        };

        self.return_slot(next_slot, permit).await;
        Ok((dirty_count, dirty.tainted, started.elapsed().as_secs_f64() * 1000.0))
    }

    async fn return_slot(&self, slot: IdleSlot, permit: OwnedSemaphorePermit) {
        self.idle_slots.lock().await.push(slot);
        drop(permit);
    }

    async fn drop_all_databases(&self) {
        let active: Vec<ActiveLease> = {
            let mut guard = self.active_leases.lock().unwrap_or_else(|e| e.into_inner());
            guard.drain().map(|(_, lease)| lease).collect()
        };
        for lease in active {
            lease.app.drain().await;
        }
        let mut ready_apps = Vec::new();
        for slot in self.idle_slots.lock().await.drain(..) {
            if let IdleSlot::Ready(ready) = slot {
                ready_apps.push(ready.app);
            }
        }
        for app in ready_apps {
            app.drain().await;
        }
        let indices: Vec<usize> = {
            let guard = self.created_slots.lock().unwrap_or_else(|e| e.into_inner());
            guard.iter().copied().collect()
        };
        for idx in indices {
            self.trackers[idx].recording.store(false, Ordering::SeqCst);
            let _ = self
                .client
                .database(&self.trackers[idx].db_name)
                .drop()
                .write_concern(WriteConcern::majority())
                .await;
        }
    }
}

async fn reset_dirty_collections(
    db: &mongodb::Database,
    dirty: &BTreeSet<String>,
    initial_collections: &BTreeSet<String>,
    snapshot: &BTreeMap<String, Vec<Document>>,
) -> Result<()> {
    for name in dirty {
        if !initial_collections.contains(name) {
            db.collection::<Document>(name).drop().write_concern(WriteConcern::majority()).await?;
            continue;
        }
        let collection = db.collection::<Document>(name);
        collection.delete_many(doc! {}).write_concern(WriteConcern::majority()).await?;
        let expected_count = if let Some(docs) = snapshot.get(name) {
            collection.insert_many(docs).write_concern(WriteConcern::majority()).await?;
            docs.len() as u64
        } else {
            0
        };
        let actual_count = collection.count_documents(doc! {}).await?;
        if actual_count != expected_count {
            return Err(format!(
                "slot reset mismatch on {}.{name}: expected {expected_count} docs, found {actual_count}",
                db.name()
            )
            .into());
        }
    }
    Ok(())
}

struct JsonError<'a>(&'a str);

impl IntoResponse for JsonError<'_> {
    fn into_response(self) -> Response {
        let body = json!({ "ok": false, "error": self.0 }).to_string();
        ([(axum::http::header::CONTENT_TYPE, "application/json")], body).into_response()
    }
}

fn json_response(status: StatusCode, value: serde_json::Value) -> Response {
    (status, [(axum::http::header::CONTENT_TYPE, "application/json")], value.to_string()).into_response()
}

async fn health_handler(State(state): State<Arc<HostState>>, headers: HeaderMap) -> Response {
    if let Some(resp) = state.unauthorized_control(&headers) {
        return resp;
    }
    state.touch();
    let active = state.active_leases.lock().unwrap_or_else(|e| e.into_inner()).len();
    json_response(
        StatusCode::OK,
        json!({
            "ok": true,
            "fingerprint": state.fingerprint,
            "slots": state.slots_total,
            "active_leases": active,
        }),
    )
}

async fn acquire_lease_handler(State(state): State<Arc<HostState>>, headers: HeaderMap) -> Response {
    if let Some(resp) = state.unauthorized_control(&headers) {
        return resp;
    }
    state.touch();
    let Ok(permit) = Arc::clone(&state.semaphore).acquire_owned().await else {
        return (StatusCode::SERVICE_UNAVAILABLE, JsonError("host is shutting down")).into_response();
    };
    let popped = state.idle_slots.lock().await.pop();
    let Some(idle) = popped else {
        return (StatusCode::INTERNAL_SERVER_ERROR, JsonError("slot pool invariant violated"))
            .into_response();
    };

    let ready = match idle {
        IdleSlot::Ready(ready) => *ready,
        IdleSlot::Uninitialized(slot_idx) => match state.prepare_slot(slot_idx).await {
            Ok(ready) => ready,
            Err(error) => {
                state.return_slot(IdleSlot::Uninitialized(slot_idx), permit).await;
                let msg = format!("failed to initialize slot {slot_idx}: {error}");
                return json_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({ "ok": false, "error": msg }),
                );
            },
        },
    };

    let slot_idx = ready.slot_idx;
    state.trackers[slot_idx].start_recording();
    let lease_id = random_hex(16);
    let db_name = state.trackers[slot_idx].db_name.clone();
    let active = ActiveLease {
        slot_idx,
        initial_collections: ready.initial_collections,
        foundation_snapshot: ready.foundation_snapshot,
        router: ready.app.router.clone(),
        resource_grants: ready.app.resource_grants.clone(),
        app: ready.app,
        permit,
        last_active: Instant::now(),
    };
    state.active_leases.lock().unwrap_or_else(|e| e.into_inner()).insert(lease_id.clone(), active);
    state.touch();

    json_response(
        StatusCode::OK,
        json!({
            "ok": true,
            "lease_id": lease_id,
            "slot": slot_idx,
            "db_name": db_name,
            "admin_password": state.admin_password,
        }),
    )
}

async fn release_lease_handler(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
) -> Response {
    if let Some(resp) = state.unauthorized_control(&headers) {
        return resp;
    }
    state.touch();
    let lease = state.active_leases.lock().unwrap_or_else(|e| e.into_inner()).remove(&lease_id);
    let Some(lease) = lease else {
        return (StatusCode::NOT_FOUND, JsonError("unknown or already released lease")).into_response();
    };

    match state.finish_lease(lease).await {
        Ok((dirty_collections, tainted, reset_ms)) => json_response(
            StatusCode::OK,
            json!({
                "ok": true,
                "dirty_collections": dirty_collections,
                "tainted": tainted,
                "reset_ms": reset_ms,
            }),
        ),
        Err(error) => json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "ok": false, "error": format!("slot reset failed: {error}") }),
        ),
    }
}

async fn worker_resource_grants_tick_handler(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
) -> Response {
    if let Some(resp) = state.unauthorized_control(&headers) {
        return resp;
    }
    state.touch();
    let grants = {
        let mut guard = state.active_leases.lock().unwrap_or_else(|e| e.into_inner());
        let Some(lease) = guard.get_mut(&lease_id) else {
            return (StatusCode::NOT_FOUND, JsonError("unknown lease")).into_response();
        };
        lease.last_active = Instant::now();
        lease.resource_grants.clone()
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    match grants.tick(&id_generator::next_id(), now).await {
        Ok(processed) => json_response(StatusCode::OK, json!({ "ok": true, "processed": processed })),
        Err(error) => json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "ok": false, "error": error.to_string() }),
        ),
    }
}

#[derive(Deserialize, Default)]
struct ShutdownQuery {
    #[serde(default)]
    force: bool,
}

async fn shutdown_handler(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Query(query): Query<ShutdownQuery>,
) -> Response {
    if let Some(resp) = state.unauthorized_control(&headers) {
        return resp;
    }
    let active = state.active_leases.lock().unwrap_or_else(|e| e.into_inner()).len();
    if active > 0 && !query.force {
        return json_response(
            StatusCode::CONFLICT,
            json!({ "ok": false, "error": format!("host has {active} active lease(s)") }),
        );
    }
    let _ = state.shutdown_tx.send(true);
    json_response(StatusCode::OK, json!({ "ok": true }))
}

async fn dispatch_to_slot(
    State(state): State<Arc<HostState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    mut request: Request<Body>,
) -> Response {
    state.touch();
    let Some(lease_value) = request.headers_mut().remove(LEASE_HEADER) else {
        return (StatusCode::BAD_REQUEST, JsonError("missing X-Erp-It-Lease header")).into_response();
    };
    let Ok(lease_id) = lease_value.to_str() else {
        return (StatusCode::BAD_REQUEST, JsonError("invalid X-Erp-It-Lease header")).into_response();
    };

    let router = {
        let mut guard = state.active_leases.lock().unwrap_or_else(|e| e.into_inner());
        let Some(lease) = guard.get_mut(lease_id) else {
            return (StatusCode::GONE, JsonError("lease expired or not found")).into_response();
        };
        lease.last_active = Instant::now();
        lease.router.clone()
    };

    request.extensions_mut().insert(ConnectInfo(peer));
    match router.oneshot(request).await {
        Ok(mut response) => {
            if let Ok(val) = HeaderValue::from_str(lease_id) {
                response.headers_mut().insert(LEASE_HEADER, val);
            }
            response
        },
        Err(never) => match never {},
    }
}

fn random_hex(bytes_len: usize) -> String {
    let mut bytes = vec![0_u8; bytes_len];
    File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .expect("/dev/urandom must be readable");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

async fn background_maintenance(state: Arc<HostState>, idle_timeout: Option<Duration>) {
    let mut interval = tokio::time::interval(Duration::from_secs(2));
    loop {
        interval.tick().await;
        let expired: Vec<(String, ActiveLease)> = {
            let mut guard = state.active_leases.lock().unwrap_or_else(|e| e.into_inner());
            let expired_ids: Vec<String> = guard
                .iter()
                .filter(|(_, lease)| lease.last_active.elapsed() > state.lease_ttl)
                .map(|(id, _)| id.clone())
                .collect();
            expired_ids.into_iter().filter_map(|id| guard.remove(&id).map(|l| (id, l))).collect()
        };
        for (id, lease) in expired {
            eprintln!("erp-test-host: reclaiming expired lease {id} on slot {}", lease.slot_idx);
            let _ = state.finish_lease(lease).await;
        }

        if let Some(limit) = idle_timeout {
            let has_active = !state.active_leases.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
            if !has_active && state.idle_duration() >= limit {
                eprintln!("erp-test-host: idle timeout reached, shutting down");
                let _ = state.shutdown_tx.send(true);
                break;
            }
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    if let Err(error) = run().await {
        eprintln!("erp-test-host: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn run() -> Result<()> {
    let args = HostArgs::parse()?;
    let host_nonce = random_hex(4);
    let trackers: Arc<Vec<SlotTracker>> =
        Arc::new((0..args.slots).map(|idx| SlotTracker::new(format!("erp_it_{host_nonce}_{idx}"))).collect());

    let mut client_options = ClientOptions::parse(&args.mongo_uri).await?;
    let callback_trackers = Arc::clone(&trackers);
    client_options.command_event_handler = Some(EventHandler::callback(move |event: CommandEvent| {
        if let CommandEvent::Started(started) = event
            && let Some(tracker) = callback_trackers.iter().find(|t| t.db_name == started.db)
            && tracker.recording.load(Ordering::Acquire)
        {
            tracker.record_command(&started.command_name, &started.command);
        }
    }));
    let client = Client::with_options(client_options)?;

    let admin_password = random_hex(12);
    let control_token = random_hex(16);
    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let idle_slots: Vec<IdleSlot> = (0..args.slots).map(IdleSlot::Uninitialized).collect();

    let state = Arc::new(HostState {
        client: client.clone(),
        mongo_uri: args.mongo_uri,
        admin_password: admin_password.clone(),
        control_token: control_token.clone(),
        fingerprint: args.fingerprint.clone(),
        slots_total: args.slots,
        lease_ttl: args.lease_ttl,
        trackers,
        semaphore: Arc::new(Semaphore::new(args.slots)),
        idle_slots: AsyncMutex::new(idle_slots),
        active_leases: Mutex::new(HashMap::new()),
        created_slots: Mutex::new(BTreeSet::new()),
        last_activity_ms: AtomicU64::new(0),
        started_at: Instant::now(),
        shutdown_tx,
    });

    let listener = TcpListener::bind(args.bind).await?;
    let local_addr = listener.local_addr()?;

    let router = Router::new()
        .route("/__erp_it/health", get(health_handler))
        .route("/__erp_it/leases", post(acquire_lease_handler))
        .route("/__erp_it/leases/{lease_id}/release", post(release_lease_handler))
        .route(
            "/__erp_it/leases/{lease_id}/worker/resource-grants/tick",
            post(worker_resource_grants_tick_handler),
        )
        .route("/__erp_it/shutdown", post(shutdown_handler))
        .fallback(dispatch_to_slot)
        .with_state(Arc::clone(&state));

    let maintenance = tokio::spawn(background_maintenance(Arc::clone(&state), args.idle_timeout));

    let ready_line = json!({
        "base_url": format!("http://{local_addr}"),
        "control_token": control_token,
        "admin_password": admin_password,
        "slots": args.slots,
        "fingerprint": args.fingerprint,
        "pid": std::process::id(),
    });
    {
        let mut stdout = std::io::stdout().lock();
        writeln!(stdout, "ERP_IT_HOST_READY {ready_line}")?;
        stdout.flush()?;
    }

    let server = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = erp_runtime::shutdown_signal() => {},
                _ = async {
                    while !*shutdown_rx.borrow_and_update() {
                        if shutdown_rx.changed().await.is_err() {
                            break;
                        }
                    }
                } => {},
            }
        });

    let serve_result = server.await;
    maintenance.abort();
    state.semaphore.close();
    state.drop_all_databases().await;
    client.shutdown().await;
    serve_result?;
    Ok(())
}
