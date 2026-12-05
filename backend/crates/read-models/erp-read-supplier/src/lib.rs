//! 供应商供给、连接、履约、结算及门户的跨域查询。

mod directory;
mod errors;
pub mod portal_catalog;
pub mod supplier_center;
pub mod supplier_portal;

pub use directory::{
    SupplierBankAccountView, SupplierDetailView, SupplierDirectoryReadService, SupplierListView,
};
pub use erp_query_error::{Error, Result};
