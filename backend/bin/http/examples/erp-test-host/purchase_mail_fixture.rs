//! A lease-local Resend-compatible recorder. It accepts test messages in memory only.

use std::sync::{Arc, Mutex};

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::{HostState, Result, json_response};

pub(super) struct Fixture {
    recorder: Arc<Recorder>,
    task: JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Recorder {
    authorization: String,
    accepted: Mutex<Vec<Value>>,
}

pub(super) async fn setup(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let db = match state.fixture_db_name(&headers, &lease_id) {
        Ok(name) => state.client.database(&name),
        Err(response) => return response,
    };
    let (fixture, port, api_key) = match create_recorder().await {
        Ok(result) => result,
        Err(error) => return failure(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    };
    let app = match erp_server::build_purchase_mail_fixture_app(
        db,
        &state.mongo_uri,
        &state.admin_password,
        state.storage.port,
        port,
        api_key,
    ) {
        Ok(app) => app,
        Err(error) => return failure(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    };
    let previous = {
        let mut leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
        let Some(lease) = leases.get_mut(&lease_id) else {
            return failure(StatusCode::NOT_FOUND, "unknown lease");
        };
        if lease.purchase_mail_fixture.is_some() || lease.supplier_fixture.is_some() {
            return failure(StatusCode::CONFLICT, "this lease already has a provider fixture");
        }
        lease.router = app.router.clone();
        lease.resource_grants = app.resource_grants.clone();
        lease.notification_feed_started = false;
        lease.purchase_mail_fixture = Some(fixture);
        std::mem::replace(&mut lease.app, app)
    };
    previous.drain().await;
    json_response(StatusCode::OK, json!({"ok":true,"data":{"enabled":true}}))
}

pub(super) async fn messages(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = state.fixture_db_name(&headers, &lease_id) {
        return response;
    }
    let recorder = {
        let leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
        leases.get(&lease_id).and_then(|lease| {
            lease.purchase_mail_fixture.as_ref().map(|fixture| Arc::clone(&fixture.recorder))
        })
    };
    let Some(recorder) = recorder else {
        return failure(StatusCode::NOT_FOUND, "purchase mail recorder is not enabled");
    };
    let accepted = recorder.accepted.lock().unwrap_or_else(|error| error.into_inner());
    json_response(StatusCode::OK, json!({"ok":true,"data":{"messages":*accepted}}))
}

async fn create_recorder() -> Result<(Fixture, u16, String)> {
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let port = listener.local_addr()?.port();
    let api_key = format!("it-mail-{}", id_generator::next_id());
    let recorder =
        Arc::new(Recorder { authorization: format!("Bearer {api_key}"), accepted: Mutex::new(Vec::new()) });
    let router = Router::new()
        .route("/emails", post(accept))
        .layer(DefaultBodyLimit::max(1024 * 1024))
        .with_state(Arc::clone(&recorder));
    let task = tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, router).await {
            tracing::warn!(%error, "purchase mail recorder terminated");
        }
    });
    Ok((Fixture { recorder, task }, port, api_key))
}

async fn accept(
    State(recorder): State<Arc<Recorder>>,
    headers: HeaderMap,
    Json(message): Json<Value>,
) -> Response {
    if headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok())
        != Some(recorder.authorization.as_str())
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let idempotency_key = headers.get("idempotency-key").and_then(|value| value.to_str().ok());
    let recipients = message["to"].as_array();
    if idempotency_key.is_none_or(str::is_empty)
        || message["from"] != "orders@example.test"
        || !recipients.is_some_and(|to| {
            to.len() == 1 && to[0].as_str().is_some_and(|recipient| recipient.ends_with("@example.test"))
        })
        || message["html"].as_str().is_none_or(str::is_empty)
        || message["attachments"].as_array().is_none_or(|items| items.len() != 1)
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut accepted = recorder.accepted.lock().unwrap_or_else(|error| error.into_inner());
    if accepted.len() >= 16 {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let id = format!("erp-it-resend-{}", accepted.len() + 1);
    accepted.push(json!({"id":id,"idempotency_key":idempotency_key,"message":message}));
    (StatusCode::CREATED, Json(json!({"id":id}))).into_response()
}

fn failure(status: StatusCode, error: &str) -> Response {
    json_response(status, json!({"ok":false,"error":error}))
}
