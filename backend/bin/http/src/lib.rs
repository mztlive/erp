//! Web API 路由与进程启动。
pub mod http;
mod server;

pub use server::run;
#[cfg(feature = "integration-test")]
pub use server::{IntegrationApp, build_slot_app, prepare_slot_database, validate_integration_target};

#[cfg(test)]
#[path = "../build_catalog.rs"]
mod build_catalog;
#[cfg(test)]
#[path = "../build_errors.rs"]
mod build_errors;
#[cfg(test)]
#[path = "../build_permissions.rs"]
mod build_permissions;

#[cfg(test)]
#[path = "../build_route_overrides.rs"]
mod build_route_overrides;
#[cfg(test)]
#[path = "../route_descriptions.rs"]
mod route_descriptions;
