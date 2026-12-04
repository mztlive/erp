//! 财务过账与付款申请的跨域业务编排。
mod attachment_upload;
pub use attachment_upload::{FinanceAttachmentService, FinanceAttachmentUpload};
mod errors;
mod ports;
pub use erp_runtime_ports::{FailClosedReturnFinance, ReturnFinancePort};
pub use errors::{Error, Result};
pub use ports::FinancePostingPorts;
pub mod finance_posting;
pub mod funds_authorization;
mod funds_data_scope;
pub mod wiring;
pub use erp_approval_runtime::workflow::finance::FinanceTaskPort;
