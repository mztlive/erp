//! 测试单据治理路由。
use axum::Router;
use axum::routing::{get, post};
use erp_permissions as permissions;

use crate::http::handler::test_data;
use crate::http::routes::permission_route;
use crate::http::state::HttpState;

pub(super) fn routes() -> Router<HttpState> {
    Router::new()
        .route(
            "/test-data/batches",
            permission_route(get(test_data::test_data_history), &permissions::test_data::READ),
        )
        .route(
            "/test-data/preview",
            permission_route(post(test_data::test_data_preview), &permissions::test_data::READ),
        )
        .route(
            "/test-data/batches",
            permission_route(post(test_data::test_data_isolate), &permissions::test_data::MANAGE),
        )
        .route(
            "/test-data/batches/{id}/restore",
            permission_route(post(test_data::test_data_restore), &permissions::test_data::MANAGE),
        )
}
