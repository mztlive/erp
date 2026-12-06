//! Restore immutable reconciliation records from before formal work items were required.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use erp_core::common::time::Instant;
use erp_core::ids::{DeliveryId, WorkItemId};
use erp_fulfillment::entity::fulfillment::{Delivery, DeliveryData, DeliveryType};
use erp_fulfillment::repository::FulfillmentExt;
use erp_integration::entity::integration_ops::{
    ReconciliationDifference, ReconciliationDifferenceData, ReconciliationDifferenceId,
    ReconciliationDifferenceResolution, ReconciliationDifferenceResolutionId, ResolutionAction,
};
use erp_integration::repository::IntegrationOpsExt;
use erp_integration::service::reconciliation_difference::persist_difference;
use erp_workflow::entity::work_item::{AssignmentSource, WorkItem, WorkItemCloseData, WorkItemData};
use erp_workflow::{WorkItemExt, WorkItemStatus, WorkItemType};
use mongodb::{Database, bson::doc};
use persistence_core::{Executor, Transactional};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Scenario {
    Open,
    Evidence,
    Terminal,
    Duplicate,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SeedRequest {
    scenario: Scenario,
    business_object_id: String,
    owner_user_id: String,
    owner_org_unit_id: String,
    left_fact_reference: String,
    right_fact_reference: Option<String>,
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
        .with_transaction(move |executor| Box::pin(async move { restore(&db, request, executor).await }))
        .await;
    match result {
        Ok(data) => json_response(StatusCode::OK, json!({"ok":true,"data":data})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok":false,"error":error.to_string()}))
        },
    }
}

async fn restore(db: &Database, request: SeedRequest, executor: &mut dyn Executor) -> Result<Value> {
    let duplicate = matches!(request.scenario, Scenario::Duplicate);
    let (object_type, collection, kind) = if duplicate {
        ("sales_order", "sales_orders", "amount")
    } else {
        ("supplier_api_connection", "supplier_api_connections", "status_mismatch")
    };
    let object = db
        .collection::<mongodb::bson::Document>(collection)
        .find_one(doc! {"id": &request.business_object_id})
        .await?;
    if object.is_none() {
        return Err("reconciliation history requires a real business object in the current lease".into());
    }
    let id = ReconciliationDifferenceId::new("it-w29-reconciliation-history");
    let difference = ReconciliationDifference::new(
        id.clone(),
        ReconciliationDifferenceData {
            business_object_type: object_type.into(),
            business_object_id: request.business_object_id,
            difference_type: kind.into(),
            left_fact_reference: Some(request.left_fact_reference.clone()),
            right_fact_reference: request.right_fact_reference,
            owner_user_id: request.owner_user_id.clone(),
            owner_org_unit_id: request.owner_org_unit_id,
        },
    )?;
    persist_difference(db, &difference, executor).await?;
    let action = match request.scenario {
        Scenario::Open | Scenario::Duplicate => None,
        Scenario::Evidence => Some(ResolutionAction::AddEvidence),
        Scenario::Terminal => Some(ResolutionAction::ConfirmNoError),
    };
    if let Some(action) = action {
        let previous = ReconciliationDifferenceResolution::append(
            ReconciliationDifferenceResolutionId::new("it-w29-reconciliation-prior-decision"),
            id,
            None,
            action,
            Some(request.left_fact_reference),
            request.owner_user_id,
            Instant::now(),
        )?;
        db.reconciliation_difference_resolutions().create(&previous, executor).await?;
    }
    Ok(json!({"id":difference.base.id}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PurchaseFulfillmentRequest {
    delivery_id: String,
    work_item_id: String,
}

pub(super) async fn seed_purchase_fulfillment(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
    Json(request): Json<PurchaseFulfillmentRequest>,
) -> Response {
    let db = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => state.client.database(&database),
        Err(response) => return response,
    };
    let result = db
        .client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move { purchase_fulfillment_history(&db, request, executor).await })
        })
        .await;
    match result {
        Ok(data) => json_response(StatusCode::OK, json!({"ok":true,"data":data})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok":false,"error":error.to_string()}))
        },
    }
}

async fn purchase_fulfillment_history(
    db: &Database,
    request: PurchaseFulfillmentRequest,
    executor: &mut dyn Executor,
) -> Result<Value> {
    let original = db
        .deliveries()
        .find_by_id(&DeliveryId::new(&request.delivery_id), executor)
        .await?
        .ok_or("expected a real supplier-direct delivery")?;
    let purchase = original.purchase_order_id.as_ref().ok_or("delivery has no purchase source")?;
    let scope = format!("purchase_order:{purchase}");
    let task = db
        .work_items()
        .find_by_id(&WorkItemId::new(&request.work_item_id), executor)
        .await?
        .ok_or("expected the original delivery work item")?;
    if original.delivery_type != DeliveryType::SupplierDirect
        || task.status != WorkItemStatus::Open
        || task.work_item_type != WorkItemType::FulfillmentOperation
        || task.business_object_id != original.base.id
        || task.responsibility_key() != Some(&scope)
    {
        return Err("the original task is not an open purchase-order delivery task".into());
    }
    let owner = task.owner_user_id.clone().ok_or("delivery task has no original owner")?;
    let second = Delivery::new(
        DeliveryId::new("it-purchase-fulfillment-second-draft"),
        DeliveryData {
            delivery_no: "IT-PURCHASE-FULFILLMENT-SECOND".into(),
            delivery_type: DeliveryType::SupplierDirect,
            sales_order_id: original.sales_order_id,
            purchase_order_id: Some(purchase.clone()),
            warehouse_id: None,
            tracking_entries: Vec::new(),
            address_snapshot_encrypted: None,
            address_snapshot_fingerprint: None,
        },
    )?;
    db.deliveries().create(&second, executor).await?;
    let make_task = |id: &str, delivery: &str, version: String| {
        WorkItem::new_with_responsibility_key(
            WorkItemId::new(id),
            WorkItemData {
                work_item_type: task.work_item_type,
                business_object_type: task.business_object_type.clone(),
                business_object_id: delivery.into(),
                subject_version: version,
                owner_role: task.owner_role.clone(),
                owner_organization_id: task.owner_organization_id.clone(),
                owner_user_id: owner.clone(),
                assignment_source: AssignmentSource::SystemRule,
                priority: task.priority,
                due_at: None,
                reason_code: task.reason_code.clone(),
                impact_summary: task.impact_summary.clone(),
            },
            &scope,
        )
    };
    let open = make_task("it-purchase-fulfillment-open", &second.base.id, second.base.version.to_string())?;
    let mut closed = make_task("it-purchase-fulfillment-closed", &original.base.id, task.subject_version)?;
    closed.close(&owner, WorkItemCloseData { close_reason: "历史发货计划已取消".into() }, Instant::now())?;
    db.work_items().create(&open, executor).await?;
    db.work_items().create(&closed, executor).await?;
    Ok(json!({"open_id":open.base.id,"closed_id":closed.base.id}))
}
