//! 商品与供给跨域查询，供目录刷新、采购选源和供应商门户复用。

pub mod catalog_center;
pub mod catalog_supply;
mod creation_basis;
pub mod delivery_coverage;
mod offering_facts;
pub mod portal_catalog;
pub mod supplier_names;

pub use creation_basis::load_creation_basis_facts;
pub use erp_read_core::{Error, Result};
pub use offering_facts::{availability_fact, offering_fact, offering_revision_fact};
