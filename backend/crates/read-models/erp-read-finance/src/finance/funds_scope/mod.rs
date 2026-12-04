//! 资金往来共享授权映射：同一对象映射供列表、详情、汇总、候选、导出、命令复用。

mod allocation;
mod authorization;
mod cost;
pub use cost::{CostReadAction, CostReadScope, CostVisibility};
mod guard;
mod invoice;
mod invoice_files;
mod invoice_rows;
mod linked;
mod party_names;
mod payable;
mod payment;
mod payment_guidance;
mod receipt;
mod receipt_display;
mod receipt_files;
mod receipt_pending;
mod receivable;
pub use receivable::CustomerCenterReceivableView;
mod receivable_display;
mod repository;
mod request;
mod request_invoices;
mod rows;
mod source_authorization;
mod source_read;
pub use authorization::{
    FundsAccess, FundsAuthorization, FundsLinkedCondition, FundsLinkedFacts, FundsReadContext,
    FundsScopedResult, ensure_page, ensure_version, matches_linked_condition, scope_version,
    summarize_matched_shares, whole_amount,
};
pub(crate) use repository::source_access::{SalesSourceFact, SourceQuery};
pub(crate) use repository::whole_access::WholeAccess;
pub use request_invoices::{InvoiceRequestIssuedInvoiceView, matching_request_invoice_file};
pub use rows::{
    FundsCandidate, FundsPersonShare, FundsScopedPage, FundsSummaryView, ScopedCustomerReceiptRow,
    ScopedInvoiceRequestRow, ScopedInvoiceRow, ScopedPayableAccountRow, ScopedPurchaseInvoiceAllocationRow,
    ScopedReceivableAccountRow, ScopedSupplierPaymentRow,
};

mod allocation_source;
pub use allocation_source::{AllocationSource, AllocationSourceKind};
pub use repository::management::FinancialFacts;
pub use repository::mapping::FundsMapping;
