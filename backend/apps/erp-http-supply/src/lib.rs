//! erp-http-supply HTTP handlers.
pub mod supplier;
pub mod supplier_api;
pub mod supplier_deposit;
pub mod supplier_fulfillment;
pub mod supplier_offering;
pub mod supplier_portal;
pub mod supplier_settlement;
pub mod warehouse;

#[path = "routes/supplier.rs"]
mod route_supplier;
pub use route_supplier::routes as supplier_routes;
#[path = "routes/supplier_api.rs"]
mod route_supplier_api;
pub use route_supplier_api::routes as supplier_api_routes;
#[path = "routes/supplier_deposit.rs"]
mod route_supplier_deposit;
pub use route_supplier_deposit::routes as supplier_deposit_routes;
#[path = "routes/supplier_fulfillment.rs"]
mod route_supplier_fulfillment;
pub use route_supplier_fulfillment::routes as supplier_fulfillment_routes;
#[path = "routes/supplier_offering.rs"]
mod route_supplier_offering;
pub use route_supplier_offering::routes as supplier_offering_routes;
#[path = "routes/supplier_portal.rs"]
mod route_supplier_portal;
pub use route_supplier_portal::admin_routes as supplier_portal_admin_routes;
pub use route_supplier_portal::routes as supplier_portal_routes;
#[path = "routes/supplier_settlement.rs"]
mod route_supplier_settlement;
pub use route_supplier_settlement::routes as supplier_settlement_routes;
#[path = "routes/warehouse.rs"]
mod route_warehouse;
pub use route_warehouse::routes as warehouse_routes;
#[path = "routes/supplier_callbacks.rs"]
mod route_supplier_callbacks;
pub use route_supplier_callbacks::routes as supplier_callbacks_routes;
