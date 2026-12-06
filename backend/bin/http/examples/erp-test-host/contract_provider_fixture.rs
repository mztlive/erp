//! Local responses for the real contract OCR and field extraction clients.

use axum::body::Bytes;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};

const CONTRACT_NO: &str = "IT-RECOGNITION-2026-001";
const SIGNED_AT: &str = "2026-01-01";
const PAYMENT_QUOTE: &str = "Payment terms: Net 30 days after delivery";
const PAYMENT_TERM: &str = "货到 30 天";
const OCR_QUERY: &str = "NeedRotate=true&NeedSortPage=true&NoStamp=false&OutputCharInfo=false&OutputTable=true&Page=false&Paragraph=true&Row=true&UseNewStyleOutput=false";

pub(super) fn router() -> Router {
    Router::new()
        .route("/", post(recognize_page))
        .route("/v1/responses", post(extract_terms))
        .layer(DefaultBodyLimit::max(10 * 1024 * 1024))
}

fn page_text() -> String {
    format!("Contract {CONTRACT_NO} Original\nSigned by both parties on {SIGNED_AT}\n{PAYMENT_QUOTE}")
}

async fn recognize_page(
    uri: Uri,
    headers: HeaderMap,
    image: Bytes,
) -> Result<Json<Value>, (StatusCode, &'static str)> {
    let signature = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok());
    let digest = headers.get("x-acs-content-sha256").and_then(|value| value.to_str().ok());
    if uri.query() != Some(OCR_QUERY)
        || headers.get(header::CONTENT_TYPE).is_none_or(|header| header != "application/octet-stream")
        || headers.get("x-acs-action").is_none_or(|header| header != "RecognizeDocumentStructure")
        || headers.get("x-acs-version").is_none_or(|header| header != "2021-07-07")
        || !signature.is_some_and(|value| value.starts_with("ACS3-HMAC-SHA256 Credential=erpitocrid,"))
        || !digest
            .is_some_and(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        || image.len() <= 8
        || !image.starts_with(b"\x89PNG\r\n\x1a\n")
    {
        return Err((StatusCode::BAD_REQUEST, "expected a signed document OCR request with one PNG"));
    }
    Ok(Json(json!({
        "Code": "200",
        "Data": json!({"content": page_text(), "algo_version": "fixture", "prism_version": "1"}).to_string()
    })))
}

async fn extract_terms(
    headers: HeaderMap,
    Json(request): Json<Value>,
) -> Result<Json<Value>, (StatusCode, &'static str)> {
    let pages: Value = request["input"][0]["content"][0]["text"]
        .as_str()
        .and_then(|text| serde_json::from_str(text).ok())
        .ok_or((StatusCode::BAD_REQUEST, "expected serialized OCR pages"))?;
    if headers.get(header::AUTHORIZATION).is_none_or(|header| header != "Bearer erp-it-contract-key")
        || request["model"] != "erp-it-contract-model"
        || request["tools"][0]["name"] != "submit"
        || request["tool_choice"] != "required"
        || pages.as_array().is_none_or(|values| values.len() != 1)
        || pages[0]["number"] != 1
        || pages[0]["text"] != page_text()
        || pages[0]["blank"] != false
        || pages[0]["readable"] != true
    {
        return Err((StatusCode::BAD_REQUEST, "expected extraction of the recognized contract page"));
    }
    Ok(Json(json!({
        "id": "it-contract-response", "object": "response", "created_at": 1,
        "model": "erp-it-contract-model", "status": "completed", "error": null, "incomplete_details": null,
        "output": [{
            "type": "function_call", "call_id": "it-contract-call", "name": "submit", "status":"completed",
            "arguments": json!({
                "fields": [
                    {"field": "contract_no", "value": CONTRACT_NO, "page": 1, "quote": CONTRACT_NO},
                    {"field": "signed_at", "value": SIGNED_AT, "page": 1, "quote": SIGNED_AT},
                    {"field": "payment_terms", "value": PAYMENT_TERM, "page": 1, "quote": PAYMENT_QUOTE}
                ],
                "conflicts": []
            }).to_string()
        }]
    })))
}
