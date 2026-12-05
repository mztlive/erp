//! 供应商单域授权、履约资格与资料命令视图。

pub mod access;
pub mod eligibility;
mod handover_identity;
mod profile;

pub use access::SupplierAccess;
pub use handover_identity::{capability_handover_fingerprint, supplier_handover_fingerprint};
pub use profile::{command_view, ensure_qualification_attachment};
