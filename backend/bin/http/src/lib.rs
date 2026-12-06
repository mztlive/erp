//! Web API 路由与进程启动。
pub mod http;
mod server;

#[cfg(feature = "integration-test")]
pub use server::build_purchase_mail_fixture_app;
pub use server::run;
#[cfg(feature = "integration-test")]
pub use server::{
    IntegrationApp, build_contract_provider_fixture_app, build_demo_fixture_app, build_jd_fixture_app,
    build_readiness_probe_router, build_slot_app, build_supplier_fixture_app, prepare_slot_database,
    validate_integration_target,
};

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
