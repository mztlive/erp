use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};
use axum::{Extension, Router, middleware};

use crate::http::handler::approval_instance::copies;
use crate::http::handler::{auth, data_transfer as transfers, notification, region};
use crate::http::middleware::authenticate;
use crate::http::rate_limit::RateLimiter;
use crate::http::state::HttpState;

const PASSWORD_CHANGE_ATTEMPTS_PER_ACCOUNT: usize = 10;
const EMERGENCY_GLOBAL_PASSWORD_CHANGE_ATTEMPTS: usize = 600;
const PASSWORD_CHANGE_RATE_WINDOW: Duration = Duration::from_secs(60);
const MAX_CONCURRENT_PASSWORD_CHANGES: usize = 4;

fn password_change_limiter() -> RateLimiter {
    RateLimiter::new(
        PASSWORD_CHANGE_ATTEMPTS_PER_ACCOUNT,
        EMERGENCY_GLOBAL_PASSWORD_CHANGE_ATTEMPTS,
        PASSWORD_CHANGE_RATE_WINDOW,
        MAX_CONCURRENT_PASSWORD_CHANGES,
    )
}

/// 挂载已登录账号的个人资料、审批进展与收件接口；个人业务范围仍由各用例校验。
pub fn routes(state: HttpState) -> Router<HttpState> {
    let password = Router::new()
        .route("/password", post(auth::password::change_password))
        .layer(Extension(password_change_limiter()))
        .layer(super::public::login_body_limit());

    Router::new()
        // 本人收件箱沿用 account 路由认证；所有读写强制绑定会话账号。
        .route("/notifications", get(notification::inbox))
        .route("/notifications/read-all", post(notification::mark_all_read))
        .route("/notifications/{id}/read", post(notification::mark_read))
        .route("/notifications/events", get(notification::events))
        .route("/profile", get(auth::profile::account_profile))
        .route("/approval-leader", get(auth::profile::own_approval_leader))
        .route("/regions", get(region::list_regions))
        .merge(copy_routes())
        .merge(password)
        .route(
            "/data-transfers",
            get(transfers::list).post(transfers::submit).layer(DefaultBodyLimit::max(76 * 1024 * 1024)),
        )
        .route("/data-transfers/{id}", get(transfers::status))
        .route("/data-transfers/{id}/context", get(transfers::context))
        .route("/data-transfers/{id}/recover", post(transfers::recover))
        .route("/data-transfers/{id}/result", get(transfers::result))
        .route_layer(middleware::from_fn_with_state(state.clone(), authenticate))
        .with_state(state)
}

// 在个人账号路由下挂载审批收件接口，只要求后台登录；收件归属和冻结资料访问由领域服务逐条校验。
fn copy_routes() -> Router<HttpState> {
    Router::new()
        .route("/approval-copies", get(copies::list))
        .route("/approval-copies/read", post(copies::mark_read))
        .route("/approval-copies/{id}", get(copies::detail))
        .route("/approval-copies/{id}/materials/{file}/preview", get(copies::preview))
        .route("/approval-copies/{id}/materials/{file}/download", get(copies::download))
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use axum::routing::post;
    use tower::Service;

    use super::{PASSWORD_CHANGE_ATTEMPTS_PER_ACCOUNT, password_change_limiter};
    use crate::http::rate_limit::Error as RateLimitError;
    use crate::http::routes::public::login_body_limit;

    #[test]
    fn password_change_limiter_blocks_after_ten_attempts_per_account() {
        let limiter = password_change_limiter();
        let key = "backoffice_password|admin-1";
        for _ in 0..PASSWORD_CHANGE_ATTEMPTS_PER_ACCOUNT {
            drop(limiter.admit(key).unwrap());
        }
        assert!(matches!(limiter.admit(key), Err(RateLimitError::KeyExceeded { .. })));
        assert!(limiter.admit("backoffice_password|admin-2").is_ok());
    }

    #[tokio::test]
    async fn password_change_body_over_limit_returns_payload_too_large() {
        async fn accept_body(_: String) -> StatusCode {
            StatusCode::OK
        }

        let mut router = Router::new().route("/password", post(accept_body)).layer(login_body_limit());
        let request = Request::post("/password").body(Body::from("x".repeat(4 * 1024 + 1))).unwrap();

        let response = router.call(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}
