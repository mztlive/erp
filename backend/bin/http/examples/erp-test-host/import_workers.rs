//! Drive the production import adapters for a test lease without starting the worker daemon.

use std::sync::Arc;
use std::time::Instant;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use background_runtime::BackgroundTaskAdapter;
use erp_import_wiring::{
    brand_import_process, customer_import_process, product_import_process, supplier_import_process,
};
use serde::Deserialize;
use serde_json::json;

use super::{HostState, JsonError, json_response};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImportTick {
    max_rows: Option<usize>,
}

pub(super) async fn tick(
    State(state): State<Arc<HostState>>,
    Path((lease_id, worker)): Path<(String, String)>,
    Query(tick): Query<ImportTick>,
    headers: HeaderMap,
) -> Response {
    if let Some(response) = state.unauthorized_control(&headers) {
        return response;
    }
    state.touch();
    let app = {
        let mut leases = state.active_leases.lock().unwrap_or_else(|e| e.into_inner());
        let Some(lease) = leases.get_mut(&lease_id) else {
            return (StatusCode::NOT_FOUND, JsonError("unknown lease")).into_response();
        };
        lease.last_active = Instant::now();
        lease.app.worker_state().application().clone()
    };
    let outcome = match (worker.as_str(), tick.max_rows) {
        ("brand", Some(max_rows)) => brand_import_process(&app).run_integration_slice(max_rows).await,
        ("brand", None) => brand_import_process(&app).run_due().await,
        ("customer", None) => customer_import_process(&app).run_due().await,
        ("product", None) => product_import_process(&app).run_due().await,
        ("supplier", None) => supplier_import_process(&app).run_due().await,
        _ => return (StatusCode::NOT_FOUND, JsonError("unknown import worker")).into_response(),
    };
    match outcome {
        Ok(processed) => json_response(StatusCode::OK, json!({"ok": true, "processed": processed})),
        Err(error) => {
            json_response(StatusCode::INTERNAL_SERVER_ERROR, json!({"ok": false, "error": error.to_string()}))
        },
    }
}
