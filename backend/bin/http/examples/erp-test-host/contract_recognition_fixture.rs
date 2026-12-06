//! Replace only the external OCR/extraction result for an already uploaded test contract.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use serde::Deserialize;
use serde_json::json;

use super::{HostState, Result, json_response};

const PROVIDER: &str = "erp-it-recognition-fixture";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RecognitionInput {
    id: String,
    fields: BTreeMap<String, String>,
}

pub(super) async fn seed(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(input): Json<RecognitionInput>,
) -> Response {
    let db_name = match state.fixture_db_name(&headers, &lease_id) {
        Ok(db_name) => db_name,
        Err(response) => return response,
    };
    match seed_recognition(state.client.database(&db_name), input).await {
        Ok(()) => json_response(StatusCode::OK, json!({"ok": true, "data": null})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn seed_recognition(db: Database, input: RecognitionInput) -> Result<()> {
    const CONTRACT_FIELDS: &[&str] = &[
        "contract_no",
        "customer_name",
        "customer_credit_code",
        "company_name",
        "company_credit_code",
        "settlement_name",
        "settlement_credit_code",
        "payment_terms",
        "invoice_type",
        "tax_point",
        "signed_at",
        "valid_from",
        "valid_to",
        "business_scope",
    ];
    if input.fields.is_empty()
        || input.fields.iter().any(|(field, value)| {
            !CONTRACT_FIELDS.contains(&field.as_str()) || value.is_empty() || value.len() > 1024
        })
    {
        return Err("invalid contract recognition fixture fields".into());
    }
    let imports = db.collection::<Document>("contract_imports");
    let ready_filter = doc! {"id": &input.id, "status": "ready"};
    let ready = imports
        .find_one(ready_filter.clone())
        .await?
        .ok_or("expected an uploaded ready contract in this lease")?;
    let source = ready.get_document("source")?;
    let page_count = source.get_i64("page_count").or_else(|_| source.get_i32("page_count").map(i64::from))?;
    if !(1..=100).contains(&page_count) {
        return Err("contract recognition fixture PDF has an invalid page count".into());
    }
    let text = input.fields.values().map(String::as_str).collect::<Vec<_>>().join("\n");
    let pages = (1..=page_count)
        .map(|number| {
            doc! {
                "number": number, "text": if number == 1 { text.as_str() } else { "" },
                "blank": number > 1, "readable": true,
            }
        })
        .collect::<Vec<_>>();
    let fields = input
        .fields
        .iter()
        .map(|(key, value)| {
            (key.clone(), mongodb::bson::Bson::Document(doc! {"value": value, "page": 1, "quote": value}))
        })
        .collect::<Document>();
    let mut condition = ready_filter;
    condition.insert("version", ready.get("version").ok_or("recognition version is absent")?.clone());
    let result = imports
        .update_one(
            condition,
            doc! {
                "$set": {
                    "status": "review", "stage": "preparing_review", "failure": mongodb::bson::Bson::Null,
                    "ocr": {"provider": PROVIDER, "version": "1", "pages": pages},
                    "extraction": {"provider": PROVIDER, "version": "1", "fields": fields, "conflicts": []},
                },
                "$inc": {"version": 1_i64},
            },
        )
        .await?;
    if result.modified_count != 1 {
        return Err("ready contract changed before OCR fixture update".into());
    }
    Ok(())
}
