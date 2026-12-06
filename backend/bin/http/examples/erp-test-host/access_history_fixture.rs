//! Restore specific missing historical access facts in an isolated fixture database.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::bson::{Document, doc};
use mongodb::{ClientSession, Database};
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
    OmitNativeInvoiceGrant,
    InstallLegacyWorkItemScope,
    PrepareInitialEmptyOrganization,
}

pub(super) async fn change(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
    Json(command): Json<ChangeRequest>,
) -> Response {
    let name = match state.fixture_db_name(&headers, &lease_id) {
        Ok(name) => name,
        Err(response) => return response,
    };
    match restore(state.client.database(&name), command).await {
        Ok(()) => json_response(StatusCode::OK, json!({"ok":true})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok":false,"error":error.to_string()}))
        },
    }
}

async fn restore(db: Database, command: ChangeRequest) -> Result<()> {
    let actor = db
        .collection::<Document>("accounts")
        .find_one(doc! {
            "id":&command.owner_id, "status":"active", "deleted_at":NOT_DELETED_TIMESTAMP_BSON,
        })
        .await?
        .ok_or("fixture owner must be an active lease account")?;
    let mut session = db.client().start_session().await?;
    session.start_transaction().await?;
    let result = match command.operation {
        Operation::OmitNativeInvoiceGrant => omit_invoice_event(&db, &mut session, &command).await,
        Operation::InstallLegacyWorkItemScope if actor.get_str("account")? == "admin" => {
            legacy_scope(&db, &mut session, &command).await
        },
        Operation::PrepareInitialEmptyOrganization if actor.get_str("account")? == "admin" => {
            empty_organization(&db, &mut session, &command).await
        },
        _ => Err("historical access changes require the lease administrator".into()),
    };
    match result {
        Ok(()) => Ok(session.commit_transaction().await?),
        Err(error) => {
            session.abort_transaction().await?;
            Err(error)
        },
    }
}

async fn omit_invoice_event(
    db: &Database,
    session: &mut ClientSession,
    command: &ChangeRequest,
) -> Result<()> {
    let active = NOT_DELETED_TIMESTAMP_BSON;
    let filter = doc! {
        "source.rule":"invoice_approved", "source.business_type":"sales_invoice_request",
        "source.business_id":&command.record_id, "source.recipient":&command.owner_id,
        "status":"pending", "evidence.payload.type":"invoice_approved",
        "evidence.payload.approval_instance_id":{"$type":"string"},"deleted_at":active,
    };
    let events = db.collection::<Document>("resource_grant_events");
    let event = events
        .find_one(filter.clone())
        .session(&mut *session)
        .await?
        .ok_or("expected the actual unprocessed invoice approval grant")?;
    let sources = db.collection::<Document>("resource_grant_sources");
    if sources
        .find_one(doc! {"key":event.get_document("source")?,"deleted_at":active})
        .session(&mut *session)
        .await?
        .is_some()
    {
        return Err("fixture requires an approval grant with no published authorization".into());
    }
    let removed = events.delete_one(filter).session(&mut *session).await?;
    if removed.deleted_count != 1 {
        return Err("expected to omit exactly one native invoice approval event".into());
    }
    Ok(())
}

async fn legacy_scope(db: &Database, session: &mut ClientSession, command: &ChangeRequest) -> Result<()> {
    let active = NOT_DELETED_TIMESTAMP_BSON;
    db.collection::<Document>("accounts")
        .find_one(doc! {
            "id":&command.record_id,"account":"it-legacy-scope-manager","status":"active","deleted_at":active,
        })
        .session(&mut *session)
        .await?
        .ok_or("legacy policy fixture requires the dedicated target account")?;
    let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?;
    db.collection::<Document>("person_data_scopes")
        .insert_one(doc! {
            "id":id_generator::next_id(),"version":1,"created_at":now,"updated_at":now,"deleted_at":active,
            "user_id":&command.record_id,"resource":"work_item","action":"manage",
            "expression":{"additive":false,"history_read":false,"condition":null,"alternatives":[[]]},
        })
        .session(&mut *session)
        .await?;
    let revision = db
        .collection::<Document>("casbin_policy_state")
        .update_one(doc! {"_id":"policy","revision":{"$gte":1}}, doc! {"$set":{"revision":1_i64}})
        .session(&mut *session)
        .await?;
    if revision.matched_count != 1 {
        return Err("policy revision has no established baseline".into());
    }
    Ok(())
}

async fn empty_organization(
    db: &Database,
    session: &mut ClientSession,
    command: &ChangeRequest,
) -> Result<()> {
    let active = NOT_DELETED_TIMESTAMP_BSON;
    let org = &command.record_id;
    db.collection::<Document>("org_units")
        .find_one(doc! {
            "id":org,"name":"有未结历史业务的空部门","enabled":true,"deleted_at":active,
        })
        .session(&mut *session)
        .await?
        .ok_or("fixture requires the dedicated active organization")?;
    let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?;
    if db.collection::<Document>("org_memberships").find_one(doc! {
        "org_unit_id":org,"valid_from":{"$lte":now},"$or":[{"valid_to":null},{"valid_to":{"$gt":now}}],"deleted_at":active,
    }).session(&mut *session).await?.is_some() {
        return Err("the historical organization still has a current member".into());
    }
    db.collection::<Document>("integration_error_tasks").find_one(doc! {
        "owner_org_unit_id":org,"owner_user_id":&command.owner_id,"status":{"$nin":["resolved","closed"]},"deleted_at":active,
    }).session(&mut *session).await?.ok_or("expected a real unsettled integration task attached to the organization")?;
    let revision = db
        .collection::<Document>("org_revisions")
        .update_one(
            doc! {"id":"organization","revision":{"$gt":1},"deleted_at":active},
            doc! {"$set":{"revision":1_i64}},
        )
        .session(&mut *session)
        .await?;
    if revision.modified_count != 1 {
        return Err("failed to reconstruct organization revision one".into());
    }
    Ok(())
}
