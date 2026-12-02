//! 请求解析失败的公开状态、错误码与安全字段提示。

use std::collections::BTreeMap;
use std::error::Error as StdError;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::Error as JsonError;
use serde_path_to_error::Error as JsonPathError;

use crate::http::response::ApiResponse;

/// 仅持有公开的协议错误说明，不保留可能含敏感输入的反序列化消息。
#[derive(Debug)]
pub struct RequestError {
    status: StatusCode,
    code: &'static str,
    message: &'static str,
    fields: Option<BTreeMap<String, String>>,
}

impl RequestError {
    /// 获取请求拒绝的 HTTP 状态。
    /// 与响应信封一致的状态码。
    pub fn status(&self) -> StatusCode {
        self.status
    }

    pub(in crate::http) fn json(error: JsonRejection) -> Self {
        let status = error.status();
        let (code, message) = match &error {
            JsonRejection::JsonDataError(_) => (
                "REQUEST_FIELD_INVALID",
                "提交资料的字段缺失或格式不正确，请核对字段提示；如未修改仍失败，请刷新页面后重试",
            ),
            JsonRejection::JsonSyntaxError(_) => {
                ("REQUEST_BODY_INVALID", "提交资料无法读取，请刷新页面后重试；如仍失败，请联系支持人员")
            },
            JsonRejection::MissingJsonContentType(_) => (
                "REQUEST_CONTENT_TYPE_INVALID",
                "提交格式不受支持，请刷新页面后重试；如仍失败，请联系支持人员",
            ),
            _ => ("REQUEST_BODY_UNAVAILABLE", "提交资料无法接收，请检查文件大小后重试"),
        };
        let fields =
            json_path(&error).map(|path| BTreeMap::from([(path, "必填资料缺失或格式不正确".into())]));
        Self { status, code, message, fields }
    }

    pub(in crate::http) fn query(error: QueryRejection) -> Self {
        Self {
            status: error.status(),
            code: "QUERY_INVALID",
            message: "查询条件格式不正确，请重置筛选后重新查询；如仍失败，请联系支持人员",
            fields: None,
        }
    }
}

fn json_path(error: &(dyn StdError + 'static)) -> Option<String> {
    if let Some(error) = error.downcast_ref::<JsonPathError<JsonError>>() {
        let mut path = error.path().to_string();
        if path == "." {
            path.clear();
        }
        // 只提取 serde 生成的字段名称；不向外复制非法值、枚举值或完整错误正文。
        let detail = error.inner().to_string();
        if let Some(field) = detail.strip_prefix("missing field `").and_then(|value| value.split('`').next())
            && field.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            path = if path.is_empty() { field.to_string() } else { format!("{path}.{field}") };
        }
        return (!path.is_empty()).then_some(path);
    }
    error.source().and_then(json_path)
}

impl IntoResponse for RequestError {
    fn into_response(self) -> Response {
        tracing::warn!(target: "http_error", code = self.code, status = self.status.as_u16(), "Request decoding rejected");
        ApiResponse::<()> {
            status: self.status().as_u16(),
            message: self.message.into(),
            code: Some(self.code.into()),
            required_permission: None,
            field_errors: self.fields,
            retryable: Some(false),
            data: None,
            success: false,
        }
        .into_response()
    }
}
