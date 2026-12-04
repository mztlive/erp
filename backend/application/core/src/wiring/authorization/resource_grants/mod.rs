//! 共享记录授权编排的公开类型。
mod invoice;
pub use erp_resource_grants::{
    BackfillProblem, BackfillReport, BackfillRequest, GrantHistoryKind, ResourceGrantRuntime,
};
pub(crate) use invoice::InvoiceGrantFacts;
