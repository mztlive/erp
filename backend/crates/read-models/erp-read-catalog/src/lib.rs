//! 商品池、目录刷新、配送覆盖和询价模板的可售商品查询。

pub mod catalog_center;
pub mod delivery_coverage;

pub use erp_query_error::{Error, Result};

mod errors;

pub mod catalog_supply;
