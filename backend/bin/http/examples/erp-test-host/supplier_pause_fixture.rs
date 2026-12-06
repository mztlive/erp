//! Restore a historical supplier-stop review task from an actual stopped offering in this lease.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use erp_core::ids::{SupplierOfferingId, WorkItemId};
use erp_supply::entity::supplier_offering::{AvailabilityStatus, OfferingSourceType};
use erp_supply::repository::{SupplierOfferingAvailabilityRepositoryExt, SupplierOfferingExt};
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::{
    AssignmentSource, WorkItem, WorkItemData, WorkItemPriority, WorkItemType,
};
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SeedRequest {
    offering_id: String,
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
        .with_transaction(move |executor| Box::pin(async move { apply(&db, request, executor).await }))
        .await;
    match result {
        Ok(data) => json_response(StatusCode::OK, json!({"ok": true, "data": data})),
        Err(error) => json_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({
                "ok": false, "error": error.to_string()
            }),
        ),
    }
}

async fn apply(db: &Database, request: SeedRequest, executor: &mut dyn Executor) -> Result<Value> {
    let id = SupplierOfferingId::new(&request.offering_id);
    let offering = db
        .supplier_offerings()
        .find_by_id(&id, executor)
        .await?
        .filter(|row| {
            row.source_type == OfferingSourceType::Manual && row.supplier_sku_code == "IT-OFFERING-EXCEPTION"
        })
        .ok_or("fixture requires its existing manual supplier offering in this lease")?;
    let available = db.supplier_offering_availabilities().find_by_offering_ids(&[id], executor).await?;
    let [availability] = available.as_slice() else {
        return Err("fixture requires the offering's one real availability projection".into());
    };
    if availability.availability_status != AvailabilityStatus::Stopped {
        return Err("supplier offering availability must be stopped through the production path".into());
    }
    let frozen = offering.stopped_versions(Some(availability));
    let [subject_version] = frozen.as_slice() else {
        return Err("expected only the real availability stop revision".into());
    };
    let control_id = format!("it-supplier-stop-{}", &request.offering_id);
    let work_item = WorkItem::new(
        WorkItemId::new(control_id),
        WorkItemData {
            work_item_type: WorkItemType::BusinessException,
            business_object_type: "SUPPLIER_OFFERING".to_owned(),
            business_object_id: request.offering_id,
            subject_version: subject_version.clone(),
            owner_role: "role-root".to_owned(),
            owner_organization_id: offering.business_org_unit_id,
            owner_user_id: offering.maintainer_user_id,
            assignment_source: AssignmentSource::SystemRule,
            priority: WorkItemPriority::High,
            due_at: None,
            reason_code: Some("SUPPLIER_STOPPED".to_owned()),
            impact_summary: Some("供应停止待核对".to_owned()),
        },
    )?;
    db.work_items().create(&work_item, executor).await?;
    Ok(json!({
        "work_item_id": work_item.base.id, "task_version": work_item.base.version.to_string(),
        "subject_version": work_item.subject_version,
    }))
}
