//! 采购视图和命令 Port 共用的跨域事实来源；不包含业务写入或事务根。
mod basis_sources;
mod center_facts;
mod creation_basis;
mod inquiry_basis;
mod inquiry_quotes;
mod offering_facts;
pub(super) use inquiry_basis::InquiryBasis;
pub use inquiry_quotes::inquiry_quote_source;
pub(super) mod list_facts;
pub(crate) mod mapping;
mod warehouse_regions;

pub(super) use basis_sources::stock_groups_from_coverage;
pub use basis_sources::{
    basis_groups_and_facts, basis_groups_for_order, load_effective_sales_order, sourcing_groups_for_order,
    stock_basis_groups_for_order,
};
pub use center_facts::{PurchaseOrderCenterFacts, PurchasePayableFact, load_purchase_order_center_facts};
pub use creation_basis::load_creation_basis_facts;
pub use list_facts::{PurchaseOrderListFacts, load_purchase_order_list_page};
pub use mapping::{sales_order_basis_fact, stock_balance_fact};
pub use offering_facts::{availability_fact, offering_fact, offering_revision_fact};
pub use warehouse_regions::{WarehouseRegionFact, active_warehouse_regions};
