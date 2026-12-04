//! 京东授权与令牌提交的脱敏 HTTP 错误。

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use erp_http_core::http::response::ApiResponse;
use erp_supplier_orders::supplier_credentials::authorization::AuthorizationError;

pub(super) fn invalid_body(status: StatusCode) -> Response {
    let (status, code, message) = match status {
        StatusCode::PAYLOAD_TOO_LARGE => (
            StatusCode::PAYLOAD_TOO_LARGE,
            "REQUEST_BODY_TOO_LARGE",
            "授权资料超过48 KiB，请核对私钥文件大小",
        ),
        StatusCode::UNSUPPORTED_MEDIA_TYPE => (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "REQUEST_CONTENT_TYPE_INVALID",
            "授权资料格式不正确，请重新提交",
        ),
        _ => (
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "授权资料格式不正确，请核对账号、密码、回调地址和私钥文件",
        ),
    };
    rejection(status, code, message)
}

/// 页面授权专用静态错误，不承载账号、密码、私钥或供应商正文。
#[derive(Debug)]
pub struct AuthorizationHttpError(AuthorizationError);

impl From<AuthorizationError> for AuthorizationHttpError {
    // 保留授权分类，不复制任何底层错误正文。
    // `error` 为只有固定分类的授权用例错误。
    // 可转换为固定HTTP状态及错误码的错误。
    fn from(error: AuthorizationError) -> Self {
        Self(error)
    }
}

impl IntoResponse for AuthorizationHttpError {
    // 将授权错误转换为脱敏业务信封。
    // 固定HTTP状态、错误码及静态提示。
    fn into_response(self) -> Response {
        let (status, code) = match self.0 {
            AuthorizationError::InvalidInput => (StatusCode::BAD_REQUEST, "JD_VOP_AUTH_INPUT_INVALID"),
            AuthorizationError::InvalidTokens => (StatusCode::BAD_REQUEST, "JD_VOP_TOKEN_INPUT_INVALID"),
            AuthorizationError::Forbidden => (StatusCode::FORBIDDEN, "JD_VOP_AUTH_FORBIDDEN"),
            AuthorizationError::Conflict => (StatusCode::CONFLICT, "JD_VOP_AUTH_CONFLICT"),
            AuthorizationError::Busy => (StatusCode::CONFLICT, "JD_VOP_AUTH_BUSY"),
            AuthorizationError::IdentityMismatch => {
                (StatusCode::UNPROCESSABLE_ENTITY, "JD_VOP_AUTH_IDENTITY_MISMATCH")
            },
            AuthorizationError::BindingMismatch => {
                (StatusCode::UNPROCESSABLE_ENTITY, "JD_VOP_AUTH_BINDING_MISMATCH")
            },
            AuthorizationError::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "JD_VOP_AUTH_UNAVAILABLE"),
            AuthorizationError::Unknown => (StatusCode::UNPROCESSABLE_ENTITY, "JD_VOP_AUTH_RESULT_UNKNOWN"),
            AuthorizationError::Rejected => (StatusCode::UNPROCESSABLE_ENTITY, "JD_VOP_AUTH_REJECTED"),
        };
        rejection(status, code, &self.0.to_string())
    }
}

pub(super) fn token_body_too_large() -> Response {
    rejection(StatusCode::PAYLOAD_TOO_LARGE, "REQUEST_BODY_TOO_LARGE", "令牌资料超过48 KiB，请核对输入")
}

fn rejection(status: StatusCode, code: &str, message: &str) -> Response {
    ApiResponse::<()> {
        status: status.as_u16(),
        message: message.into(),
        code: Some(code.into()),
        required_permission: None,
        field_errors: None,
        retryable: Some(false),
        data: None,
        success: false,
    }
    .into_response()
}
