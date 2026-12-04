//! 合同列表、详情与附件的授权读取。

pub mod contract_attachment;
mod detail;
mod directory;

pub use detail::ContractDetailReadService;
pub use directory::ContractListReadService;

pub use erp_query_error::{Error, Result};

mod errors;
