use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use serde::Deserialize;
use serde_json::json;

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum FulfillmentKind {
    ElectronicDelivery,
    ServiceFulfillment,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReadRequest {
    kind: FulfillmentKind,
    record_id: String,
}

pub(super) async fn read(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<ReadRequest>,
) -> Response {
    let database = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => database,
        Err(response) => return response,
    };
    match evidence(state.client.database(&database), request).await {
        Ok(id) => json_response(StatusCode::OK, json!({"ok":true,"data":id})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok":false,"error":error.to_string()}))
        },
    }
}

async fn evidence(database: Database, request: ReadRequest) -> Result<Option<String>> {
    let id = request.record_id;
    if id.len() != 32 || id.bytes().any(|byte| !byte.is_ascii_hexdigit()) {
        return Err("expected a generated fulfillment record ID".into());
    }
    let collection = match request.kind {
        FulfillmentKind::ElectronicDelivery => "electronic_deliveries",
        FulfillmentKind::ServiceFulfillment => "service_fulfillments",
    };
    let record = database
        .collection::<Document>(collection)
        .find_one(doc! {"id":id,"status":"CONFIRMED"})
        .projection(doc! {"_id":0,"evidence_attachment_id":1})
        .await?
        .ok_or("the current lease has no matching confirmed fulfillment record")?;
    match record.get("evidence_attachment_id") {
        Some(mongodb::bson::Bson::String(id)) => Ok(Some(id.clone())),
        None | Some(mongodb::bson::Bson::Null) => Ok(None),
        Some(_) => Err("fulfillment evidence reference has an unexpected storage type".into()),
    }
}
