//! Historical file-task conditions that cannot be produced without waiting for retention periods.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_support::BulkJobExt;
use mongodb::Database;
use mongodb::bson::{Binary, Bson, Document, doc};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{HostState, Result, json_response};

const CONTEXT_FORMAT: &str = "data_transfer_context_v1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChangeRequest {
    owner_id: String,
    job_id: String,
    operation: Operation,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Operation {
    ExpireContext,
    ExpireResult,
    RemoveResultReference,
    BumpResultVersion,
    MaterializeUnknownSupply,
}

pub(super) async fn change(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
    Json(command): Json<ChangeRequest>,
) -> Response {
    let db_name = match state.fixture_db_name(&headers, &lease_id) {
        Ok(db_name) => db_name,
        Err(response) => return response,
    };
    let result = if matches!(command.operation, Operation::MaterializeUnknownSupply) {
        let app = {
            let leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
            leases.get(&lease_id).map(|lease| lease.app.worker_state().application().clone())
        };
        match app {
            Some(app) => erp_import_wiring::data_transfer_process(&app)
                .integration_materialize_unknown_supply(&command.job_id, &command.owner_id)
                .await
                .map_err(Into::into),
            None => Err("data transfer lease ended".into()),
        }
    } else {
        apply(state.client.database(&db_name), command).await
    };
    match result {
        Ok(()) => json_response(StatusCode::OK, json!({"ok": true})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn apply(db: Database, command: ChangeRequest) -> Result<()> {
    let elapsed = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())? - 60;
    let jobs = db.collection::<Document>(Database::BACKGROUND_JOBS);
    let job = doc! {
        "id": &command.job_id,
        "requested_by": &command.owner_id,
        "domain_job_type": "DATA_TRANSFER",
        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
    };
    if matches!(command.operation, Operation::ExpireContext) {
        jobs.find_one(job).await?.ok_or("fixture requires an owned data transfer in this lease")?;
        let contexts = db.collection::<Document>(Database::BACKGROUND_JOB_INPUTS);
        let mut filter = doc! { "_id": command.job_id, "format": CONTEXT_FORMAT };
        let current = contexts.find_one(filter.clone()).await?.ok_or("fixture requires persisted context")?;
        let original = match current.get("payload") {
            Some(Bson::Binary(payload)) => payload,
            _ => return Err("persisted context must contain a binary payload".into()),
        };
        let mut context: Value = serde_json::from_slice(&original.bytes)?;
        if context["expires_at"].as_i64().is_none_or(|at| at <= elapsed) {
            return Err("fixture requires an initially unexpired context".into());
        }
        context["expires_at"] = json!(elapsed);
        let replacement = Binary { subtype: original.subtype, bytes: serde_json::to_vec(&context)? };
        filter.insert("payload", original.clone());
        let write = contexts.update_one(filter, doc! { "$set": { "payload": replacement } }).await?;
        return verify(write.modified_count);
    }
    let mut completed = job;
    completed.insert("status", "succeeded");
    completed.insert("finished_at", doc! { "$ne": Bson::Null });
    completed.insert("result_expires_at", doc! { "$gt": elapsed + 60 });
    completed.insert("result_file_asset_id", doc! { "$ne": Bson::Null });
    let update = match command.operation {
        Operation::ExpireResult => doc! { "$set":{ "result_expires_at": elapsed }, "$inc": { "version":1 } },
        Operation::RemoveResultReference => {
            doc! { "$set":{ "result_file_asset_id":Bson::Null }, "$inc": { "version":1 } }
        },
        Operation::BumpResultVersion => doc! { "$inc": { "version":1 } },
        Operation::ExpireContext | Operation::MaterializeUnknownSupply => unreachable!(),
    };
    let write = jobs.update_one(completed, update).await?;
    verify(write.modified_count)
}

fn verify(modified: u64) -> Result<()> {
    if modified != 1 {
        return Err("fixture expected exactly one matching transfer state update".into());
    }
    Ok(())
}
