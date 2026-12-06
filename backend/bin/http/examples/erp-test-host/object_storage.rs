//! Loopback S3 object and multipart upload fixture.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::put;
use axum::{Json, Router};
use erp_support::{BulkJobExt, FileAssetExt};
use persistence_core::ReadExecutor;
use serde::Deserialize;
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::time::timeout;

use super::{HostState, JsonError, json_response};

const BUCKET_PATH: &str = "/erp-integration/{*key}";
const MAX_OBJECT_SIZE: usize = 80 * 1024 * 1024;
const MIN_MULTIPART_PART_SIZE: usize = 5 * 1024 * 1024;

#[derive(Clone)]
struct Object {
    content_type: HeaderValue,
    body: Bytes,
}

struct Part {
    etag: String,
    body: Bytes,
}

struct Upload {
    key: String,
    content_type: HeaderValue,
    parts: HashMap<u16, Part>,
}

#[derive(Default)]
struct Storage {
    objects: HashMap<String, Object>,
    uploads: HashMap<String, Upload>,
    pending_put_failures: HashSet<String>,
    pending_get_failures: HashSet<String>,
    transfer_gates: HashMap<String, Arc<TransferStorageGate>>,
}

type Store = Arc<Mutex<Storage>>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MultipartQuery {
    uploads: Option<String>,
    upload_id: Option<String>,
    part_number: Option<u16>,
}

#[derive(Deserialize)]
struct CompleteUpload {
    #[serde(rename = "Part", default)]
    parts: Vec<CompletePart>,
}

#[derive(Deserialize)]
struct CompletePart {
    #[serde(rename = "PartNumber")]
    number: u16,
    #[serde(rename = "ETag")]
    etag: String,
}

pub struct ObjectStorage {
    pub port: u16,
    store: Store,
}

impl ObjectStorage {
    pub async fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let store = Store::default();
        let port = listener.local_addr()?.port();
        let router = Router::new()
            .route(BUCKET_PATH, put(put_object).get(get_object).post(post_object).delete(delete_object))
            .layer(DefaultBodyLimit::max(MAX_OBJECT_SIZE))
            .with_state(Arc::clone(&store));
        tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, router).await {
                eprintln!("erp-test-host: object fixture stopped: {error}");
            }
        });
        Ok(Self { port, store })
    }

    pub fn clear_slot(&self, prefix: &str) {
        let mut store = self.store.lock().unwrap_or_else(|e| e.into_inner());
        store.pending_put_failures.remove(prefix);
        if let Some(gate) = store.transfer_gates.remove(prefix) {
            gate.release.send_replace(Some(false));
        }
        let key_prefix = format!("{prefix}/");
        store.objects.retain(|key, _| !key.starts_with(&key_prefix));
        store.uploads.retain(|_, upload| !upload.key.starts_with(&key_prefix));
        store.pending_get_failures.retain(|key| !key.starts_with(&key_prefix));
    }
}

enum TransferStorageTarget {
    SourcePuts,
    ResultGet(String),
}

struct TransferStorageGate {
    target: TransferStorageTarget,
    expected: u8,
    arrived: watch::Sender<u8>,
    release: watch::Sender<Option<bool>>,
}

impl TransferStorageGate {
    fn new(target: TransferStorageTarget) -> Self {
        let expected = match target {
            TransferStorageTarget::SourcePuts => 2,
            TransferStorageTarget::ResultGet(_) => 1,
        };
        Self { target, expected, arrived: watch::Sender::new(0), release: watch::Sender::new(None) }
    }

    fn claim(&self, method: Method, key: &str, relative: &str) -> bool {
        let matches = match &self.target {
            TransferStorageTarget::SourcePuts => {
                method == Method::PUT
                    && relative.starts_with("data-transfer/")
                    && relative.ends_with("/source.enc")
            },
            TransferStorageTarget::ResultGet(expected) => method == Method::GET && expected == key,
        };
        matches
            && self.arrived.send_if_modified(|arrived| {
                if *arrived >= self.expected {
                    return false;
                }
                *arrived += 1;
                true
            })
    }

    async fn pause(&self) -> bool {
        let mut release = self.release.subscribe();
        timeout(Duration::from_secs(25), release.wait_for(Option::is_some))
            .await
            .is_ok_and(|result| result.is_ok_and(|value| *value == Some(true)))
    }

    async fn wait(&self) -> bool {
        let mut arrived = self.arrived.subscribe();
        timeout(Duration::from_secs(10), arrived.wait_for(|arrived| *arrived == self.expected))
            .await
            .is_ok_and(|result| result.is_ok())
    }
}

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum TransferStorageCommand {
    ArmSourcePuts,
    ArmResultGet { owner_id: String, job_id: String },
    Wait,
    Release,
}

pub(super) async fn change_transfer_gate(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(command): Json<TransferStorageCommand>,
) -> Response {
    let database = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => database,
        Err(response) => return response,
    };
    match apply_transfer_gate(&state, &database, command).await {
        Ok(()) => json_response(StatusCode::OK, json!({"ok": true})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok":false,"error":error.to_string()}))
        },
    }
}

async fn apply_transfer_gate(
    state: &HostState,
    database: &str,
    command: TransferStorageCommand,
) -> super::Result<()> {
    let target = match command {
        TransferStorageCommand::ArmSourcePuts => TransferStorageTarget::SourcePuts,
        TransferStorageCommand::ArmResultGet { owner_id, job_id } => {
            let db = state.client.database(database);
            let mut read = ReadExecutor::default();
            let job = db
                .background_jobs()
                .find_by_id(&job_id, &mut read)
                .await?
                .filter(|job| {
                    job.requested_by == owner_id
                        && job.domain_job_type.as_deref() == Some("DATA_TRANSFER")
                        && job.finished_at.is_some()
                })
                .ok_or("fixture requires a completed data transfer owned by this account")?;
            let id = job.result_file_asset_id.as_ref().ok_or("task has no result file")?;
            let asset = db
                .file_assets()
                .find_by_id(id.as_ref(), &mut read)
                .await?
                .filter(|asset| {
                    asset.created_by == owner_id
                        && asset.storage_object_key.starts_with(&format!("data-transfer/{job_id}/result-"))
                })
                .ok_or("fixture requires the original result asset")?;
            TransferStorageTarget::ResultGet(format!("{database}/{}", asset.storage_object_key))
        },
        TransferStorageCommand::Wait | TransferStorageCommand::Release => {
            let gate = state
                .storage
                .store
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .transfer_gates
                .get(database)
                .cloned()
                .ok_or("no transfer storage gate is armed")?;
            if matches!(command, TransferStorageCommand::Release) {
                gate.release.send_replace(Some(true));
            } else if !gate.wait().await {
                return Err("expected storage calls did not enter their gate".into());
            }
            return Ok(());
        },
    };
    let mut store = state.storage.store.lock().unwrap_or_else(|error| error.into_inner());
    if store.transfer_gates.contains_key(database) {
        return Err("transfer storage gate is already armed for this lease".into());
    }
    store.transfer_gates.insert(database.to_owned(), Arc::new(TransferStorageGate::new(target)));
    Ok(())
}

fn claim_transfer_gate(store: &Storage, method: Method, key: &str) -> Option<Arc<TransferStorageGate>> {
    let (database, relative) = key.split_once('/')?;
    let gate = store.transfer_gates.get(database)?;
    gate.claim(method, key, relative).then(|| Arc::clone(gate))
}

pub(super) async fn fail_next_put(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let prefix = match state.fixture_db_name(&headers, &lease_id) {
        Ok(prefix) => prefix,
        Err(response) => return response,
    };
    state.storage.store.lock().unwrap_or_else(|error| error.into_inner()).pending_put_failures.insert(prefix);
    json_response(StatusCode::OK, json!({"ok": true}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GetFailureRequest {
    file_asset_id: String,
}

pub(super) async fn fail_next_get(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<GetFailureRequest>,
) -> Response {
    let database = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => database,
        Err(response) => return response,
    };
    let db = state.client.database(&database);
    let asset = match db.file_assets().find_by_id(&request.file_asset_id, &mut ReadExecutor::default()).await
    {
        Ok(Some(asset)) => asset,
        Ok(None) => {
            return json_response(
                StatusCode::NOT_FOUND,
                json!({"ok": false, "error": "unknown file asset in this lease"}),
            );
        },
        Err(error) => {
            return json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"ok": false, "error": error.to_string()}),
            );
        },
    };
    let key = format!("{database}/{}", asset.storage_object_key);
    let mut store = state.storage.store.lock().unwrap_or_else(|error| error.into_inner());
    if !store.objects.contains_key(&key) {
        return json_response(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "file asset has no object in this lease"}),
        );
    }
    store.pending_get_failures.insert(key);
    json_response(StatusCode::OK, json!({"ok": true}))
}

pub(super) async fn count(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let prefix = match state.fixture_db_name(&headers, &lease_id) {
        Ok(prefix) => format!("{prefix}/"),
        Err(response) => return response,
    };
    let store = state.storage.store.lock().unwrap_or_else(|e| e.into_inner());
    let count = store.objects.keys().filter(|key| key.starts_with(&prefix)).count();
    json_response(StatusCode::OK, json!({"ok": true, "data": count}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ObjectReplacement {
    key: String,
    bytes: Vec<u8>,
}

pub(super) async fn replace(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(replacement): Json<ObjectReplacement>,
) -> Response {
    let prefix = match state.fixture_db_name(&headers, &lease_id) {
        Ok(prefix) => prefix,
        Err(response) => return response,
    };
    let key = format!("{prefix}/{}", replacement.key);
    let mut store = state.storage.store.lock().unwrap_or_else(|e| e.into_inner());
    let Some(object) = store.objects.get_mut(&key) else {
        return (StatusCode::NOT_FOUND, JsonError("unknown fixture object in this lease")).into_response();
    };
    object.body = replacement.bytes.into();
    json_response(StatusCode::OK, json!({"ok": true}))
}

async fn put_object(
    State(store): State<Store>,
    Path(key): Path<String>,
    Query(query): Query<MultipartQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let gate = {
        let store = store.lock().unwrap_or_else(|error| error.into_inner());
        claim_transfer_gate(&store, Method::PUT, &key)
    };
    if let Some(gate) = gate
        && !gate.pause().await
    {
        return s3_error(StatusCode::REQUEST_TIMEOUT, "RequestTimeout");
    }
    let mut store = store.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((prefix, _)) = key.split_once('/')
        && store.pending_put_failures.remove(prefix)
    {
        return s3_error(StatusCode::FORBIDDEN, "AccessDenied");
    }
    match (query.upload_id, query.part_number) {
        (Some(upload_id), Some(number)) if (1..=10_000).contains(&number) => {
            let Some(upload) = store.uploads.get_mut(&upload_id).filter(|upload| upload.key == key) else {
                return s3_error(StatusCode::NOT_FOUND, "NoSuchUpload");
            };
            let etag = format!("{:x}", md5::compute(body.as_ref()));
            let reply = format!("\"{etag}\"");
            upload.parts.insert(number, Part { etag, body });
            (StatusCode::OK, [(header::ETAG, reply)]).into_response()
        },
        (None, None) if query.uploads.is_none() => {
            store.objects.insert(key, Object { content_type: object_content_type(&headers), body });
            StatusCode::OK.into_response()
        },
        _ => s3_error(StatusCode::BAD_REQUEST, "InvalidArgument"),
    }
}

async fn get_object(State(store): State<Store>, Path(key): Path<String>, method: Method) -> Response {
    let (object, gate) = {
        let mut store = store.lock().unwrap_or_else(|e| e.into_inner());
        if method == Method::GET && store.pending_get_failures.remove(&key) {
            return s3_error(StatusCode::FORBIDDEN, "AccessDenied");
        }
        let object = store.objects.get(&key).cloned();
        let gate = object.as_ref().and_then(|_| claim_transfer_gate(&store, method, &key));
        (object, gate)
    };
    if let Some(gate) = gate
        && !gate.pause().await
    {
        return s3_error(StatusCode::REQUEST_TIMEOUT, "RequestTimeout");
    }
    match object {
        Some(object) => {
            ([(header::CONTENT_TYPE, object.content_type.clone())], object.body.clone()).into_response()
        },
        None => s3_error(StatusCode::NOT_FOUND, "NoSuchKey"),
    }
}

async fn post_object(
    State(store): State<Store>,
    Path(key): Path<String>,
    Query(query): Query<MultipartQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let mut store = store.lock().unwrap_or_else(|e| e.into_inner());
    match (query.uploads, query.upload_id) {
        (Some(_), None) => {
            let upload_id = id_generator::next_id();
            let upload = Upload { key, content_type: object_content_type(&headers), parts: HashMap::new() };
            store.uploads.insert(upload_id.clone(), upload);
            s3_xml(
                StatusCode::OK,
                format!(
                    "<InitiateMultipartUploadResult><UploadId>{upload_id}</UploadId></InitiateMultipartUploadResult>"
                ),
            )
        },
        (None, Some(upload_id)) => complete_upload(&mut store, &key, &upload_id, &body),
        _ => s3_error(StatusCode::BAD_REQUEST, "InvalidArgument"),
    }
}

fn complete_upload(store: &mut Storage, key: &str, upload_id: &str, body: &[u8]) -> Response {
    let Some(upload) = store.uploads.get(upload_id).filter(|upload| upload.key == key) else {
        return s3_error(StatusCode::NOT_FOUND, "NoSuchUpload");
    };
    let Ok(CompleteUpload { parts }) = quick_xml::de::from_reader(body) else {
        return s3_error(StatusCode::BAD_REQUEST, "MalformedXML");
    };
    if parts.is_empty() || !parts.windows(2).all(|pair| pair[0].number < pair[1].number) {
        return s3_error(StatusCode::BAD_REQUEST, "InvalidPartOrder");
    }
    let mut completed = Vec::new();
    for (index, requested) in parts.iter().enumerate() {
        let Some(part) =
            upload.parts.get(&requested.number).filter(|part| part.etag == requested.etag.trim_matches('"'))
        else {
            return s3_error(StatusCode::BAD_REQUEST, "InvalidPart");
        };
        if index + 1 < parts.len() && part.body.len() < MIN_MULTIPART_PART_SIZE {
            return s3_error(StatusCode::BAD_REQUEST, "EntityTooSmall");
        }
        if completed.len().saturating_add(part.body.len()) > MAX_OBJECT_SIZE {
            return s3_error(StatusCode::PAYLOAD_TOO_LARGE, "EntityTooLarge");
        }
        completed.extend_from_slice(&part.body);
    }
    store
        .objects
        .insert(key.to_owned(), Object { content_type: upload.content_type.clone(), body: completed.into() });
    store.uploads.remove(upload_id);
    s3_xml(StatusCode::OK, "<CompleteMultipartUploadResult/>".to_owned())
}

async fn delete_object(
    State(store): State<Store>,
    Path(key): Path<String>,
    Query(query): Query<MultipartQuery>,
) -> Response {
    let mut store = store.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(upload_id) = query.upload_id {
        if !store.uploads.get(&upload_id).is_some_and(|upload| upload.key == key) {
            return s3_error(StatusCode::NOT_FOUND, "NoSuchUpload");
        }
        store.uploads.remove(&upload_id);
    } else {
        store.objects.remove(&key);
    }
    StatusCode::NO_CONTENT.into_response()
}

fn object_content_type(headers: &HeaderMap) -> HeaderValue {
    headers
        .get(header::CONTENT_TYPE)
        .cloned()
        .unwrap_or_else(|| HeaderValue::from_static("application/octet-stream"))
}

fn s3_xml(status: StatusCode, body: String) -> Response {
    (status, [(header::CONTENT_TYPE, "application/xml")], body).into_response()
}

fn s3_error(status: StatusCode, code: &str) -> Response {
    s3_xml(status, format!("<Error><Code>{code}</Code></Error>"))
}
