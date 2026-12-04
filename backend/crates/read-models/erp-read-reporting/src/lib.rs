//! 客户经营质量、实际经营盈亏及历史归属目录的跨域查询。

pub mod actual_profit_loss;
mod csv;
pub mod customer_quality;
mod errors;
pub mod historical_directory;

pub use erp_query_error::{Error, Result};
