//! 审批资料的跨域只读投影，沿调用方的执行器读取指定提交或修订。
mod payment_request;
pub(super) mod purchase;
pub(super) mod related_sales;
pub(super) mod supplier;

pub use payment_request::sales_display as payment_sales_display;
pub use related_sales::capture as purchase_sources;

pub use super::invoice_snapshot::{InvoiceApprovalMaterials, capture as invoice_source};
pub use super::sales_materials::{change_evidence, revision_materials};
