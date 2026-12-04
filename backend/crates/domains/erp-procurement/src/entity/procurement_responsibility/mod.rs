//! 采购责任规则及确定性优先级解析。
//!
//! 规则只允许指向具体后台账号；账号状态与 RBAC 权限属于跨聚合事实，由 Service
//! 在维护和解析时校验。本模块负责选择器形状、文本规范化与同层唯一命中规则。

mod catalog;
mod owner_filter;
mod resolution;
pub use owner_filter::{ensure_authorized_count, matches_procurement_owner};
mod rotation;
mod rule;
pub use erp_core::assignment::AssignmentStrategy;
pub use rotation::ResolutionPurpose;
mod status;

pub use catalog::{
    ProcurementCatalogBundle, ProcurementCatalogFact, build_catalog_facts, category_chain,
    current_revision_ids, dedup_sorted_ids,
};
pub use resolution::{
    EligibleProcurementOwner, ProcurementResponsibilityContext, ProcurementResponsibilityResolutionBatch,
    ProcurementResponsibilityResolutionIdentity, ProcurementResponsibilityResolutionLine,
    ProcurementResponsibilityRuleSet,
};
pub use rule::{
    ProcurementResponsibilityRule, ProcurementResponsibilityRuleData, ProcurementResponsibilityRuleType,
    ProcurementResponsibilitySelectorReference,
};
pub use status::EnableStatus;
