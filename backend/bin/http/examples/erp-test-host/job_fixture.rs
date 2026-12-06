//! Pause real job and snapshot state machines at their documented checkpoints.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use erp_core::common::time::Instant;
use erp_support::{BulkJobExt, ItemStatus, JobStatus, JobType, SelectionItemStatus, SelectionStatus};
use mongodb::Database;
use mongodb::bson::doc;
use persistence_core::{Executor, Transactional};
use serde::Deserialize;
use serde_json::json;

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChangeRequest {
    operation: Operation,
    record_id: String,
    owner_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Operation {
    ClaimImport,
    ClaimExport,
    CompleteGenericSuccess,
    AgeBrandImportClaim,
    AdvancePendingJob,
    AdvancePendingSnapshot,
    ExecuteSnapshot,
    RecordMixedSnapshotItems,
}

pub(super) async fn change(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<ChangeRequest>,
) -> Response {
    let database = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => state.client.database(&database),
        Err(response) => return response,
    };
    let result = database
        .client()
        .clone()
        .with_transaction(move |executor| Box::pin(async move { apply(&database, request, executor).await }))
        .await;
    match result {
        Ok(()) => json_response(StatusCode::OK, json!({"ok": true})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn apply(db: &Database, request: ChangeRequest, executor: &mut dyn Executor) -> Result<()> {
    let ChangeRequest { operation, record_id, owner_id } = request;
    match operation {
        Operation::ClaimExport | Operation::CompleteGenericSuccess => {
            let jobs = db.background_jobs();
            let mut job = jobs.find_by_id(&record_id, executor).await?.ok_or("unknown job in this lease")?;
            if job.requested_by != owner_id
                || job.base.version != 1
                || job.status != JobStatus::Pending
                || job.total_count != 1
                || job.processed_count != 0
            {
                return Err("fixture requires the owner's initial single-item pending job".into());
            }
            let now = Instant::now();
            if matches!(operation, Operation::ClaimExport) {
                if job.job_type != JobType::Export
                    || job.domain_job_type.as_deref() != Some("DATA_TRANSFER")
                    || job.input_file_asset_id.is_none()
                    || job.result_file_asset_id.is_some()
                {
                    return Err("fixture can claim only a real file export with a persisted source".into());
                }
                job.start(now)?;
            } else {
                if job.job_type != JobType::Batch || job.domain_job_type.is_some() {
                    return Err("fixture expects an ordinary batch job without a domain runner".into());
                }
                let repository = db.background_job_items();
                let mut items = repository
                    .find_many_sorted(doc! {"background_job_id": &record_id}, doc! {"item_no": 1}, executor)
                    .await?;
                let [item] = items.as_mut_slice() else {
                    return Err("fixture requires one existing batch job item".into());
                };
                job.start(now)?;
                item.record_result(ItemStatus::Success, None, None, None, None)?;
                job.record_progress(1, 0, 0, now)?;
                job.mark_succeeded(now)?;
                repository.update(item, executor).await?;
            }
            jobs.update(&mut job, executor).await?;
        },
        Operation::ClaimImport | Operation::AdvancePendingJob => {
            let jobs = db.background_jobs();
            let mut job = jobs.find_by_id(&record_id, executor).await?.ok_or("unknown job in this lease")?;
            if job.requested_by != owner_id || job.base.version != 1 || job.status != JobStatus::Pending {
                return Err("fixture requires the owner's initial pending job".into());
            }
            if matches!(operation, Operation::ClaimImport) {
                let known_import = match job.domain_job_type.as_deref() {
                    Some("BRAND_IMPORT" | "CUSTOMER_IMPORT" | "SUPPLIER_IMPORT" | "DATA_TRANSFER") => true,
                    Some(domain) => domain == erp_support::PRODUCT_IMPORT_DOMAIN_JOB_TYPE,
                    None => false,
                };
                if job.job_type != JobType::Import || !known_import {
                    return Err("fixture can claim only a supported real import".into());
                }
                job.start(Instant::now())?;
            } else if job.domain_job_type.is_some() {
                return Err("fixture can advance a pending job revision only for generic jobs".into());
            }
            jobs.update(&mut job, executor).await?;
        },
        Operation::AgeBrandImportClaim => {
            let jobs = db.background_jobs();
            let mut job = jobs.find_by_id(&record_id, executor).await?.ok_or("unknown job in this lease")?;
            if job.requested_by != owner_id
                || job.domain_job_type.as_deref() != Some("BRAND_IMPORT")
                || job.job_type != JobType::Import
                || job.status != JobStatus::Running
                || job.total_count != 3
                || job.processed_count != 1
                || job.success_count != 1
                || job.finished_at.is_some()
            {
                return Err(
                    "fixture requires the owner's running three-row brand job with one committed success"
                        .into(),
                );
            }
            job.last_progress_at = Some(Instant::from_unix_secs(Instant::now().unix_secs() - 121));
            jobs.update(&mut job, executor).await?;
        },
        Operation::AdvancePendingSnapshot
        | Operation::ExecuteSnapshot
        | Operation::RecordMixedSnapshotItems => {
            let snapshots = db.bulk_selection_snapshots();
            let mut snapshot =
                snapshots.find_by_id(&record_id, executor).await?.ok_or("unknown snapshot in this lease")?;
            if snapshot.created_by != owner_id || !snapshot.is_valid_at(Instant::now()) {
                return Err("fixture requires the owner's unexpired snapshot".into());
            }
            match operation {
                Operation::AdvancePendingSnapshot if snapshot.status == SelectionStatus::Pending => {},
                Operation::ExecuteSnapshot => {
                    if snapshot.status == SelectionStatus::Pending && snapshot.base.version == 1 {
                        snapshot.confirm()?;
                        snapshots.update(&mut snapshot, executor).await?;
                    }
                    if snapshot.base.version != 2 {
                        return Err("fixture requires the initial confirmed snapshot".into());
                    }
                    snapshot.start_execution()?;
                },
                Operation::RecordMixedSnapshotItems if snapshot.status == SelectionStatus::Executing => {
                    let items = db.bulk_selection_items();
                    let mut frozen = items
                        .find_many_sorted(
                            doc! {"selection_snapshot_id": &record_id},
                            doc! {"object_id": 1},
                            executor,
                        )
                        .await?;
                    let [success, failure] = frozen.as_mut_slice() else {
                        return Err("fixture needs exactly two frozen items".into());
                    };
                    success.record_result(SelectionItemStatus::Success, None)?;
                    failure.record_result(SelectionItemStatus::Failed, Some("CONFLICT".to_owned()))?;
                    items.update(success, executor).await?;
                    items.update(failure, executor).await?;
                    snapshot.complete()?;
                },
                _ => return Err("unexpected snapshot state for this test checkpoint".into()),
            }
            snapshots.update(&mut snapshot, executor).await?;
        },
    }
    Ok(())
}
