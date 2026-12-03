//! CLI 自有装配；运维入口不依赖 HTTP 应用。
mod identity;
pub use identity::shared_rbac_service;
