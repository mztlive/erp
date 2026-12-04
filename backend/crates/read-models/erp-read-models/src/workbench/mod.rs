//! 工作项权威事实、共享简报来源及审批提交快照。

mod material_transfer;
pub use material_transfer::authorize_material_transfer;
mod approval_briefs;
pub mod authority;
mod brief;
mod counterparties;
pub use approval_briefs::ApprovalBrief;
mod change_order_brief;
mod facts;
use facts::WorkbenchFactsReader;
mod fulfillment_operation_brief;
mod funds_document_brief;
mod integration_brief;
mod integration_brief_labels;
mod inventory_settlement_brief;
pub use inventory_settlement_brief::capture_stock_adjustment_display;
mod invoice_review;
pub use invoice_review::source as invoice_source;
mod operational_brief;
mod party_names;
mod payment_request;
use erp_workflow::dto::work_item::presentation;
pub use invoice_review::materials::invoice_sales_reference;
pub(crate) use invoice_review::materials::{InvoiceSalesBasis, optional_sales_basis};
mod purchase_review_brief;
mod return_brief;
mod sales_order_brief;
mod supplier_portal_brief;

pub(crate) use facts::{
    ObjectKind, WorkbenchObjectFact, WorkbenchObjectFactMap, WorkbenchSubjectDisplay, object_ids,
};
mod approval_snapshot;
pub use approval_snapshot::capture_approval_display;
mod approval_materials;
pub use approval_materials::freeze_approval_materials;

mod fulfillment_details;

mod delivery_brief;
pub use delivery_brief::DeliveryTaskLine;
