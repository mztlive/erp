use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::HeaderName;
use axum::routing::get;
use axum::{Extension, Router, middleware};
use erp_http_approvals::ApprovalRuntimeService;
use erp_resource_grants::ResourceGrantRuntime;
use erp_supplier_wiring::SupplierWiring;
use tower::ServiceBuilder;
use tower_http::cors::{Any, CorsLayer};
use tower_http::timeout::TimeoutLayer;

use crate::http::errors::Result;
use crate::http::response::ApiResponse;
use crate::http::state::HttpState;
use crate::http::tracing::trace_middleware;
use erp_app::ExternalConnectorReadiness;

mod account;
mod admin;
mod party;
mod public;
#[cfg(test)]
mod supplier_auth_tests;

pub use erp_http_core::http::permission_route;

/// 覆盖 MongoDB 最长 120 秒提交确认窗口，避免服务端先返回 408 而事务随后提交。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);

/// 为 Web API 组装探针、公开接口、门户、账号和管理端路由，并安装公共追踪、超时和 CORS 层。
pub fn create(
    app_state: HttpState,
    suppliers: SupplierWiring,
    resource_grants: ResourceGrantRuntime,
    approval_runtime: Arc<ApprovalRuntimeService>,
) -> Router {
    let api_routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(readiness))
        .merge(public::routes(app_state.clone()))
        .merge(erp_http_supply::supplier_callbacks_routes())
        .nest("/account", account::routes(app_state.clone(), approval_runtime.clone()))
        .nest("/supplier-portal", erp_http_supply::supplier_portal_routes(app_state.clone()))
        .nest("/admin", admin::routes(app_state.clone(), resource_grants, approval_runtime));

    Router::new().merge(api_routes).with_state(app_state).layer(Extension(suppliers)).layer(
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
