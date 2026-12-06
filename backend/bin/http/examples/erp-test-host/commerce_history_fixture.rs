//! Stage narrowly scoped historical states that cannot be produced on demand by normal HTTP calls.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};
use serde::Deserialize;
use serde_json::json;

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum FixtureKind {
    SelectionExpired,
    SelectionLinkExpiry,
    SelectionLegacy,
    ContractProcessing,
    SaleEffectiveDate,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HistoryInput {
    kind: FixtureKind,
    id: String,
    unix_seconds: Option<u64>,
}

pub(super) async fn seed(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(input): Json<HistoryInput>,
) -> Response {
    let database = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => database,
        Err(response) => return response,
    };
    match apply(state.client.database(&database), input).await {
        Ok(()) => json_response(StatusCode::OK, json!({"ok": true, "data": null})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn apply(db: Database, input: HistoryInput) -> Result<()> {
    let id = &input.id;
    if id.is_empty() || id.len() > 128 || id.chars().any(|ch| !ch.is_ascii_alphanumeric() && ch != '-') {
        return Err("invalid commerce test fixture identity".into());
    }
    let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?;
    match (input.kind, input.unix_seconds) {
        (FixtureKind::SelectionExpired, None) => mutate(
            &db, "sales_selection_booklets",
            doc! {"id":id, "status":"PUBLISHED", "link_revoked":false, "link_expires_at":{"$gt":now}},
            doc! {"$set":{"link_expires_at":now - 60}, "$inc":{"version":1_i64}},
        ).await,
        (FixtureKind::SelectionLinkExpiry, Some(expiry)) => {
            let expiry = i64::try_from(expiry)?;
            if !(now + 1..=now + 120 * 86_400).contains(&expiry) {
                return Err("fixture link expiry must be in the next 120 days".into());
            }
            mutate(
                &db, "sales_selection_booklets",
                doc! {"id":id, "status":"PUBLISHED", "link_revoked":false, "link_expires_at":{"$type":["int","long"]}},
                doc! {"$set":{"link_expires_at":expiry}, "$inc":{"version":1_i64}},
            ).await
        },
        (FixtureKind::SelectionLegacy, None) => mutate(
            &db, "sales_selection_booklets",
            doc! {"id":id, "status":"PUBLISHED", "link_revoked":false, "access_password_hash":{"$type":"string"}},
            doc! {"$unset":{"access_password_hash":""}, "$inc":{"version":1_i64}},
        ).await,
        (FixtureKind::ContractProcessing, None) => mutate(
            &db, "contract_imports", doc! {"id":id, "status":"ready", "result":Bson::Null},
            doc! {"$set":{"status":"processing", "stage":"reading_file", "started_at":now}, "$inc":{"version":1_i64}},
        ).await,
        (FixtureKind::SaleEffectiveDate, Some(date)) => backdate_sale(&db, id, i64::try_from(date)?, now).await,
        _ => Err("unexpected timestamp for commerce history fixture".into()),
    }
}

async fn mutate(db: &Database, collection: &str, filter: Document, update: Document) -> Result<()> {
    let result = db.collection::<Document>(collection).update_one(filter, update).await?;
    if result.modified_count != 1 {
        return Err(format!("expected one existing {collection} fixture in its required state").into());
    }
    Ok(())
}

async fn backdate_sale(db: &Database, id: &str, date: i64, now: i64) -> Result<()> {
    if !(1_577_836_800..=now).contains(&date) {
        return Err("effective date must be between 2020-01-01 and current UTC time".into());
    }
    let orders = db.collection::<Document>("sales_orders");
    let revisions = db.collection::<Document>("sales_order_revisions");
    let selection = doc! {"id":id, "commercial_status":"EFFECTIVE", "effective_at":{"$gte":date}};
    let mut session = db.client().start_session().await?;
    session.start_transaction().await?;
    let sale = orders
        .find_one(selection.clone())
        .session(&mut session)
        .await?
        .ok_or("expected an existing effective order in this lease")?;
    let revision = sale.get_str("current_revision_id")?;
    let revision_result = revisions
        .update_one(doc! {"id":revision,"sales_order_id":id}, doc! {"$set":{"effective_at":date}})
        .session(&mut session)
        .await?;
    if revision_result.matched_count != 1 {
        return Err("effective order revision is absent from this lease".into());
    }
    let order_result = orders
        .update_one(selection, doc! {"$set":{"effective_at":date}, "$inc":{"version":1_i64}})
        .session(&mut session)
        .await?;
    if order_result.modified_count != 1 {
        return Err("effective order changed during test date staging".into());
    }
    session.commit_transaction().await?;
    Ok(())
}
