//! Seed same-second inbox records for a single test lease.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use entity_core::BaseModel;
use erp_notification::{Notification, NotificationData};
use id_generator::next_id;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Repository, Transactional};
use serde::Deserialize;
use serde_json::json;

use super::{HostState, JsonError, Result, json_response};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SeedRequest {
    recipient_id: String,
    count: u32,
}

pub(super) async fn seed(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
    Json(seed): Json<SeedRequest>,
) -> Response {
    let db_name = match state.fixture_db_name(&headers, &lease_id) {
        Ok(db_name) => db_name,
        Err(response) => return response,
    };
    match seed_inbox(state.client.database(&db_name), seed).await {
        Ok(ids) => json_response(StatusCode::OK, json!({"ok": true, "data": ids})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct InvalidInboxRequest {
    recipient_id: String,
}

/// Give the real Mongo notification reader a single undecodable record for this inbox.
pub(super) async fn seed_storage_error(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
    Json(request): Json<InvalidInboxRequest>,
) -> Response {
    let db = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => state.client.database(&database),
        Err(response) => return response,
    };
    let result = async {
        let recipient_id = request.recipient_id;
        let ids =
            seed_inbox(db.clone(), SeedRequest { recipient_id: recipient_id.clone(), count: 1 }).await?;
        let result = db
            .collection::<Document>("notifications")
            .update_one(doc! {"id": &ids[0], "recipient_id": recipient_id}, doc! {"$set": {"title": 1}})
            .await?;
        if result.modified_count != 1 {
            return Err("fixture notification was not updated".into());
        }
        Ok::<(), super::BoxError>(())
    }
    .await;
    match result {
        Ok(()) => json_response(StatusCode::OK, json!({"ok": true})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

pub(super) async fn feed(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path((lease_id, action)): Path<(String, String)>,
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
        lease.last_active = Instant::now();
        let slot = lease.app.worker_state();
        match action.as_str() {
            "stop" if lease.notification_feed_started => {
                slot.notification_feed.stop();
                return json_response(StatusCode::OK, json!({"ok": true}));
            },
            "stop" => {
                return (StatusCode::CONFLICT, JsonError("notification stream has not started"))
                    .into_response();
            },
            "start" if !lease.notification_feed_started => {
                let application = slot.application();
                let db = application.db();
                let sources = erp_runtime::notification_sources::sources(&db, &application.notifications());
                if let Err(error) = slot.notification_feed.start(db, sources, slot.tasks()) {
                    return json_response(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        json!({"ok": false, "error": error.to_string()}),
                    );
                }
                lease.notification_feed_started = true;
            },
            "start" => {},
            _ => {
                return (StatusCode::NOT_FOUND, JsonError("unknown notification fixture action"))
                    .into_response();
            },
        }
        slot
    };
    let ready = tokio::time::timeout(Duration::from_secs(5), async {
        while !slot.notification_feed.hub.is_available() {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await;
    if ready.is_err() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            JsonError("MongoDB notification change stream did not become ready"),
        )
            .into_response();
    }
    json_response(StatusCode::OK, json!({"ok": true}))
}

async fn seed_inbox(db: Database, seed: SeedRequest) -> Result<Vec<String>> {
    if !(1..=100).contains(&seed.count) {
        return Err("notification fixture expects 1–100 records".into());
    }
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    db.client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move {
                let inbox = Repository::new(&db, "notifications");
                let mut ids = Vec::with_capacity(seed.count as usize);
                for index in 1..=seed.count {
                    let id = next_id();
                    let content = NotificationData {
                        dedup_key: format!("erp-it-notification-{id}"),
                        recipient_id: seed.recipient_id.clone(),
                        title: format!("集成测试通知 {index}"),
                        body: "测试租约内的站内通知".to_owned(),
                        href: None,
                    }
                    .normalized()?;
                    let base = BaseModel {
                        created_at: timestamp,
                        updated_at: timestamp,
                        ..BaseModel::new(id.clone())
                    };
                    inbox.create(&Notification { base, content, read_at: None }, executor).await?;
                    ids.push(id);
                }
                Ok(ids)
            })
        })
        .await
}
