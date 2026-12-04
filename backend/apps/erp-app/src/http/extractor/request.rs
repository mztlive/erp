//! 请求解码统一返回业务信封，不把框架的英文正文直接交给页面。

use axum::body::Bytes;
use axum::extract::rejection::{JsonRejection, MissingJsonContentType};
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Uri, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use validator::Validate;

use crate::http::errors::Error;
use crate::http::errors::request_rejection::RequestError;

/// JSON 请求提取器，成功行为与 Axum Json 相同。
#[derive(Debug)]
pub struct Json<T>(pub T);

impl<S, T> FromRequest<S> for Json<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = RequestError;

    async fn from_request(request: Request, _: &S) -> Result<Self, Self::Rejection> {
        let bytes = json_request_body(request).await?;
        axum::Json::<T>::from_bytes(&bytes).map(|value| Self(value.0)).map_err(RequestError::json)
    }
}

// 所有 JSON DTO 共用请求体读取，统一保留 Axum 的媒体类型规则及请求体大小限制。
async fn json_request_body(request: Request) -> Result<Bytes, RequestError> {
    if !has_json_content_type(request.headers()) {
        return Err(RequestError::json(MissingJsonContentType::default().into()));
    }

    Bytes::from_request(request, &()).await.map_err(|error| RequestError::json(JsonRejection::from(error)))
}

fn has_json_content_type(headers: &HeaderMap) -> bool {
    let Some(content_type) = headers
        .get(header::CONTENT_TYPE)
        .and_then(|header| header.to_str().ok())
        .and_then(|header| header.parse::<mime::Mime>().ok())
    else {
        return false;
    };

    content_type.type_() == mime::APPLICATION
        && (content_type.subtype() == mime::JSON || content_type.suffix() == Some(mime::JSON))
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        axum::Json(self.0).into_response()
    }
}

/// 查询参数提取器，失败仍保留真实 HTTP 状态。
#[derive(Debug)]
pub struct Query<T>(pub T);

impl<S, T> FromRequestParts<S> for Query<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = RequestError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Self::try_from_uri(&parts.uri)
    }
}

impl<T: DeserializeOwned> Query<T> {
    /// 从 URI 解码查询条件。
    /// `uri` 为当前请求 URI。
    /// 强类型查询条件。
    /// 参数格式错误返回统一协议错误。
    pub fn try_from_uri(uri: &Uri) -> Result<Self, RequestError> {
        axum::extract::Query::<T>::try_from_uri(uri).map(|value| Self(value.0)).map_err(RequestError::query)
    }
}

/// 统一解码并执行 `validator::Validate` 校验的请求拒绝。
#[derive(Debug)]
pub enum ValidatedRejection {
    Request(RequestError),
    Validation(Error),
}

impl IntoResponse for ValidatedRejection {
    fn into_response(self) -> Response {
        match self {
            Self::Request(err) => err.into_response(),
            Self::Validation(err) => err.into_response(),
        }
    }
}

/// 解码后自动执行 `validator::Validate` 的 JSON 请求提取器。
#[derive(Debug)]
pub struct ValidatedJson<T>(pub T);

impl<S, T> FromRequest<S> for ValidatedJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = ValidatedRejection;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Json(value) =
            Json::<T>::from_request(request, state).await.map_err(ValidatedRejection::Request)?;
        value.validate().map_err(|errors| ValidatedRejection::Validation(Error::from(errors)))?;
        Ok(Self(value))
    }
}

/// 解码后自动执行 `validator::Validate` 校验的查询参数提取器。
#[derive(Debug)]
pub struct ValidatedQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ValidatedQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = ValidatedRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Query(value) =
            Query::<T>::from_request_parts(parts, state).await.map_err(ValidatedRejection::Request)?;
        value.validate().map_err(|errors| ValidatedRejection::Validation(Error::from(errors)))?;
        Ok(Self(value))
    }
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::extract::DefaultBodyLimit;
    use axum::http::StatusCode;
    use erp_supplier_catalog::supplier_catalog_adoption::SaveBatchRequest;
    use serde::Deserialize;
    use serde_json::json;
    use validator::Validate;

    use super::*;

    #[derive(Debug, Deserialize)]
    struct Input {
        count: u32,
    }

    #[derive(Debug, Deserialize, Validate)]
    struct ValidatedInput {
        #[validate(range(min = 1, max = 10, message = "数量必须在1-10之间"))]
        count: u32,
    }

    #[tokio::test]
    async fn json_success_and_invalid_field_keep_contract() {
        let request = |body| {
            Request::builder().header("content-type", "application/json").body(Body::from(body)).unwrap()
        };
        assert_eq!(Json::<Input>::from_request(request(r#"{"count":2}"#), &()).await.unwrap().0.count, 2);
        for body in [r#"{"count":"private-value"}"#, "{}"] {
            let response = Json::<Input>::from_request(request(body), &()).await.unwrap_err().into_response();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json["code"], "REQUEST_FIELD_INVALID");
            assert!(json["fieldErrors"]["count"].is_string());
            assert!(!String::from_utf8_lossy(&bytes).contains("private-value"));
        }
    }

    #[tokio::test]
    async fn shared_json_extractor_accepts_json_suffix_and_enforces_body_limit() {
        let request = |content_type| {
            Request::builder()
                .header(header::CONTENT_TYPE, content_type)
                .body(Body::from(r#"{"count":2}"#))
                .unwrap()
        };

        let vendor_json = "application/vnd.erp+json; charset=utf-8";
        assert_eq!(Json::<Input>::from_request(request(vendor_json), &()).await.unwrap().0.count, 2);

        let mut limited = request(vendor_json);
        DefaultBodyLimit::max(4).apply(&mut limited);
        assert_eq!(
            Json::<Input>::from_request(limited, &()).await.unwrap_err().status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );

        assert_eq!(
            Json::<Input>::from_request(request("text/plain"), &()).await.unwrap_err().status(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        );
    }

    #[tokio::test]
    async fn batch_pricing_accepts_incomplete_inactive_input_but_rejects_invalid_active_prices() {
        let mut payload = json!({
            "expected_version":1,
            "rules":{"mode":"SAME","rule":{"method":"FIXED","value":"200"},"minimum_quantity":"100"},
            "inactive_pricing":{
                "mode":"SEPARATE",
                "dropship":{"method":"FIXED","value":"200"},
                "bulk":{"method":"PERCENTAGE","value":""},
                "minimum_quantity":""
            },
            "step":"DETAILS"
        });
        let request = |body: String| {
            Request::builder().header("content-type", "application/json").body(Body::from(body)).unwrap()
        };
        let decoded =
            Json::<SaveBatchRequest>::from_request(request(payload.to_string()), &()).await.unwrap().0;
        assert_eq!(decoded.step.as_deref(), Some("DETAILS"));
        assert!(decoded.inactive_pricing.is_some());

        for invalid in [json!(""), json!("200.001"), json!(200)] {
            payload["rules"]["rule"]["value"] = invalid;
            let response = Json::<SaveBatchRequest>::from_request(request(payload.to_string()), &())
                .await
                .unwrap_err()
                .into_response();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["code"], "REQUEST_FIELD_INVALID");
            assert!(body["fieldErrors"]["rules"].is_string());
        }
    }

    #[test]
    fn invalid_query_is_not_an_unstructured_response() {
        let response =
            Query::<Input>::try_from_uri(&"/?count=bad".parse().unwrap()).unwrap_err().into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response.headers()["content-type"], "application/json");
    }

    #[tokio::test]
    async fn validated_json_and_query_preserve_request_and_validation_contracts() {
        let json_req = |body: &str| {
            Request::builder()
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap()
        };
        assert_eq!(
            ValidatedJson::<ValidatedInput>::from_request(json_req(r#"{"count":3}"#), &())
                .await
                .unwrap()
                .0
                .count,
            3
        );
        let decode_err = ValidatedJson::<ValidatedInput>::from_request(json_req("{}"), &())
            .await
            .unwrap_err()
            .into_response();
        assert_eq!(decode_err.status(), StatusCode::UNPROCESSABLE_ENTITY);

        let validate_err = ValidatedJson::<ValidatedInput>::from_request(json_req(r#"{"count":0}"#), &())
            .await
            .unwrap_err()
            .into_response();
        assert_eq!(validate_err.status(), StatusCode::BAD_REQUEST);
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(validate_err.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(body["code"], "INVALID_REQUEST");
        assert_eq!(body["errorMessage"], "请修改标记的字段后重新提交");
        assert_eq!(body["fieldErrors"]["count"], "数量必须在1-10之间");

        let (mut parts, _) = Request::builder().uri("/?count=0").body(Body::empty()).unwrap().into_parts();
        let query_err = ValidatedQuery::<ValidatedInput>::from_request_parts(&mut parts, &())
            .await
            .unwrap_err()
            .into_response();
        assert_eq!(query_err.status(), StatusCode::BAD_REQUEST);
        let qbody: serde_json::Value =
            serde_json::from_slice(&to_bytes(query_err.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(qbody["code"], "INVALID_REQUEST");
        assert_eq!(qbody["fieldErrors"]["count"], "数量必须在1-10之间");
    }
}
