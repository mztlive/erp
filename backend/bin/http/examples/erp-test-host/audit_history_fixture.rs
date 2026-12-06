//! Add typed historical audit records to an isolated API test lease.

use std::sync::Arc;

use application_core::AuditActor;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use erp_audit::{
    AuditExt, AuditLog, AuditLogData, AuditLogRepositoryExt, BusinessEventContent, BusinessEventContext,
    BusinessEventResult, registered_action,
};
use erp_core::AccountKind;
use erp_core::ids::AuditEventId;
use erp_identity::entity::access_control::{AuditEvent, AuditEventData, AuditEventResult};
use erp_identity::repository::AccessControlExt;
use mongodb::{Database, bson::doc};
use persistence_core::{Executor, Transactional};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{HostState, Result, json_response};

const LEGACY_ACCOUNT: &str = "it-audit-legacy-actor";
const FIXTURE_ACTOR: &str = "it-audit-historical-operator";
const BUSINESS_NUMBER: &str = "IT-AUDIT-LEGAL+2026";
const HISTORY_TIME: u64 = 1_700_001_000;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Scenario {
    Pagination,
    EventFilters,
    TraceFilter,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SeedRequest {
    scenario: Scenario,
}

pub(super) async fn seed(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
    Json(request): Json<SeedRequest>,
) -> Response {
    let db = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => state.client.database(&database),
        Err(response) => return response,
    };
    let result = db
        .client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move {
                match request.scenario {
                    Scenario::Pagination => pagination(&db, executor).await,
                    Scenario::EventFilters => event_filters(&db, executor).await,
                    Scenario::TraceFilter => trace_filter(&db, executor).await,
                }
            })
        })
        .await;
    match result {
        Ok(data) => json_response(StatusCode::OK, json!({"ok": true, "data": data})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn pagination(db: &Database, executor: &mut dyn Executor) -> Result<Value> {
    let repo = db.audit_logs();
    let active = repo.find_many(doc! {}, executor).await?;
    if active.len() > 25 {
        return Err("audit pagination fixture requires a fresh lease with at most 25 audit records".into());
    }
    let mut active_ids: Vec<String> = active.into_iter().map(|log| log.base.id).collect();
    let mut logs = Vec::new();
    for index in (active_ids.len() as u64)..25 {
        let id = format!("it-audit-pagination-{index:02}");
        logs.push(legacy(&id, FIXTURE_ACTOR, "admin", true, HISTORY_TIME + index)?);
        active_ids.push(id);
    }
    let deleted_id = "it-audit-pagination-deleted";
    logs.push(legacy(deleted_id, FIXTURE_ACTOR, "admin", false, HISTORY_TIME + 25)?);
    repo.create_many_ordered(&logs, executor).await?;
    let mut deleted = logs.pop().ok_or("missing pagination deletion record")?;
    repo.soft_delete(&mut deleted, executor).await?;
    if !deleted.base.is_deleted() {
        return Err("the pagination fixture failed to soft-delete its archived record".into());
    }
    Ok(json!({"active_ids": active_ids, "deleted_id": deleted.base.id}))
}

async fn event_filters(db: &Database, executor: &mut dyn Executor) -> Result<Value> {
    let legacy = legacy("it-audit-legacy", LEGACY_ACCOUNT, "admin", false, HISTORY_TIME)?;
    let legacy_other_resource = historical(
        "it-audit-legacy-other-resource",
        LEGACY_ACCOUNT,
        "auth.login",
        "auth",
        false,
        HISTORY_TIME + 1,
    )?;
    let unknown = structured(
        "admin.update",
        "admin",
        "it-audit-admin-target",
        BUSINESS_NUMBER,
        BusinessEventResult::Unknown,
    )?;
    let succeeded = structured(
        "admin.update",
        "admin",
        "it-audit-admin-target",
        BUSINESS_NUMBER,
        BusinessEventResult::Succeeded,
    )?;
    let other_number = structured(
        "admin.update",
        "admin",
        "it-audit-other-admin",
        "IT-AUDIT-OTHER",
        BusinessEventResult::Unknown,
    )?;
    // A literal plus sign distinguishes the business number from a regex quantifier.
    let plus_decoy = structured(
        "admin.update",
        "admin",
        "it-audit-plus-decoy",
        "IT-AUDIT-LEGAL2026",
        BusinessEventResult::Unknown,
    )?;
    let rejected = structured(
        "admin.update",
        "admin",
        "it-audit-admin-rejected",
        "IT-AUDIT-REJECTED",
        BusinessEventResult::Rejected,
    )?;
    let rejected_other_resource = structured(
        "supplier_offering.revise",
        "supplier_offering",
        "it-audit-supplier-rejected",
        "IT-AUDIT-OTHER-RESOURCE",
        BusinessEventResult::Rejected,
    )?;
    let metadata = json!({
        "business_number": BUSINESS_NUMBER, "unknown_id": unknown.base.id, "rejected_id": rejected.base.id,
        "legacy_id": legacy.base.id, "legacy_account": legacy.actor_account, "legacy_success": legacy.success,
        "legacy_created_at": legacy.base.created_at,
    });
    db.audit_logs()
        .create_many_ordered(
            &[
                legacy,
                legacy_other_resource,
                unknown,
                succeeded,
                other_number,
                plus_decoy,
                rejected,
                rejected_other_resource,
            ],
            executor,
        )
        .await?;
    Ok(metadata)
}

fn legacy(id: &str, account: &str, resource_type: &str, success: bool, created_at: u64) -> Result<AuditLog> {
    historical(id, account, "admin.update", resource_type, success, created_at)
}

fn historical(
    id: &str,
    account: &str,
    action: &str,
    resource_type: &str,
    success: bool,
    created_at: u64,
) -> Result<AuditLog> {
    let mut log = AuditLog::new(
        id.to_owned(),
        AuditLogData {
            actor_id: format!("{account}-id"),
            actor_account: account.to_owned(),
            actor_type: AccountKind::Admin,
            action: action.to_owned(),
            resource_type: resource_type.to_owned(),
            resource_id: Some("it-audit-original-object".to_owned()),
            success,
            message: Some("历史审计记录".to_owned()),
        },
    )?;
    log.base.created_at = created_at;
    log.base.updated_at = created_at;
    Ok(log)
}

fn structured(
    action: &str,
    resource_type: &str,
    target: &str,
    number: &str,
    result: BusinessEventResult,
) -> Result<AuditLog> {
    let actor = AuditActor::new(format!("{FIXTURE_ACTOR}-id"), FIXTURE_ACTOR.to_owned(), AccountKind::Admin);
    Ok(BusinessEventContext::new(actor, registered_action(action, resource_type)?)?.log(
        BusinessEventContent {
            target_id: target.to_owned(),
            target_number: Some(number.to_owned()),
            result,
            field_changes: Vec::new(),
            facts: Vec::new(),
        },
    )?)
}

async fn trace_filter(db: &Database, executor: &mut dyn Executor) -> Result<Value> {
    use AuditEventResult::{Denied, Failed, Success};

    let trace = "it-audit-selected-trace";
    let other = "it-audit-selected-trace-other";
    let by_trace = "it-audit-match-by-trace";
    let by_request = "it-audit-match-by-request";
    let events = [
        (by_trace, Some(trace), Some(other), Success),
        (by_request, None, Some(trace), Success),
        ("it-audit-same-trace-denied", Some(trace), None, Denied),
        ("it-audit-same-request-failed", Some(other), Some(trace), Failed),
        ("it-audit-other-trace-succeeded", Some(other), None, Success),
    ];
    for (id, trace_id, request_id, result) in events {
        let event = AuditEvent::new(
            AuditEventId::new(id),
            AuditEventData {
                actor_id: format!("{FIXTURE_ACTOR}-id"),
                actor_label: "历史审计操作人".to_owned(),
                actor_role: "admin".to_owned(),
                action_type: "person_data_scope.replace".to_owned(),
                object_type: "person_data_scope".to_owned(),
                object_id: Some("it-audit-scope-target".to_owned()),
                object_label: None,
                request_id: request_id.map(str::to_owned),
                trace_id: trace_id.map(str::to_owned),
                result,
                changed_field_names: vec!["scope".to_owned()],
                safe_digest: None,
                source_ip: None,
                device_context: None,
            },
        )?;
        db.audit_events().create(&event, executor).await?;
    }
    Ok(json!({"trace_id": trace, "trace_match_id": by_trace, "request_match_id": by_request}))
}
