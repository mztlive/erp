//! 工作台查询、工作项展示与审批资料投影。

mod approval_briefs;
mod approval_list;
pub mod approval_materials;
mod approval_snapshot;
mod approval_source_sales;
mod assemble;
mod authority;
mod brief;
mod change_order_brief;
mod counterparties;
mod task_queue;
pub use task_queue::TaskQueue;
mod delivery_brief;
pub mod document_materials;
mod dto;
mod facts;
mod fulfillment_details;
mod fulfillment_operation_brief;
mod fulfillment_queue;
mod fulfillment_status;
mod funds_document_brief;
mod inventory_settlement_brief;
mod invoice_review;
mod invoice_snapshot;
mod operational_brief;
mod party_names;
mod payment_request;
mod purchase_review_brief;
mod query;
mod return_brief;
mod sales_materials;
mod sales_order_brief;
mod search;
mod supplier_portal_brief;

pub use approval_briefs::ApprovalBrief;
pub use approval_list::{ApprovalDocumentSummary, ApprovalListItem, ApprovalListPage};
pub use approval_snapshot::capture_approval_display;
pub use delivery_brief::DeliveryTaskLine;
use erp_workflow::dto::work_item::presentation;
use facts::WorkbenchFactsReader;
pub(crate) use facts::{
    ObjectKind, WorkbenchObjectFact, WorkbenchObjectFactMap, WorkbenchSubjectDisplay, object_ids,
};
pub use fulfillment_queue::{
    FulfillmentQueueGateFilter, FulfillmentQueueGateState, FulfillmentQueueItemView,
    FulfillmentQueueListParams, FulfillmentQueueMetricView, FulfillmentQueueOperationType,
    FulfillmentQueuePageView,
};
pub use fulfillment_status::{FulfillmentPaymentState, WorkItemFulfillmentStatus};
pub use inventory_settlement_brief::capture_stock_adjustment_display;
pub use invoice_review::{InvoiceApprovalReview, invoice_approval_review};
pub use invoice_snapshot::materials::{InvoiceSalesBasis, invoice_sales_reference};
pub use invoice_snapshot::source as invoice_source;
pub use query::WorkbenchReadService;
pub use search::{SearchOption, SearchOptions, WorkspaceFilters};
