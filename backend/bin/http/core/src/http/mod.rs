//! 业务 HTTP 协议适配。
use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::routing::MethodRouter;
use erp_permissions::Permission;
use rate_limit::RateLimiter;
use state::HttpState;

pub const LOGIN_ATTEMPTS_PER_SOURCE: usize = 20;
pub const EMERGENCY_GLOBAL_LOGIN_ATTEMPTS: usize = 600;
const LOGIN_RATE_WINDOW: Duration = Duration::from_secs(60);
const MAX_CONCURRENT_LOGINS: usize = 4;
pub const MAX_LOGIN_REQUEST_BYTES: usize = 4 * 1024;

/// 后台登录与供应商门户登录共用的来源限流器。
pub fn login_limiter() -> RateLimiter {
    RateLimiter::new(
        LOGIN_ATTEMPTS_PER_SOURCE,
        EMERGENCY_GLOBAL_LOGIN_ATTEMPTS,
        LOGIN_RATE_WINDOW,
        MAX_CONCURRENT_LOGINS,
    )
}

/// 后台登录与供应商门户登录共用的 4 KiB 请求体上限。
pub fn login_body_limit() -> DefaultBodyLimit {
    DefaultBodyLimit::max(MAX_LOGIN_REQUEST_BYTES)
}

pub mod auth;
pub mod errors;
pub mod extractor;
pub mod handler;
#[cfg(feature = "integration-test")]
pub mod login_fixture;
pub mod middleware;
pub mod rate_limit;
pub mod response;
pub mod tracing;
pub mod upload;

pub use rate_limit::Error as RateLimitError;

pub mod state;
pub mod tasks;

/// 为构建生成器把真实路由与公共权限常量关联起来。运行时原样返回方法路由。
pub fn permission_route(route: MethodRouter<HttpState>, _permission: &Permission) -> MethodRouter<HttpState> {
    route
}

mod notification_feed;
