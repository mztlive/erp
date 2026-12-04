//! 销售售前、归属、资金和授权事实的跨域查询。

pub mod access_inspection;
mod errors;
pub mod inquiry;
pub mod sales_attribution;
pub mod sales_center;
pub mod sales_money_progress;
pub mod selection;
pub mod selection_pricing;

pub use erp_read_core::{Error, Result};
