//! 服务端组合根与 HTTP 协议内核。
//!
//! 业务 handler 按域拆到独立 crate，以便并行编译；本 crate 只保留装配和协议基础设施。
pub mod http;
pub mod wiring;

include!(concat!(env!("OUT_DIR"), "/policy_permissions.rs"));

/// 与路由扫描一致的策略文件权限白名单。
pub fn policy_permission_codes() -> &'static [&'static str] {
    POLICY_PERMISSION_CODES
}

#[path = "routes/file_asset.rs"]
mod route_file_asset;
pub use route_file_asset::routes as file_asset_routes;
