//! erp-http-trade HTTP handlers.
pub mod cost;
pub mod financial_files;
pub mod payable;
pub mod purchase_order;
pub mod purchase_payment_request;
pub mod receivable;
pub mod returns;

#[path = "routes/purchase_order.rs"]
mod route_purchase_order;
pub use route_purchase_order::routes as purchase_order_routes;
#[path = "routes/purchase_payment_request.rs"]
mod route_purchase_payment_request;
pub use route_purchase_payment_request::routes as purchase_payment_request_routes;
#[path = "routes/returns.rs"]
mod route_returns;
pub use route_returns::routes as returns_routes;
#[path = "routes/receivable.rs"]
mod route_receivable;
pub use route_receivable::routes as receivable_routes;
#[path = "routes/payable.rs"]
mod route_payable;
pub use route_payable::routes as payable_routes;
#[path = "routes/financial_files.rs"]
mod route_financial_files;
pub use route_financial_files::routes as financial_files_routes;
#[path = "routes/cost.rs"]
mod route_cost;
pub use route_cost::routes as cost_routes;
