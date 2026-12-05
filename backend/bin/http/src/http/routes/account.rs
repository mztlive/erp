use std::sync::Arc;
use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};
use axum::{Extension, Router, middleware};
use erp_http_approvals::ApprovalRuntimeService;

use crate::http::handler::approval_instance::copies;
use crate::http::handler::{auth, bulk_job, data_transfer as transfers, notification, region, task_center};
use crate::http::middleware::authenticate;
use crate::http::rate_limit::RateLimiter;
use crate::http::state::HttpState;
use crate::http::upload;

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
pub fn routes(state: HttpState, approval_runtime: Arc<ApprovalRuntimeService>) -> Router<HttpState> {
    authenticated_routes(approval_runtime)
        .route_layer(middleware::from_fn_with_state(state.clone(), authenticate))
        .with_state(state)
}

fn authenticated_routes(approval_runtime: Arc<ApprovalRuntimeService>) -> Router<HttpState> {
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
        .merge(copy_routes(approval_runtime))
        .merge(password)
        .route("/task-center", get(task_center::list))
        .route("/task-center/{source}/{id}", get(task_center::detail))
        .route("/background-jobs/{id}/cancel", post(bulk_job::own_background_job_cancel))
        .route("/background-jobs/{id}/items", get(bulk_job::own_background_job_item_list))
        .route("/data-transfers", get(transfers::list))
        .route(
            "/data-transfers",
            post(transfers::submit)
                .route_layer(middleware::from_fn_with_state(
                    upload::data_transfer_limiter(),
                    upload::enforce_admission,
                ))
                .layer(DefaultBodyLimit::max(76 * 1024 * 1024)),
        )
        .route("/data-transfers/{id}", get(transfers::status))
        .route("/data-transfers/{id}/context", get(transfers::context))
        .route("/data-transfers/{id}/recover", post(transfers::recover))
        .route("/data-transfers/{id}/result", get(transfers::result))
}

// 在个人账号路由下挂载审批收件接口，只要求后台登录；收件归属和冻结资料访问由领域服务逐条校验。
fn copy_routes(approval_runtime: Arc<ApprovalRuntimeService>) -> Router<HttpState> {
    Router::new()
        .route("/approval-copies", get(copies::list))
        .route("/approval-copies/read", post(copies::mark_read))
        .route("/approval-copies/{id}", get(copies::detail))
        .route("/approval-copies/{id}/materials/{file}/preview", get(copies::preview))
        .route("/approval-copies/{id}/materials/{file}/download", get(copies::download))
        .layer(Extension(approval_runtime))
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

    fn test_state() -> (crate::http::state::HttpState, std::sync::Arc<super::ApprovalRuntimeService>) {
        use config::{Config, SafeConfig};
        use mongodb::Client;
        use mongodb::options::ClientOptions;
        use storage::{S3Storage, S3StorageConfig};

        let config = Config::from_toml_str(
            r#"
            [xxl_job]
            admin_url = "http://admin.invalid/xxl-job-admin"
            executor_url = "http://worker.invalid:10002"
            app_name = "erp-test"
            access_token = "test-token-123456"
            [app]
            port = 10001
            secret = "test-secret-that-is-at-least-32-bytes"
            [database]
            uri = "mongodb://127.0.0.1:1"
            db_name = "account_routes_unit"
            [s3]
            bucket = "erp-assets"
            region = "cn-south-1"
            endpoint = "https://s3.example.com"
            access_key_id = "test-access-key"
            secret_access_key = "test-secret-key"
            key_prefix = "erp/uploads"
            public_base_url = "https://cdn.example.com"
            "#,
        )
        .unwrap();
        let db = Client::with_options(ClientOptions::default()).unwrap().database("account_routes_unit");
        let storage = S3Storage::new(S3StorageConfig::new(
            "unit-test",
            "unit-test",
            "unit-test",
            "unit-test",
            "http://127.0.0.1:1",
        ))
        .unwrap();
        let (app, services) =
            erp_runtime::assemble_fail_closed(db, SafeConfig::new(config), storage).unwrap();
        (crate::http::state::HttpState::from_application(app), services.approval_runtime)
    }

    #[tokio::test]
    async fn approval_subrouter_injects_shared_runtime_before_parsing_commands() {
        use application_core::AuditActor;
        use axum::Extension;
        use erp_core::AccountKind;
        use tower::ServiceExt;

        let (state, approval_runtime) = test_state();
        let app = erp_http_approvals::approval_instance_routes(approval_runtime)
            .layer(Extension(AuditActor::new("user".into(), "user".into(), AccountKind::Admin)))
            .with_state(state);
        let request = Request::post("/approval-decisions")
            .header("content-type", "application/json")
            .body(Body::from("{"))
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn task_center_and_own_job_routes_require_jwt_authentication() {
        use tower::ServiceExt;

        let (state, approval_runtime) = test_state();
        let app = super::routes(state.clone(), approval_runtime).with_state(state);
        for (method, path) in [
            ("GET", "/task-center"),
            ("GET", "/task-center/background_job/job-1"),
            ("POST", "/background-jobs/job-1/cancel"),
            ("GET", "/background-jobs/job-1/items?page=1&page_size=20"),
        ] {
            let request = Request::builder().method(method).uri(path).body(Body::empty()).unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{method} {path}");
        }
    }

    #[tokio::test]
    async fn task_center_and_own_job_routes_reach_validation_without_rbac_permissions() {
        use application_core::AuditActor;
        use axum::Extension;
        use axum::http::header::CONTENT_TYPE;
        use erp_core::AccountKind;
        use tower::ServiceExt;

        let (state, approval_runtime) = test_state();
        let app = super::authenticated_routes(approval_runtime)
            .layer(Extension(AuditActor::new("user-1".into(), "user-1".into(), AccountKind::Admin)))
            .with_state(state);

        let response = app
            .clone()
            .oneshot(Request::get("/task-center?page=0").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response = app
            .clone()
            .oneshot(Request::get("/task-center/unknown_source/job-1").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response = app
            .clone()
            .oneshot(
                Request::post("/background-jobs/job-1/cancel")
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"version":0}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        for uri in [
            "/background-jobs/job-1/items?page=0&page_size=20",
            "/background-jobs/job-1/items?page=1&page_size=101",
            "/approval-copies/copy-1?after=-1",
        ] {
            let response = app.clone().oneshot(Request::get(uri).body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{uri}");
        }
    }
}
