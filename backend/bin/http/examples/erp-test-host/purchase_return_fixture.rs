//! Restore the historical approval metadata of an actual, not yet shipped warehouse return.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::common::time::Instant;
use erp_returns::entity::returns::{PurchaseReturnStatus, ReturnMode};
use erp_returns::repository::ReturnsExt;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, Transactional, mongo_ops};
use serde::Deserialize;
use serde_json::json;

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PrepareRequest {
    order_id: String,
    expected_version: u64,
}

pub(super) async fn prepare(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<PrepareRequest>,
) -> Response {
    let database = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => state.client.database(&database),
        Err(response) => return response,
    };
    let result = database
        .client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move { restore(&database, request, executor).await })
        })
        .await;
    match result {
        Ok(version) => json_response(StatusCode::OK, json!({"ok": true, "data": version})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn restore(db: &Database, request: PrepareRequest, executor: &mut dyn Executor) -> Result<u64> {
    let order = db
        .purchase_return_orders()
        .find_by_id(&request.order_id, executor)
        .await?
        .ok_or("unknown purchase return in this lease")?;
    if order.base.version != request.expected_version
        || order.stable.status != PurchaseReturnStatus::PendingExecution
        || order.return_mode != ReturnMode::CompanyWarehouseToSupplier
        || order.sales_return_case_id.is_some()
        || order.approval_subject_version != 1
        || order.debit_amount.is_none()
        || order.debit_posted_at.is_some()
        || order.debit_posted_amount.is_some()
        || order.outbound_note.is_some()
    {
        return Err("fixture requires an independently approved and unshipped warehouse return at its current version".into());
    }
    let lines = db
        .purchase_return_lines()
        .find_many(doc! {"purchase_return_order_id": &request.order_id}, executor)
        .await?;
    let [line] = lines.as_slice() else {
        return Err("fixture requires exactly one return line".into());
    };
    if line.warehouse_id.is_none() || line.line_debit_amount.is_none() {
        return Err("fixture requires the real approved warehouse line and proposed amount".into());
    }

    let now = Instant::now().unix_secs();
    let line_result = mongo_ops::update_one(
        &db.collection::<Document>(Database::PURCHASE_RETURN_LINES),
        doc! {"id": &line.base.id, "version": i64::try_from(line.base.version)?, "deleted_at": NOT_DELETED_TIMESTAMP_BSON},
        doc! {"$unset": {"line_debit_amount": "", "reference_unit_cost_gross": ""},
              "$set": {"updated_at": now}, "$inc": {"version": 1}},
        false,
        executor,
    ).await?;
    let order_result = mongo_ops::update_one(
        &db.collection::<Document>(Database::PURCHASE_RETURN_ORDERS),
        doc! {"id": &order.base.id, "version": i64::try_from(order.base.version)?, "deleted_at": NOT_DELETED_TIMESTAMP_BSON},
        doc! {"$unset": {"debit_amount": "", "amount_adjustment_reason": ""},
              "$set": {"approval_subject_version": 0, "updated_at": now}, "$inc": {"version": 1}},
        false,
        executor,
    ).await?;
    if line_result.modified_count != 1 || order_result.modified_count != 1 {
        return Err("the return or its line changed during fixture preparation".into());
    }
    order.base.version.checked_add(1).ok_or_else(|| "purchase return version overflow".into())
}
