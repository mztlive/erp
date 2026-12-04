//! 采购订单、采购责任与本域持久化合同。
//!
//! 采购错误继续支持原有的具名构造。
//!
//! ```
//! use erp_procurement::Error;
//!
//! let _ = Error::basis_purchase_type_mismatch();
//! let _ = Error::basis_payment_term_mismatch();
//! let _ = Error::delivery_beyond_sales_due("2026-10-31");
//! ```

pub mod authorization;
pub mod dto;
pub mod entity;
mod error;
pub mod indexes;
pub mod ports;
pub mod repository;
pub mod service;

pub use error::{Error, Result, known_duplicate_index_message};
pub use ports::{
    FailClosedPurchaseDataScopePort, PurchaseDataScope, PurchaseDataScopePort, PurchaseResolvedScope,
};
pub use service::purchase_order::access::PurchaseAccess;

pub mod query_errors;
