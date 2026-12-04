//! erp-http-approvals HTTP handlers.
pub mod approval_instance;
pub mod inventory;
pub mod work_item;

pub use erp_workflow::ApprovalRuntimeService;

#[path = "routes/approval_instance.rs"]
mod route_approval_instance;
pub use route_approval_instance::routes as approval_instance_routes;
#[path = "routes/work_item.rs"]
mod route_work_item;
pub use route_work_item::routes as work_item_routes;
#[path = "routes/inventory.rs"]
mod route_inventory;
pub use route_inventory::routes as inventory_routes;
