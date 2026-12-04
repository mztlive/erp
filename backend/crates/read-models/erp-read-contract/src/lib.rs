//! 合同列表与附件的授权读取。

pub mod contract_attachment;
mod directory;

pub use directory::ContractListReadService;

pub use erp_query_error::{Error, Result};

mod errors;
