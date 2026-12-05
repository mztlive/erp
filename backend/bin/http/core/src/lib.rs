//! 业务 HTTP 协议和共享状态。
pub mod http;

include!(concat!(env!("OUT_DIR"), "/policy_permissions.rs"));

/// 与路由扫描一致的策略文件权限白名单。
pub fn policy_permission_codes() -> &'static [&'static str] {
    POLICY_PERMISSION_CODES
}
