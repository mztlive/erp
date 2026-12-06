//! Construct an opening balance and matching stock movement for a single integration lease.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use erp_catalog::CatalogExt;
use erp_core::common::{source::SourceType, time::Instant};
use erp_core::ids::{SkuId, StockBalanceId, StockMovementId, WarehouseId};
use erp_core::money::Quantity;
use erp_inventory::{
    InventoryExt, MovementDirection, MovementType, StockBalance, StockBalanceData, StockBalanceRepositoryExt,
    StockMovement, StockMovementData,
};
use erp_warehouse::WarehouseExt;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Transactional;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{HostState, Result, json_response};

const OPENING_MOVEMENT_TIMESTAMP: i64 = 1_796_000_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StockSeedRequest {
    warehouse_id: WarehouseId,
    sku_id: SkuId,
    quantity: Quantity,
}

#[derive(Serialize)]
struct StockSeed {
    balance_id: String,
    movement_id: Option<String>,
    version: String,
}

pub(super) async fn seed(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(seed): Json<StockSeedRequest>,
) -> Response {
    let db_name = match state.fixture_db_name(&headers, &lease_id) {
        Ok(db_name) => db_name,
        Err(response) => return response,
    };
    let db = state.client.database(&db_name);
    match seed_stock(db, seed).await {
        Ok(fact) => json_response(StatusCode::OK, json!({"ok": true, "data": fact})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn seed_stock(db: Database, seed: StockSeedRequest) -> Result<StockSeed> {
    let zero: Quantity = "0".parse()?;
    let movement = if seed.quantity == zero {
        None
    } else {
        let opening_time = Instant::from_unix_secs(OPENING_MOVEMENT_TIMESTAMP);
        Some(StockMovement::new(
            StockMovementId::new(next_id()),
            StockMovementData {
                warehouse_id: seed.warehouse_id.clone(),
                sku_id: seed.sku_id.clone(),
                movement_type: MovementType::Initial,
                direction: MovementDirection::Increase,
                quantity: seed.quantity,
                source_document_id: next_id(),
                source_line_id: None,
                reversal_of_movement_id: None,
                fact_no: next_id(),
                occurred_at: opening_time,
                recorded_at: opening_time,
                recorded_by: "erp-it-stock-fixture".to_owned(),
                source_type: SourceType::ManualImport,
                source_reference: None,
                reason_code: None,
                reason_text: None,
            },
        )?)
    };
    let balance = StockBalance::new(
        StockBalanceId::new(next_id()),
        StockBalanceData {
            warehouse_id: seed.warehouse_id,
            sku_id: seed.sku_id,
            on_hand_quantity: zero,
            reserved_quantity: zero,
            available_quantity: zero,
            last_movement_id: None,
        },
    )?;

    db.client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move {
                if db.warehouses().find_by_id(balance.warehouse_id.as_ref(), executor).await?.is_none() {
                    return Err("stock fixture warehouse does not exist in this lease".into());
                }
                if db.skus().find_by_id(balance.sku_id.as_ref(), executor).await?.is_none() {
                    return Err("stock fixture SKU does not exist in this lease".into());
                }
                let balances = db.stock_balances();
                balances.create(&balance, executor).await?;
                let balance_id = balance.base.id;
                if let Some(movement) = movement {
                    db.stock_movements().create(&movement, executor).await?;
                    if !balances.increase_on_hand(&balance_id, movement.quantity, executor).await?
                        || !balances.apply_last_movement(&balance_id, &movement.base.id, executor).await?
                    {
                        return Err("failed to apply fixture movement to opening balance".into());
                    }
                }
                let current = balances
                    .find_by_id(&balance_id, executor)
                    .await?
                    .ok_or("opening balance missing after fixture write")?;
                Ok(StockSeed {
                    balance_id,
                    movement_id: current.last_movement_id.map(|id| id.to_string()),
                    version: current.base.version.to_string(),
                })
            })
        })
        .await
}
