//! 销售、客户、合同与履约 HTTP。
pub mod catalog;
pub mod contract;
pub mod customer;
pub mod customer_quality;
pub mod fulfillment;
pub mod sales_inquiry;
pub mod sales_order;
pub mod sales_review;
pub mod sales_selection;

#[path = "routes/catalog.rs"]
mod route_catalog;
pub use route_catalog::routes as catalog_routes;
#[path = "routes/contract.rs"]
mod route_contract;
pub use route_contract::routes as contract_routes;
#[path = "routes/customer.rs"]
mod route_customer;
pub use route_customer::routes as customer_routes;
#[path = "routes/customer_quality.rs"]
mod route_customer_quality;
pub use route_customer_quality::routes as customer_quality_routes;
#[path = "routes/fulfillment.rs"]
mod route_fulfillment;
pub use route_fulfillment::routes as fulfillment_routes;
#[path = "routes/sales_inquiry.rs"]
mod route_sales_inquiry;
pub use route_sales_inquiry::routes as sales_inquiry_routes;
#[path = "routes/sales_order.rs"]
mod route_sales_order;
pub use route_sales_order::routes as sales_order_routes;
#[path = "routes/sales_review.rs"]
mod route_sales_review;
pub use route_sales_review::routes as sales_review_routes;
#[path = "routes/sales_selection.rs"]
mod route_sales_selection;
pub use route_sales_selection::public_routes as sales_selection_public_routes;
pub use route_sales_selection::routes as sales_selection_routes;
