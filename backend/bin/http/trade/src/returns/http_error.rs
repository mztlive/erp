//! 退货接口使用共享的 HTTP 错误合同。

use axum::response::{IntoResponse, Response};
use erp_http_core::http::errors::Error as HttpError;
use erp_http_core::http::response::ApiResponse;

pub type Result<T> = std::result::Result<ApiResponse<T>, Error>;

#[derive(Debug)]
pub struct Error(pub HttpError);

impl From<erp_query_error::Error> for Error {
    fn from(err: erp_query_error::Error) -> Self {
        Self(HttpError::from(err))
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        self.0.into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use axum::response::IntoResponse;
    use erp_workflow::ErrorCode;

    use super::*;

    async fn body(error: erp_reverse_flow::Error) -> (u16, String) {
        let response = Error::from(error).into_response();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn reverse_flow_http_mapping_keeps_the_previous_contract() {
        let (status, json) = body(erp_reverse_flow::Error::Rbac("secret policy details".into())).await;
        assert_eq!(status, 500);
        assert!(!json.contains("secret policy details"));
        let (status, json) =
            body(erp_reverse_flow::Error::NotFound("该订单不存在，请刷新后重试".into())).await;
        assert_eq!(status, 404);
        assert!(json.contains("该订单不存在，请刷新后重试"));
        let (status, json) =
            body(erp_reverse_flow::Error::Coded(ErrorCode::ApprovalTaskVersionConflict)).await;
        assert_eq!(status, 409);
        assert!(json.contains("APPROVAL_TASK_VERSION_CONFLICT"));
        let (status, json) =
            body(erp_reverse_flow::Error::BusinessLogicError("金额超过可用余额，请核对后重试".into())).await;
        assert_eq!(status, 422);
        assert!(json.contains("金额超过可用余额，请核对后重试"));
    }
}
