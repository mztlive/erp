//! Lease-owned historical approval conditions for integration API tests.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};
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
    AdvanceOpenApprovalTask,
    StampStructuralBlocker,
    AdvanceBlockedExecution,
    AdvanceBlockedInstance,
    RemoveOwnedCopySnapshot,
    QuarantineOwnedFrozenAsset,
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
    match apply(state.client.database(&db_name), command).await {
        Ok(()) => json_response(StatusCode::OK, json!({"ok": true})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn apply(db: Database, command: ChangeRequest) -> Result<()> {
    let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?;
    let id = command.record_id;
    let owner = command.owner_id;
    let active = NOT_DELETED_TIMESTAMP_BSON;
    let changed = match command.operation {
        Operation::StampStructuralBlocker => {
            stamp_structural_blocker(&db, &id, &owner).await?;
            1
        },
        Operation::AdvanceBlockedExecution => {
            let instance = db.collection::<Document>("approval_process_instances").find_one(doc! {
                "id":&id,"started_by":owner,"status":"BLOCKED","blocker_code":"APPROVER_ACCOUNT_INACTIVE","deleted_at":active,
            }).await?.ok_or("fixture requires the owner's recoverable blocked approval")?;
            db.collection::<Document>("approval_node_executions").update_one(doc! {
                "id":instance.get_str("current_node_execution_id")?,"process_instance_id":id,
                "status":"BLOCKED","blocker_code":"APPROVER_ACCOUNT_INACTIVE","deleted_at":active,
            }, doc! {"$set":{"updated_at":now},"$inc":{"version":1}}).await?.modified_count
        },
        Operation::AdvanceBlockedInstance => db.collection::<Document>("approval_process_instances").update_one(doc! {
            "id":id,"started_by":owner,"status":"BLOCKED","blocker_code":"OPEN_TASK_CONFLICT","deleted_at":active,
        }, doc! {"$set":{"updated_at":now},"$inc":{"version":1}}).await?.modified_count,
        Operation::AdvanceOpenApprovalTask => db.collection::<Document>("work_items").update_one(doc! {
            "id":id, "owner_user_id":owner, "work_item_type":"DOCUMENT_APPROVAL", "status":"OPEN", "version":1,
            "approval_node_execution_id":{"$type":"string"}, "deleted_at":active,
        }, doc! {"$set":{"last_activity_at":now,"updated_at":now},"$inc":{"version":1}}).await?.modified_count,
        Operation::RemoveOwnedCopySnapshot => {
            let receipt = db.collection::<Document>("approval_copy_receipts").find_one(doc! {
                "id":&id, "recipient_user_id":&owner, "delivered":true, "deleted_at":active,
            }).await?.ok_or("fixture requires the owner's genuine delivered copy receipt")?;
            db.collection::<Document>("approval_subject_snapshots").update_one(doc! {
                "id":receipt.get_str("snapshot_id")?, "approval_process_instance_id":receipt.get_str("instance_id")?,
                "deleted_at":active,
            }, doc! {"$set":{"deleted_at":now}}).await?.modified_count
        },
        Operation::QuarantineOwnedFrozenAsset => {
            db.collection::<Document>("approval_subject_snapshots").find_one(doc! {
                "payload.submitted_by":&owner, "material_files.file_asset_id":&id, "deleted_at":active,
            }).await?.ok_or("fixture requires the owner's genuinely frozen approval asset")?;
            db.collection::<Document>("file_assets").update_one(doc! {
                "id":id, "created_by":owner, "file_name":"sales-order-evidence.pdf",
                "security_scan_status":"content_checked", "destroyed_at":null, "deleted_at":active,
            }, doc! {"$set":{"security_scan_status":"quarantined"}}).await?.modified_count
        },
    };
    if changed != 1 {
        return Err("fixture expected exactly one approval record in its initial state".into());
    }
    Ok(())
}

// An older persisted structural blocker can be verified without bypassing modern approval routing.
async fn stamp_structural_blocker(db: &Database, id: &str, owner: &str) -> Result<()> {
    let active = NOT_DELETED_TIMESTAMP_BSON;
    let mut session = db.client().start_session().await?;
    session.start_transaction().await?;
    let instances = db.collection::<Document>("approval_process_instances");
    let instance_filter = doc! {
        "id":id,"started_by":owner,"status":"BLOCKED", "blocker_code":"APPROVER_ACCOUNT_INACTIVE", "deleted_at":active,
    };
    let instance = instances
        .find_one(instance_filter.clone())
        .session(&mut session)
        .await?
        .ok_or("fixture requires an owned blocked approval with the real original reason")?;
    let execution_id = instance.get_str("current_node_execution_id")?;
    let open = db
        .collection::<Document>("work_items")
        .find_one(doc! {
            "approval_node_execution_id":execution_id,"status":"OPEN","deleted_at":active,
        })
        .session(&mut session)
        .await?;
    if open.is_some() {
        return Err("historical blocked execution still has an open task".into());
    }
    let execution_filter = doc! {
        "id":execution_id,"process_instance_id":id,"status":"BLOCKED","node_name":"独立终审",
        "blocker_code":"APPROVER_ACCOUNT_INACTIVE","deleted_at":active,
    };
    let update = doc! {"$set":{"blocker_code":"OPEN_TASK_CONFLICT"}};
    let execution = db
        .collection::<Document>("approval_node_executions")
        .update_one(execution_filter, update.clone())
        .session(&mut session)
        .await?;
    let instance = instances.update_one(instance_filter, update).session(&mut session).await?;
    if execution.modified_count != 1 || instance.modified_count != 1 {
        session.abort_transaction().await?;
        return Err("historical blocker requires one matching instance and one blocked execution".into());
    }
    Ok(session.commit_transaction().await?)
}
