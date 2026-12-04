//! 销售询价、选品册与方案的跨域查询及选品定价。

mod errors;
pub mod inquiry;
pub mod selection;
pub mod selection_pricing;

pub use erp_read_models::{Error, Result};
