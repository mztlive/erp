//! 逆向编排错误的 HTTP 投影。
//!
//! 映射与原先 `erp-app` 中的 `From<erp_reverse_flow::Error>` 相同，但实现留在贸易 HTTP crate，
//! 这样应用内核不必依赖逆向编排。

use axum::response::{IntoResponse, Response};
use erp_http_core::http::errors::Error as HttpError;
use erp_http_core::http::response::ApiResponse;

const CONCURRENT_OPERATION_MESSAGE: &str = "相关资料正在被其他操作更新，请刷新并核对后再试";

pub type Result<T> = std::result::Result<ApiResponse<T>, Error>;

#[derive(Debug)]
pub struct Error(pub HttpError);

impl From<erp_reverse_flow::Error> for Error {
    fn from(err: erp_reverse_flow::Error) -> Self {
        Self(match err {
            erp_reverse_flow::Error::ValidationError(msg) => HttpError::BadRequest(msg),
            erp_reverse_flow::Error::InvalidInput(issues) => HttpError::InvalidInput(issues),
            erp_reverse_flow::Error::NotFound(msg) => HttpError::NotFound(msg),
            erp_reverse_flow::Error::ConflictError(msg) => HttpError::Conflict(msg),
            erp_reverse_flow::Error::ReceiptDuplicate(_) => {
                HttpError::Conflict("数据已存在，请勿重复提交".to_string())
            },
            erp_reverse_flow::Error::TransientTransaction(_) => {
                HttpError::Conflict(CONCURRENT_OPERATION_MESSAGE.to_string())
            },
            erp_reverse_flow::Error::BusinessLogicError(msg) => HttpError::Unprocessable(msg),
            erp_reverse_flow::Error::Forbidden(msg) => HttpError::Forbidden(msg),
            erp_reverse_flow::Error::Unauthenticated(msg) => HttpError::Unauthorized(msg),
            erp_reverse_flow::Error::Logic(err) => HttpError::Logic(err),
            erp_reverse_flow::Error::Internal(msg) => HttpError::Internal(msg),
            erp_reverse_flow::Error::OutcomeUnknown(error) => HttpError::OutcomeUnknown(error),
            error @ erp_reverse_flow::Error::Rbac(_) => HttpError::Internal(error.to_string()),
            erp_reverse_flow::Error::Coded(code) => HttpError::Coded(code),
            error @ erp_reverse_flow::Error::RepositoryError(_) => HttpError::Internal(error.to_string()),
        })
    }
}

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
