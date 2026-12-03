use std::time::Duration;

use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::http::header::HeaderName;
use axum::routing::{MethodRouter, get, post};
use axum::{Router, middleware};
use erp_permissions::Permission;
use tower::ServiceBuilder;
use tower_http::cors::{Any, CorsLayer};
use tower_http::timeout::TimeoutLayer;

use crate::http::errors::Result;
use crate::http::handler::upload as upload_handler;
use crate::http::middleware::authenticate;
use crate::http::response::ApiResponse;
use crate::http::state::HttpState;
use crate::http::tracing::trace_middleware;
use crate::http::upload::{self, MAX_MULTIPART_REQUEST_BYTES, enforce_admission};
use crate::wiring::ExternalConnectorReadiness;

mod account;
mod admin;
mod public;

mod access_control;
mod approval_instance;
mod bulk_job;
mod catalog;
mod contract;
mod cost;
mod customer;
mod customer_quality;
mod demo_master_data;
mod document_registry;
mod file_asset;
mod financial_files;
mod fulfillment;
mod integration_ops;
mod inventory;
mod legacy_import;
mod party;
mod payable;
mod purchase_order;
mod purchase_payment_request;
mod receivable;
mod returns;
mod sales_inquiry;
mod sales_order;
mod sales_review;
mod sales_selection;
mod source_registry;
mod supplier;
mod supplier_api;
mod supplier_callbacks;
mod supplier_deposit;
mod supplier_fulfillment;
mod supplier_offering;
mod supplier_portal;
mod supplier_settlement;
mod test_data;
mod warehouse;
mod work_item;

// 为构建生成器把真实路由与公共权限常量关联起来。运行时原样返回方法路由；不安装中间件，也不替业务用例授权。
fn permission_route(route: MethodRouter<HttpState>, _permission: &Permission) -> MethodRouter<HttpState> {
    route
}

/// 覆盖 MongoDB 最长 120 秒提交确认窗口，避免服务端先返回 408 而事务随后提交。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);

/// 为 Web API 组装探针、公开接口、门户、账号和管理端路由，并安装公共追踪、超时和 CORS 层。上传先经过后台认证及准入，再读取请求体。
pub fn create(app_state: HttpState) -> Router {
    let upload = post(upload_handler::upload_file)
        .route_layer(middleware::from_fn_with_state(upload::limiter(), enforce_admission));
    let upload_routes = Router::new()
        .route("/upload", upload)
        .route_layer(middleware::from_fn_with_state(app_state.clone(), authenticate))
        .layer(DefaultBodyLimit::max(MAX_MULTIPART_REQUEST_BYTES))
        .with_state(app_state.clone());
    let api_routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(readiness))
        .merge(public::routes(app_state.clone()))
        .merge(supplier_callbacks::routes())
        .nest("/account", account::routes(app_state.clone()))
        .nest("/supplier-portal", supplier_portal::routes(app_state.clone()))
        .nest("/admin", admin::routes(app_state.clone()))
        .merge(upload_routes);

    Router::new().merge(api_routes).with_state(app_state).layer(
        ServiceBuilder::new()
            .layer(middleware::from_fn(trace_middleware))
            .layer(TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, REQUEST_TIMEOUT))
            .layer(
                CorsLayer::new()
                    .allow_origin(Any)
                    .allow_methods(Any)
                    .allow_headers(Any)
                    .expose_headers([HeaderName::from_static("x-trace-id")]),
            ),
    )
}

/// 响应 Web API 的 `/health` 存活探针，不访问数据库或外部连接器。
pub async fn health() -> Result<()> {
    Ok(ApiResponse::<()>::ok())
}

/// 供部署探针读取当前外部连接器配置状态；必要能力未就绪时返回 503，并公开各能力的失败关闭状态。
pub async fn readiness(State(state): State<HttpState>) -> ApiResponse<ExternalConnectorReadiness> {
    readiness_response(state.application().external_connector_readiness())
}

fn readiness_response(readiness: ExternalConnectorReadiness) -> ApiResponse<ExternalConnectorReadiness> {
    let ready = readiness.is_ready();
    ApiResponse {
        status: if ready { 200 } else { 503 },
        message: if ready {
            "OK".to_string()
        } else {
            "外部连接器尚未全部配置，相关能力保持失败关闭".to_string()
        },
        code: (!ready).then(|| "EXTERNAL_CONNECTOR_NOT_READY".to_string()),
        required_permission: None,
        field_errors: None,
        retryable: Some(false),
        data: Some(readiness),
        success: ready,
    }
}
