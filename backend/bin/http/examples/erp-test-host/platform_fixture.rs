//! Construct historical identity records inside an isolated integration lease.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use erp_http_core::http::auth::JwtEngine;
use erp_http_core::http::login_fixture::{IntegrationLoginFixture, LoginFixtureMode};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum PlatformFixture {
    PaddedAvatar { id: String },
    BlankAvatar { id: String },
    MalformedAccountRead { id: String },
    DisabledRole { id: String },
    RoleInheritance { child: String, parent: String },
    FutureLeader { id: String, leader: String },
    DisabledOrganization { id: String },
    ExpiredToken { token: String },
    HoldAdmittedLogins,
    FillGlobalLoginWindow,
    TrackLoginWindow,
    AdvanceLoginWindow,
    LoginArrived,
    ReleaseAdmittedLogins,
}

pub(super) async fn change(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(input): Json<PlatformFixture>,
) -> Response {
    let database = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => database,
        Err(response) => return response,
    };
    match apply(&state, &lease_id, state.client.database(&database), input).await {
        Ok(data) => json_response(StatusCode::OK, json!({"ok":true,"data":data})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok":false,"error":error.to_string()}))
        },
    }
}

async fn apply(state: &HostState, lease_id: &str, db: Database, input: PlatformFixture) -> Result<Value> {
    match input {
        PlatformFixture::PaddedAvatar { id } => {
            update_account(&db, &id, doc! {"avatar": " https://example.invalid/avatar.png  "}).await?;
        },
        PlatformFixture::BlankAvatar { id } => {
            update_account(&db, &id, doc! {"avatar": "   "}).await?;
        },
        PlatformFixture::MalformedAccountRead { id } => {
            update_account(&db, &id, doc! {"status": -1_i32}).await?;
        },
        PlatformFixture::DisabledRole { id } => {
            let changed = db
                .collection::<Document>("roles")
                .update_one(doc! {"id":id,"system":false,"disabled":false}, doc! {"$set":{"disabled":true}})
                .await?;
            ensure_updated(changed.modified_count)?;
        },
        PlatformFixture::RoleInheritance { child, parent } => {
            if child == parent || [child.as_str(), parent.as_str()].contains(&"role-root") {
                return Err("invalid historical role relation".into());
            }
            let roles = db.collection::<Document>("roles");
            if roles.count_documents(doc! {"id":{"$in":[&child,&parent]}, "system":false}).await? != 2 {
                return Err("the two ordinary roles must already exist".into());
            }
            let child = format!("role:{child}");
            let parent = format!("role:{parent}");
            let id = format!("g\u{1f}g\u{1f}{child}\u{1f}{parent}");
            db.collection::<Document>("casbin_rules")
                .insert_one(doc! {
                    "_id":id,"sec":"g","ptype":"g","values":[child,parent]
                })
                .await?;
        },
        PlatformFixture::FutureLeader { id, leader } => {
            let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?;
            let changed = db
                .collection::<Document>("org_units")
                .update_one(
                    doc! {"id": &id, "kind":"team", "leader.user_id":leader},
                    doc! {"$set":{"leader.assigned_at":now + 3600}},
                )
                .await?;
            ensure_updated(changed.modified_count)?;
        },
        PlatformFixture::DisabledOrganization { id } => {
            let changed = db
                .collection::<Document>("org_units")
                .update_one(
                    doc! {"id":&id,"kind":"department","enabled":true},
                    doc! {"$set":{"enabled":false}},
                )
                .await?;
            ensure_updated(changed.modified_count)?;
        },
        PlatformFixture::ExpiredToken { token } => {
            let engine =
                JwtEngine::new(format!("erp-it-in-process-jwt-signing-key:{}", state.admin_password))?;
            return Ok(json!(engine.expire_integration_token(&token)?));
        },
        PlatformFixture::HoldAdmittedLogins => {
            install_login_fixture(state, lease_id, LoginFixtureMode::HoldAdmitted)?
        },
        PlatformFixture::FillGlobalLoginWindow => {
            install_login_fixture(state, lease_id, LoginFixtureMode::FillGlobalWindow)?
        },
        PlatformFixture::TrackLoginWindow => {
            install_login_fixture(state, lease_id, LoginFixtureMode::TrackWindow)?
        },
        PlatformFixture::AdvanceLoginWindow => login_fixture(state, lease_id)?.advance_window()?,
        PlatformFixture::LoginArrived => {
            return Ok(json!(
                login_fixture(state, lease_id)?.arrived().ok_or("the lease has no login gate")?
            ));
        },
        PlatformFixture::ReleaseAdmittedLogins => {
            if !login_fixture(state, lease_id)?.release() {
                return Err("the lease has no login gate".into());
            }
        },
    }
    Ok(Value::Null)
}

fn install_login_fixture(state: &HostState, lease_id: &str, mode: LoginFixtureMode) -> Result<()> {
    let mut leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
    let lease = leases.get_mut(lease_id).ok_or("unknown integration lease")?;
    if lease.login_fixture.is_some() {
        return Err("the lease already has a login fixture".into());
    }
    lease.login_fixture = Some(IntegrationLoginFixture::new(mode));
    Ok(())
}

fn login_fixture(state: &HostState, lease_id: &str) -> Result<IntegrationLoginFixture> {
    let leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
    leases
        .get(lease_id)
        .and_then(|lease| lease.login_fixture.clone())
        .ok_or_else(|| "the lease has no login fixture".into())
}

async fn update_account(db: &Database, id: &str, fields: Document) -> Result<()> {
    let changed = db
        .collection::<Document>("accounts")
        .update_one(
            doc! {"id":id,"account":{"$regex":"^erp-it-platform-"},"status":"active"},
            doc! {"$set":fields},
        )
        .await?;
    ensure_updated(changed.modified_count)
}

fn ensure_updated(count: u64) -> Result<()> {
    if count != 1 {
        return Err("one matching integration fixture record must already exist".into());
    }
    Ok(())
}
