//! 业务 HTTP 协议、共享状态和文件资产路由。
pub mod http;

include!(concat!(env!("OUT_DIR"), "/policy_permissions.rs"));

/// 与路由扫描一致的策略文件权限白名单。
pub fn policy_permission_codes() -> &'static [&'static str] {
    POLICY_PERMISSION_CODES
}

#[path = "routes/file_asset.rs"]
mod route_file_asset;
pub use route_file_asset::routes as file_asset_routes;
