//! erp-http-platform HTTP handlers.
pub mod access_control;
pub mod admin;
pub mod auth;
pub mod bulk_job;
pub mod demo_master_data;
pub mod document_registry;
pub mod integration_ops;
pub mod legacy_import;
pub mod notification;
pub mod organization;
pub mod party;
pub mod region;
pub mod source_registry;
pub mod task_center;

pub use erp_import_wiring::http::data_transfer;

#[path = "routes/access_control.rs"]
mod route_access_control;
pub use route_access_control::routes as access_control_routes;
#[path = "routes/bulk_job.rs"]
mod route_bulk_job;
pub use route_bulk_job::routes as bulk_job_routes;
#[path = "routes/integration_ops.rs"]
mod route_integration_ops;
pub use route_integration_ops::routes as integration_ops_routes;
#[path = "routes/legacy_import.rs"]
mod route_legacy_import;
pub use route_legacy_import::routes as legacy_import_routes;
#[path = "routes/document_registry.rs"]
mod route_document_registry;
pub use route_document_registry::routes as document_registry_routes;
#[path = "routes/demo_master_data.rs"]
mod route_demo_master_data;
pub use route_demo_master_data::routes as demo_master_data_routes;
#[path = "routes/source_registry.rs"]
mod route_source_registry;
pub use route_source_registry::routes as source_registry_routes;
